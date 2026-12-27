//! The vault on the other devices of the user: what is saved here goes to them, and what they send becomes files here.
//! The documents, the network and its cryptography are those of today's app, in `sync-core`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::channel::oneshot;
use futures::lock::OwnedMutexGuard;
use futures::{FutureExt, StreamExt};
use gpui::{App, AppContext as _, AsyncApp, Context, Global, PromptButton, PromptLevel, SharedString, Task, Window};
use lettera_config::location::{self, ConfigFile, ConfigLocation};
use lettera_config::{Names, file, presets, snippets};
use lettera_disk::text_codec::{TextEncoding, decode_text, encode_text};
use lettera_workspace::paths::file_name;
use lettera_workspace::vault::{self, Pause};
use sync_core::{Mirrored, SyncEvent, SyncObserver, SyncStatus};
use tokio::runtime::Runtime;

use crate::backup::IGNORE_CASE;
use crate::notices::Mood;
use crate::{Environment, LetteraWindow, files, menus, settings_panel, versions, writing};

/// The space that this device is in, to go back to it at the next start. Who has it can read and write all: only the
/// user can open the file.
const TICKET: &str = "sync-ticket";

/// How often the state of the network and the folder of the vault are looked at.
const LOOK: Duration = Duration::from_secs(5);

type Done = Result<(), String>;
type Job = Box<dyn FnOnce(&dyn Backend) + Send>;

/// What the user can do with the space of their devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Go {
    Create,
    Join(String),
    Stop,
    Rotate,
}

/// The documents that travel, and their network. All of it can take time: not where the windows are drawn.
pub trait Backend: Send + std::marker::Sync + 'static {
    /// Gives the ticket of the space, if there is one after.
    /// It can take long, and what is written meanwhile does not wait for it.
    fn go(&self, what: Go, events: UnboundedSender<SyncEvent>) -> BoxFuture<'static, Result<Option<String>, String>>;
    fn status(&self) -> Result<SyncStatus, String>;
    /// The settings and the like: all of a text, in the place of what there was.
    fn upsert(&self, key: &str, text: &str) -> Done;
    /// The files of the vault are in this folder. In another one they are not those that the documents had.
    fn use_vault(&self, folder: &str) -> Done;
    /// If the vault is on this computer now.
    fn is_there(&self, folder: &str) -> bool;
    /// If there are documents of another vault, that would be mixed with the files of this one.
    fn has_another(&self, folder: &str) -> Result<bool, String>;
    /// Forgets the documents of the vault, on this device only.
    fn forget(&self) -> Done;
    /// Puts together what a file has now and its document. What comes of it goes to the file, and then to `written`.
    /// With `create`, a file without a document makes one.
    fn mirror(&self, key: &str, on_disk: Option<&str>, create: bool) -> Result<Option<Mirrored>, String>;
    /// The same when a change that came is to be written: what the file has can be of a text of its own.
    fn receive(&self, key: &str, on_disk: Option<&str>) -> Result<Option<Mirrored>, String>;
    fn written(&self, file: &Mirrored) -> Done;
    /// The files that are not yet where their documents are, and where they have to go.
    fn moves(&self) -> Result<Vec<(String, String)>, String>;
    /// A file went after its document, or without `to` is not there any more.
    fn followed(&self, from: &str, to: Option<&str>) -> Done;
    fn rename(&self, from: &str, to: &str) -> Done;
    fn delete(&self, key: &str) -> Done;
    fn rename_folder(&self, from: &str, to: &str) -> Done;
    fn delete_folder(&self, folder: &str) -> Done;
    fn get(&self, key: &str) -> Result<Option<String>, String>;
    /// The keys of all the documents.
    fn keys(&self) -> Result<Vec<String>, String>;
}

/// The one of the app.
struct Core;

struct Listener(UnboundedSender<SyncEvent>);

impl SyncObserver for Listener {
    fn on_event(&self, event: SyncEvent) {
        // Without anybody that listens the app is closing.
        let _ = self.0.unbounded_send(event);
    }
}

/// Where the network lives.
fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: LazyLock<Result<Runtime, String>> = LazyLock::new(|| {
        let threads = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
        threads.map_err(|error| error.to_string())
    });
    RUNTIME.as_ref().map_err(Clone::clone)
}

/// Does something that can send a document to the others.
fn local<T>(run: impl FnOnce() -> Result<T, String>) -> Done {
    let _inside = runtime()?.enter();
    run().map(drop)
}

impl Backend for Core {
    fn go(&self, what: Go, events: UnboundedSender<SyncEvent>) -> BoxFuture<'static, Result<Option<String>, String>> {
        use sync_core::network;
        let listener = Arc::new(Listener(events));
        let going = async {
            match what {
                Go::Create => network::sync_start(listener).await.map(Some),
                Go::Join(ticket) => network::sync_join(listener, ticket).await.map(Some),
                Go::Rotate => network::sync_rotate_key(listener).await.map(Some),
                Go::Stop => network::sync_stop(listener).await.map(|()| None),
            }
        };
        async { runtime()?.spawn(going).await.map_err(|error| error.to_string())? }.boxed()
    }

    fn status(&self) -> Result<SyncStatus, String> {
        runtime()?.block_on(sync_core::network::sync_status())
    }

    fn upsert(&self, key: &str, text: &str) -> Done {
        local(|| sync_core::store::upsert_file(key, text))
    }

    fn use_vault(&self, folder: &str) -> Done {
        sync_core::store::use_vault(folder)
    }

    fn is_there(&self, folder: &str) -> bool {
        sync_core::store::vault_is_there(folder).unwrap_or_else(|_| Path::new(folder).is_dir())
    }

    fn has_another(&self, folder: &str) -> Result<bool, String> {
        sync_core::store::has_another_vault(folder)
    }

    fn forget(&self) -> Done {
        sync_core::store::forget_vault()
    }

    fn mirror(&self, key: &str, on_disk: Option<&str>, create: bool) -> Result<Option<Mirrored>, String> {
        let _inside = runtime()?.enter();
        sync_core::store::mirror_file(key, on_disk, create)
    }

    fn receive(&self, key: &str, on_disk: Option<&str>) -> Result<Option<Mirrored>, String> {
        let _inside = runtime()?.enter();
        sync_core::store::receive_file(key, on_disk)
    }

    fn written(&self, file: &Mirrored) -> Done {
        sync_core::store::file_written(&file.id, &file.heads)
    }

    fn moves(&self) -> Result<Vec<(String, String)>, String> {
        sync_core::store::moves()
    }

    fn followed(&self, from: &str, to: Option<&str>) -> Done {
        sync_core::store::file_moved(from, to)
    }

    fn rename(&self, from: &str, to: &str) -> Done {
        local(|| sync_core::store::rename_file(from, to))
    }

    fn delete(&self, key: &str) -> Done {
        local(|| sync_core::store::delete_file(key))
    }

    fn rename_folder(&self, from: &str, to: &str) -> Done {
        local(|| sync_core::store::rename_folder(from, to))
    }

    fn delete_folder(&self, folder: &str) -> Done {
        local(|| sync_core::store::delete_folder(folder))
    }

    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(sync_core::store::get_file(key)?.map(|data| data.content))
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        Ok(sync_core::store::list_files()?.into_iter().filter_map(|meta| meta.path).collect())
    }
}

const NOTHING: SyncStatus = SyncStatus { space_id: None, peer_count: 0, running: false };

pub struct Sync {
    backend: Arc<dyn Backend>,
    pub status: SyncStatus,
    /// Something that the user asked is being done.
    pub busy: bool,
    /// The network is going to be there: what is done meanwhile is for the others too.
    starting: bool,
    pub error: Option<SharedString>,
    /// If the folder of the vault is on this computer now, when it is known.
    there: Option<bool>,
    /// The vault whose files and documents were compared.
    compared: Option<String>,
    /// What came while a vault was not there, and which one.
    late: Vec<(String, SyncEvent)>,
    /// What is saved, moved and deleted goes one thing after the other.
    jobs: UnboundedSender<Job>,
    events: UnboundedSender<SyncEvent>,
}

impl Global for Sync {}

impl Sync {
    /// Why nothing travels, although the network is there.
    pub fn pause(&self, vault: &str) -> Option<Pause> {
        vault::pause(vault, self.there)
    }

    /// The vault is not there: when it comes back its files are compared again.
    fn missing(&mut self) {
        (self.there, self.compared) = (Some(false), None);
    }
}

/// The app's own network. It starts only if the user has a space.
#[cfg_attr(test, allow(dead_code))] // The tests have no network.
pub fn start(cx: &mut App) {
    if let Err(error) = sync_core::set_data_dir(cx.global::<Environment>().config_dir.clone()) {
        return crate::report::complain!("no synchronization: {error}");
    }
    follow(Arc::new(Core), cx);
}

pub(crate) fn follow(backend: Arc<dyn Backend>, cx: &mut App) {
    let (jobs, mut waiting) = unbounded::<Job>();
    let (events, mut happened) = unbounded();
    let (share, mut shared) = unbounded::<(String, String)>();
    cx.background_spawn({
        let backend = backend.clone();
        async move {
            while let Some(job) = waiting.next().await {
                job(&*backend);
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Some(event) = happened.next().await {
            hear(event, cx).await;
        }
    })
    .detach();
    // The settings that this device writes are for the others too.
    cx.spawn(async move |cx| {
        while let Some((key, text)) = shared.next().await {
            cx.update(|cx| {
                if cx.global::<Sync>().status.running {
                    send(cx, move |backend| backend.upsert(&key, &text));
                }
            });
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            look(cx).await;
        }
    })
    .detach();
    let environment = cx.global_mut::<Environment>();
    environment.share = Some(share);
    let ticket = std::fs::read_to_string(environment.config_dir.join(TICKET)).unwrap_or_default().trim().to_owned();
    cx.set_global(Sync { backend, status: NOTHING, busy: false, starting: false, error: None, there: None, compared: None, late: Vec::new(), jobs, events });
    if !ticket.is_empty() {
        go(Go::Join(ticket), cx);
    }
}

/// Puts a job after those that wait.
fn send(cx: &App, job: impl FnOnce(&dyn Backend) -> Done + Send + 'static) {
    let job: Job = Box::new(move |backend| {
        // An editor that cannot reach the others is still an editor: who writes is not stopped.
        if let Err(error) = job(backend) {
            crate::report::complain!("not synchronized: {error}");
        }
    });
    let _ = cx.global::<Sync>().jobs.unbounded_send(job);
}

/// Does something after what waits, and gives what comes of it.
fn ask<T: Send + 'static>(cx: &App, job: impl FnOnce(&dyn Backend) -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (answer, answered) = oneshot::channel();
    let job: Job = Box::new(move |backend| drop(answer.send(job(backend))));
    let _ = cx.global::<Sync>().jobs.unbounded_send(job);
    answered
}

fn keep_ticket(folder: &Path, ticket: Option<&str>) -> std::io::Result<()> {
    let path = folder.join(TICKET);
    let Some(ticket) = ticket else {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    std::fs::create_dir_all(folder)?;
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    // One that was there keeps its own permissions.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    std::io::Write::write_all(&mut file, ticket.as_bytes())
}

/// Starts, joins, stops or changes the space.
pub fn go(what: Go, cx: &mut App) {
    going(what, cx).detach();
}

/// As [`go`], and says when it is done.
fn going(what: Go, cx: &mut App) -> Task<()> {
    let folder = cx.global::<Environment>().config_dir.clone();
    let sync = cx.global_mut::<Sync>();
    if sync.busy {
        return Task::ready(());
    }
    (sync.busy, sync.error) = (true, None);
    let (backend, events) = (sync.backend.clone(), sync.events.clone());
    let (stops, rotates) = (what == Go::Stop, what == Go::Rotate);
    sync.starting = matches!(what, Go::Create | Go::Join(_));
    cx.refresh_windows();
    // What was done before goes with the network of before.
    let done = ask(cx, |_| ());
    let gone = cx.background_spawn(async move {
        done.await.ok();
        if what == Go::Rotate {
            // Who changes it may not trust it any more: it must not be there at the next start, whatever happens now.
            keep_ticket(&folder, None).map_err(|error| error.to_string())?;
        }
        let ticket = backend.go(what, events).await?;
        let kept = keep_ticket(&folder, ticket.as_deref()).map_err(|error| error.to_string());
        Ok::<_, String>((backend.status()?, kept))
    });
    cx.spawn(async move |cx| {
        let gone = gone.await;
        cx.update(|cx| {
            let sync = cx.global_mut::<Sync>();
            (sync.busy, sync.starting) = (false, false);
            match gone {
                Ok((status, kept)) => {
                    sync.status = if stops { NOTHING } else { status };
                    // The space works, but it will not be there at the next start.
                    sync.error = kept.err().map(Into::into);
                    if stops {
                        sync.compared = None;
                    }
                    if rotates {
                        let text = cx.global::<Environment>().texts.get("settings.sync.rotated");
                        crate::settings_panel::tell(text, cx);
                    }
                }
                Err(error) => sync.error = Some(error.into()),
            }
            files_changed(cx);
        });
        look(cx).await;
    })
}

/// How long to wait for what the network is doing, before looking again.
const BUSY: Duration = Duration::from_millis(200);

/// Before the vault becomes this folder: in a space, the files of the two vaults would be together on all the devices,
/// and the user says if that is what they want. False if the vault has to stay as it is.
pub async fn may_change_vault(folder: String, cx: &mut AsyncApp) -> bool {
    let has_another = cx.update(|cx| cx.has_global::<Sync>().then(|| ask(cx, move |backend| backend.has_another(&folder))));
    let Some(has_another) = has_another else { return true };
    if !matches!(has_another.await, Ok(Ok(true))) {
        return true;
    }
    // Also one that could not be reached: at the next start it is tried again.
    let is_in_a_space = |cx: &mut App| {
        let sync = cx.global::<Sync>();
        sync.status.running || sync.busy || cx.global::<Environment>().config_dir.join(TICKET).exists()
    };
    if cx.update(is_in_a_space) {
        let answer = cx.update(|cx| {
            let texts = &cx.global::<Environment>().texts;
            let message = texts.get("sync.otherVault.message");
            let buttons = [
                PromptButton::ok(texts.get("sync.otherVault.merge")),
                PromptButton::new(texts.get("sync.otherVault.leave")),
                PromptButton::cancel(texts.get("common.cancel")),
            ];
            let window = cx.active_window().or_else(|| cx.windows().first().copied())?;
            window.update(cx, |_, window, cx| window.prompt(PromptLevel::Warning, &message, None, &buttons, cx)).ok()
        });
        let Some(answer) = answer else { return false };
        match answer.await {
            Ok(0) => return true,
            Ok(1) => {}
            _ => return false,
        }
        while cx.update(|cx| cx.global::<Sync>().busy) {
            cx.background_executor().timer(BUSY).await;
        }
        cx.update(|cx| going(Go::Stop, cx)).await;
        // Still in the space, or in it again at the next start: the panel says why.
        if cx.update(is_in_a_space) {
            return false;
        }
    }
    let forgotten = cx.update(|cx| ask(cx, |backend| backend.forget())).await;
    if let Ok(Err(error)) = &forgotten {
        crate::report::complain!("the vault of before was not forgotten: {error}");
    }
    matches!(forgotten, Ok(Ok(())))
}

fn read(path: &Path) -> Result<String, String> {
    Ok(decode_text(&lettera_disk::read_capped(path)?)?.text)
}

/// Gives every file of the vault to its document, and says for which ones there is something to write here: also those that
/// have no file. One that was deleted here while nothing travelled comes back: that is better than a chapter that goes from
/// everywhere.
fn compare(backend: &dyn Backend, folder: &str) -> Result<Vec<String>, String> {
    let files = lettera_disk::readable_files(Path::new(folder))?;
    let mut behind = Vec::new();
    for file in files {
        let Some(path) = place(folder, &file.key) else { continue };
        let mirrored = read(&path).and_then(|text| Ok(backend.mirror(&file.key, Some(&text), true)?.is_some_and(|now| now.content != text)));
        match mirrored {
            Ok(true) => behind.push(file.key),
            Ok(false) => {}
            Err(error) => crate::report::complain!("{} was not synchronized: {error}", file.key),
        }
    }
    for key in backend.keys()? {
        if place(folder, &key).is_some_and(|path| !path.exists()) {
            behind.push(key);
        }
    }
    Ok(behind)
}

/// The file of a key, if it is one that this device would send itself: never the folder of the app in the vault.
fn place(folder: &str, key: &str) -> Option<PathBuf> {
    let path = vault::path_of(folder, key)?;
    vault::key(folder, &path, IGNORE_CASE)?;
    let path = PathBuf::from(path);
    // A folder that is a link leads out of the vault, where another device must not write.
    let inside = path.ancestors().skip(1).take_while(|above| *above != Path::new(folder) && above.starts_with(folder));
    let is_link = |above: &Path| std::fs::symlink_metadata(above).is_ok_and(|found| found.file_type().is_symlink());
    (!inside.into_iter().any(is_link)).then_some(path)
}

/// If what is at a path has just that name. Where a disk makes no difference between some letters, the file of another
/// document can answer to this name: its text is not to be taken for the one of this.
fn has_that_name(folder: &str, path: &Path) -> bool {
    let above = path.ancestors().take_while(|above| *above != Path::new(folder));
    above.into_iter().all(|path| {
        let entries = path.parent().and_then(|parent| std::fs::read_dir(parent).ok());
        entries.is_some_and(|entries| entries.flatten().any(|entry| Some(entry.file_name().as_os_str()) == path.file_name()))
    })
}

/// Writes a text as the file there is written. False if it has it already.
fn write(path: &Path, text: &str) -> Result<bool, String> {
    let old = lettera_disk::read_capped(path).ok().and_then(|bytes| decode_text(&bytes).ok());
    if old.as_ref().is_some_and(|old| old.text == text) {
        return Ok(false);
    }
    let bytes = old.and_then(|old| encode_text(text, old.encoding, old.bom).ok());
    let bytes = bytes.map_or_else(|| encode_text(text, TextEncoding::Utf8, false), Ok)?;
    std::fs::create_dir_all(path.parent().unwrap_or(path)).map_err(|error| error.to_string())?;
    lettera_disk::atomic_write(path, &bytes)?;
    Ok(true)
}

// What the user does here.

/// The vault, if what is in it travels now.
fn travels(cx: &App) -> Option<String> {
    let vault = &cx.global::<Environment>().settings.vault_folder;
    let sync = cx.try_global::<Sync>()?;
    ((sync.status.running || sync.starting) && sync.pause(vault).is_none()).then(|| vault.clone())
}

/// What its document has more than the file is written when the event of it comes.
fn save(backend: &dyn Backend, key: &str, path: &Path) -> Done {
    backend.mirror(key, Some(&read(path)?), true).map(drop)
}

/// Asks something about the files of a vault: with another one than before, the documents are not of its files.
fn send_from(vault: String, cx: &App, job: impl FnOnce(&dyn Backend) -> Done + Send + 'static) {
    send(cx, move |backend| {
        backend.use_vault(&vault)?;
        job(backend)
    });
}

/// A file was written: its document takes what it has now.
pub fn saved(path: &str, cx: &App) {
    let Some(vault) = travels(cx) else { return };
    if let Some(key) = vault::key(&vault, path, IGNORE_CASE) {
        let path = PathBuf::from(path);
        send_from(vault, cx, move |backend| save(backend, &key, &path));
    }
}

/// Where a path is in the vault, as the key of a file that travels or as what can be a folder of them.
fn known(vault: &str, path: &str) -> (Option<String>, Option<String>) {
    let inside = vault::relative(vault, path, IGNORE_CASE).filter(|inside| !vault::is_internal_key(inside));
    (vault::key(vault, path, IGNORE_CASE), inside)
}

/// A file or a folder has another path.
pub fn renamed(old: &str, new: &str, cx: &App) {
    let Some(vault) = travels(cx) else { return };
    let new_path = PathBuf::from(new);
    match (known(&vault, old), known(&vault, new)) {
        // It can have been saved a moment ago, at the old place.
        ((Some(from), _), (Some(to), _)) => send_from(vault, cx, move |backend| {
            // Before the vault has been compared nobody knows yet that the file is the one of its document.
            backend.mirror(&from, Some(&read(&new_path)?), false)?;
            backend.rename(&from, &to)?;
            save(backend, &to, &new_path)
        }),
        ((Some(from), _), _) => send_from(vault, cx, move |backend| backend.delete(&from)),
        (_, (Some(to), _)) => send_from(vault, cx, move |backend| save(backend, &to, &new_path)),
        ((_, Some(from)), (_, Some(to))) => send_from(vault, cx, move |backend| backend.rename_folder(&from, &to)),
        ((_, Some(from)), _) => send_from(vault, cx, move |backend| backend.delete_folder(&from)),
        // A folder that comes from out of the vault has files that nobody knows.
        (_, (_, Some(to))) => send_from(vault.clone(), cx, move |backend| {
            for file in lettera_disk::readable_files(&new_path).unwrap_or_default() {
                let key = format!("{to}/{}", file.key);
                if let Some(path) = place(&vault, &key) {
                    save(backend, &key, &path)?;
                }
            }
            Ok(())
        }),
        _ => {}
    }
}

/// A file or a folder is not there any more.
pub fn deleted(path: &str, cx: &App) {
    let Some(vault) = travels(cx) else { return };
    match known(&vault, path) {
        (Some(key), _) => send_from(vault, cx, move |backend| backend.delete(&key)),
        (_, Some(folder)) => send_from(vault, cx, move |backend| backend.delete_folder(&folder)),
        _ => {}
    }
}

// What the others do.

/// What became of a text that came.
enum Came {
    Written(PathBuf),
    /// The file had a text that is not in the document: it is in this one now.
    Apart(PathBuf, PathBuf),
    /// The file could not be written: the text is in the folder of the app in the vault, if there it could.
    Aside(bool),
    /// There was nothing to do.
    Nothing,
}

/// The names for a copy of a file: the first one, and those after.
type CopyNames = (SharedString, SharedString);

/// Puts together a file and its document, and writes what comes of it. What only this device had is kept: in a version
/// where both changed the same file, in a file of its own where the two had nothing in common.
fn receive(backend: &dyn Backend, folder: &str, key: &str, history: Option<&Path>, names: &CopyNames) -> Result<Came, String> {
    let Some(path) = place(folder, key) else { return Ok(Came::Nothing) };
    backend.use_vault(folder)?;
    let old = match std::fs::symlink_metadata(&path) {
        Ok(_) if !has_that_name(folder, &path) => Some(Err("another file has almost the same name".to_owned())),
        Ok(_) => Some(read(&path)),
        Err(_) => None,
    };
    let Some(file) = backend.receive(key, old.as_ref().and_then(|old| old.as_deref().ok()))? else { return Ok(Came::Nothing) };
    let aside = || {
        // What someone wrote is not to be lost for a folder that is only to read.
        let aside = vault::pending_path_of(folder, key).map(|path| write(Path::new(&path), &file.content));
        Ok(Came::Aside(matches!(aside, Some(Ok(_)))))
    };
    let mut apart = None;
    match &old {
        Some(Ok(old)) if *old == file.content => return backend.written(&file).map(|()| Came::Nothing),
        Some(Ok(_)) if file.displaced => {
            apart = Some(files::copy_beside(&path, names)?);
        }
        // The two can have changed the same words: how they were here can be had back.
        Some(Ok(old)) if file.merged => {
            if let Some(history) = history {
                versions::write(history, old)?;
            }
        }
        Some(Ok(_)) => {}
        // Nobody knows what is in it: it stays.
        Some(Err(error)) => {
            crate::report::complain!("{} cannot be read: {error}", path.display());
            return aside();
        }
        None => {}
    }
    if let Err(error) = write(&path, &file.content) {
        crate::report::complain!("{} was not written: {error}", path.display());
        if let Some(copy) = apart {
            // The file still has that text: a copy for each time that this is tried is of no use.
            std::fs::remove_file(copy).ok();
        }
        return aside();
    }
    backend.written(&file)?;
    if let Some(copy) = &apart
        && let Some(key) = vault::key(folder, &copy.to_string_lossy(), IGNORE_CASE)
    {
        save(backend, &key, copy)?;
    }
    Ok(match apart {
        Some(copy) => Came::Apart(path, copy),
        None => Came::Written(path),
    })
}

/// Stops the saves of all the windows, until what it gives is dropped. A text that comes would go over one that was
/// saved a moment ago, and that its document does not have yet.
async fn hold(cx: &mut AsyncApp) -> Vec<OwnedMutexGuard<()>> {
    let turns = cx.update(|cx| {
        let windows = cx.windows().into_iter().filter_map(|window| window.downcast::<LetteraWindow>());
        windows.filter_map(|window| window.read_with(cx, |this, _| this.turn.clone()).ok()).collect::<Vec<_>>()
    });
    let mut held = Vec::new();
    for turn in turns {
        held.push(turn.lock_owned().await);
    }
    held
}

async fn hear(event: SyncEvent, cx: &mut AsyncApp) {
    let key = match &event {
        SyncEvent::PeersChanged(count) => {
            let count = *count;
            return cx.update(|cx| {
                cx.global_mut::<Sync>().status.peer_count = count;
                cx.refresh_windows();
            });
        }
        SyncEvent::StateChanged(status) => {
            let status = status.clone();
            return cx.update(|cx| {
                cx.global_mut::<Sync>().status = status;
                cx.refresh_windows();
            });
        }
        SyncEvent::DocumentUpdated(meta) | SyncEvent::DocumentDeleted(meta) => meta.path.clone(),
        SyncEvent::DocumentMoved { to, .. } => Some(to.clone()),
    };
    // Without a path it is of a time before the vaults.
    let Some(key) = key else { return };
    if let Some((file, place)) = location::parse_key(&key) {
        if matches!(event, SyncEvent::DocumentUpdated(_)) {
            let text = cx.update(|cx| ask(cx, move |backend| backend.get(&key))).await;
            if let Ok(Ok(Some(text))) = text {
                cx.update(|cx| take_settings(file, place, &text, cx));
            }
        }
        return;
    }
    let folder = cx.update(|cx| cx.global::<Environment>().settings.vault_folder.clone());
    // With another vault all is going to be compared, and this is not of its files.
    let is_other = cx.update(|cx| cx.global::<Sync>().compared.as_ref().is_some_and(|compared| *compared != folder));
    if folder.is_empty() || is_other {
        return;
    }
    // A folder with its name must not be made: it could be the place of a disk that is not there.
    let backend = cx.update(|cx| cx.global::<Sync>().backend.clone());
    let is_there = cx.background_spawn({
        let folder = folder.clone();
        async move { backend.is_there(&folder) }
    });
    if !is_there.await {
        return cx.update(|cx| {
            let sync = cx.global_mut::<Sync>();
            sync.missing();
            sync.late.push((folder, event));
            cx.refresh_windows();
        });
    }
    match event {
        SyncEvent::DocumentUpdated(_) => updated(folder, key, cx).await,
        SyncEvent::DocumentDeleted(_) => thrown_away(&folder, &key, cx).await,
        SyncEvent::DocumentMoved { from, .. } => moved(&folder, &from, &key, cx).await,
        SyncEvent::PeersChanged(_) | SyncEvent::StateChanged(_) => {}
    }
}

async fn updated(folder: String, key: String, cx: &mut AsyncApp) {
    let held = hold(cx).await;
    let came = cx.update(|cx| {
        let history = place(&folder, &key).and_then(|path| versions::folder_of(&path.to_string_lossy(), cx));
        let texts = &cx.global::<Environment>().texts;
        let names = (texts.get("fileMenu.copyName"), texts.get("fileMenu.copyNameN"));
        let key = key.clone();
        ask(cx, move |backend| receive(backend, &folder, &key, history.as_deref(), &names))
    });
    let came = came.await;
    drop(held);
    cx.update(|cx| {
        let shows = |path: PathBuf, cx: &mut App| {
            in_windows(cx, move |this, window, cx| this.changed_elsewhere(&path.to_string_lossy(), window, cx));
        };
        match came {
            Ok(Ok(Came::Written(path))) => shows(path, cx),
            Ok(Ok(Came::Apart(path, copy))) => {
                shows(path, cx);
                tell(Mood::Careful, "sync.apart", "sync.apartDesc", file_name(&copy.to_string_lossy()), cx);
            }
            Ok(Ok(Came::Aside(true))) => tell(Mood::Careful, "sync.parked", "sync.parkedDesc", file_name(&key), cx),
            Ok(Err(error)) => crate::report::complain!("{key} was not synchronized: {error}"),
            Ok(Ok(Came::Aside(false) | Came::Nothing)) | Err(_) => {}
        }
    });
}

/// A file has another name on the other devices. Left where it was, it would go back to them as a new one.
async fn moved(folder: &str, from: &str, to: &str, cx: &mut AsyncApp) {
    let (Some(old), Some(new)) = (place(folder, from), place(folder, to)) else { return };
    let held = hold(cx).await;
    let renamed = cx.background_spawn({
        let (old, new) = (old.clone(), new.clone());
        let is_same = IGNORE_CASE && from.to_lowercase() == to.to_lowercase();
        let vault = is_same.then(|| PathBuf::from(folder));
        async move {
            if !old.is_file() {
                return Ok(false);
            }
            std::fs::create_dir_all(new.parent().unwrap_or(&new)).map_err(|error| error.to_string())?;
            lettera_disk::rename(&old, &new)?;
            if let Some(vault) = vault {
                match_folders(&vault, &new);
            }
            Ok::<_, String>(true)
        }
    });
    match renamed.await {
        Ok(true) => cx.update(|cx| {
            let (from, to) = (from.to_owned(), to.to_owned());
            send(cx, move |backend| backend.followed(&from, Some(&to)));
            let (old, new) = (old.to_string_lossy().into_owned(), new.to_string_lossy().into_owned());
            in_windows(cx, move |this, window, cx| this.has_moved(&old, &new, window, cx));
        }),
        // One that takes its name is not of this document.
        Ok(false) => gone(from, cx),
        // There is a file with the new name already: that one stays.
        Err(error) if error == lettera_disk::FILE_EXISTS => {
            drop(held);
            thrown_away(folder, from, cx).await;
            gone(from, cx);
        }
        Err(error) => crate::report::complain!("{} was not moved: {error}", old.display()),
    }
}

/// There is no file any more to move after its document.
fn gone(from: &str, cx: &mut AsyncApp) {
    let from = from.to_owned();
    cx.update(|cx| send(cx, move |backend| backend.followed(&from, None)));
}

/// Gives the folders of a file the capitals of its path: to rename a file does not change them where the disk makes no
/// difference.
fn match_folders(vault: &Path, file: &Path) {
    let mut folders: Vec<&Path> = file.ancestors().skip(1).take_while(|above| *above != vault).collect();
    folders.reverse();
    for wanted in folders {
        let (Some(name), Some(parent)) = (wanted.file_name().and_then(|name| name.to_str()), wanted.parent()) else { return };
        let entries = std::fs::read_dir(parent).into_iter().flatten().flatten();
        let names: Vec<String> = entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
        if names.iter().any(|other| other == name) {
            continue;
        }
        let other = names.iter().find(|other| other.to_lowercase() == name.to_lowercase());
        if let Some(Err(error)) = other.map(|other| std::fs::rename(parent.join(other), wanted)) {
            crate::report::complain!("{} has other capitals: {error}", wanted.display());
        }
    }
}

/// Moves to the trash a file that was deleted on another device: a mistake there must have a remedy here.
async fn thrown_away(folder: &str, key: &str, cx: &mut AsyncApp) {
    let Some(path) = place(folder, key) else { return };
    // A save that has started would make it again.
    let _held = hold(cx).await;
    let thrown = cx.background_spawn({
        let path = path.clone();
        async move { path.is_file().then(|| files::move_to_trash(&path)) }
    });
    let Some(thrown) = thrown.await else { return };
    cx.update(|cx| {
        let name = file_name(key);
        if thrown.is_err() {
            // It stays, and can go back to the others.
            return tell(Mood::Careful, "sync.notDeleted", "sync.notDeletedDesc", name, cx);
        }
        tell(Mood::News, "sync.deletedFromDevice", "sync.deletedFromDeviceDesc", name, cx);
        in_windows(cx, move |this, window, cx| this.gone_elsewhere(&path.to_string_lossy(), window, cx));
    });
}

fn in_windows(cx: &mut App, run: impl Fn(&mut LetteraWindow, &mut Window, &mut Context<LetteraWindow>)) {
    for window in cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()) {
        window.update(cx, |this, window, cx| run(this, window, cx)).ok();
    }
}

fn files_changed(cx: &mut App) {
    in_windows(cx, |this, _, cx| this.read_files(cx));
    cx.refresh_windows();
}

/// Tells the window in front, or the first one if the user is in another app.
fn tell(mood: Mood, text: &str, detail: &str, name: &str, cx: &mut App) {
    let texts = &cx.global::<Environment>().texts;
    let (text, detail) = (texts.get(text), texts.with(detail, "name", name));
    if let Some(window) = crate::front(cx) {
        window.update(cx, |this, _, cx| this.notify(mood, &format!("sync:{name}"), text, Some(detail), None, cx)).ok();
    }
}

/// Takes the settings, the keys, the snippets, the looks of the cards or the statistics of another device, if they are
/// of the same place as those of here.
fn take_settings(which: ConfigFile, place: ConfigLocation, text: &str, cx: &mut App) {
    let environment = cx.global::<Environment>();
    if [environment.wanted_place(), environment.place()] != [place; 2] {
        return;
    }
    let mut names = Names::default();
    if which == ConfigFile::WritingStats {
        return writing::receive(text, cx);
    }
    // They are written here, and not sent back.
    let share = cx.global_mut::<Environment>().share.take();
    match which {
        ConfigFile::Settings => {
            if let file::Opened::Read { object, .. } = file::open(which.name(), Some(text), &mut names) {
                let mut ids = 0;
                settings_panel::change(cx, |settings| {
                    settings.apply(&location::shared_settings(&object), &mut || {
                        ids += 1;
                        format!("mix-{ids}")
                    });
                });
            }
        }
        ConfigFile::Keybindings => {
            if let file::OpenedList::Read { entries, .. } = file::open_keybindings(Some(text), &mut names) {
                let environment = cx.global_mut::<Environment>();
                environment.shortcuts = entries;
                environment.save_shortcuts();
                menus::bind_keys(cx);
            }
        }
        ConfigFile::Snippets => {
            if let file::OpenedList::Read { entries, .. } = snippets::open(Some(text), &mut names) {
                let environment = cx.global_mut::<Environment>();
                environment.snippets = entries;
                environment.save_snippets();
            }
        }
        ConfigFile::CardPresets => {
            if let file::OpenedList::Read { entries, .. } = presets::open(Some(text), &mut names) {
                let environment = cx.global_mut::<Environment>();
                environment.presets = entries;
                environment.save_presets();
            }
        }
        ConfigFile::WritingStats => {}
    }
    cx.global_mut::<Environment>().share = share;
    settings_panel::changed(false, Ok(()), cx);
}

/// Looks at how the network is, and at the vault: it can have come back, or be another one.
async fn look(cx: &mut AsyncApp) {
    let now = cx.update(|cx| {
        let sync = cx.global::<Sync>();
        (sync.status.running && !sync.busy).then(|| (sync.backend.clone(), cx.global::<Environment>().settings.vault_folder.clone()))
    });
    let Some((backend, folder)) = now else { return };
    let looked = cx.background_spawn({
        let folder = folder.clone();
        async move { (backend.status(), backend.is_there(&folder)) }
    });
    let (status, there) = looked.await;
    let late = cx.update(|cx| {
        let sync = cx.global_mut::<Sync>();
        // Something was asked meanwhile, and knows better.
        if sync.busy || !sync.status.running {
            return None;
        }
        if let Ok(status) = status {
            sync.status = status;
        }
        cx.refresh_windows();
        let sync = cx.global_mut::<Sync>();
        if folder.is_empty() || !there {
            sync.missing();
            return None;
        }
        sync.there = Some(true);
        if sync.compared.as_ref() == Some(&folder) {
            return None;
        }
        sync.compared = Some(folder.clone());
        Some(std::mem::take(&mut sync.late))
    });
    let Some(late) = late else { return };
    for (vault, event) in late {
        if vault == folder {
            hear(event, cx).await;
        }
    }
    // What was moved elsewhere goes there first: at the old place it would be a new file for the others.
    let moves = cx.update(|cx| {
        let folder = folder.clone();
        ask(cx, move |backend| {
            backend.use_vault(&folder)?;
            backend.moves()
        })
    });
    for (from, to) in moves.await.ok().and_then(Result::ok).unwrap_or_default() {
        moved(&folder, &from, &to, cx).await;
    }
    let compared = cx.update(|cx| {
        let folder = folder.clone();
        ask(cx, move |backend| compare(backend, &folder))
    });
    match compared.await {
        Ok(Ok(behind)) => {
            for key in behind {
                updated(folder.clone(), key, cx).await;
            }
        }
        Ok(Err(error)) => {
            crate::report::complain!("the vault was not compared: {error}");
            // Until it can be.
            cx.update(|cx| cx.global_mut::<Sync>().compared = None);
        }
        Err(_) => {}
    }
    cx.update(files_changed);
}

impl LetteraWindow {
    /// Another device changed a file, that is on the disk now.
    fn changed_elsewhere(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.read_files(cx);
        if self.tabs_of(path).is_empty() {
            return;
        }
        let words = ["sync.updatedFromDevice", "sync.conflict", "sync.conflictDesc"];
        self.reload_saying(path.to_owned(), false, words, window, cx);
    }

    /// Another device deleted a file. Who has changes to it keeps them, and can save it again.
    fn gone_elsewhere(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let unsaved = self.tabs_of(path).into_iter().any(|id| self.panes.tab(id).is_some_and(|tab| tab.unsaved));
        if !unsaved {
            self.are_gone(&[(Ok(()), path.to_owned())], window, cx);
        }
        self.read_files(cx);
    }
}

/// What the network does now, in words: if it is going, if something is wrong, and how many devices there are.
pub fn state(cx: &App) -> Option<(SharedString, bool, usize)> {
    let sync = cx.try_global::<Sync>().filter(|sync| sync.status.running)?;
    let Environment { settings, texts, .. } = cx.global::<Environment>();
    let count = sync.status.peer_count;
    let key = match sync.pause(&settings.vault_folder) {
        Some(Pause::NoVault) => "sync.indicator.pausedNoVault",
        Some(Pause::Missing) => "sync.indicator.pausedMissingVault",
        None if count == 0 => "sync.indicator.waiting",
        None => return Some((texts.with("sync.indicator.connected", "peers", &count.to_string()), false, count)),
    };
    Some((texts.get(key), key.contains("paused"), count))
}
