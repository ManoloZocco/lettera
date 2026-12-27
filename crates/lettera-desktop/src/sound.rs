//! The sounds, between the settings, the files and the sound card: the keyboard that clicks while one
//! writes, and the mixer. What they sound like is in `lettera-sound`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::Shared;
use futures::{FutureExt, StreamExt};
use gpui::{App, AppContext, AsyncApp, BorrowAppContext, Global, Keystroke, Modifiers, ModifiersChangedEvent, Task};
use lettera_config::ambient::{Channel, Variant};
use lettera_config::json;
use lettera_config::settings::TypingSound;
use lettera_sound::ambient::{Ambient, Status};
use lettera_sound::files::{self, Recording};
use lettera_sound::keys;
use lettera_sound::noise::noise;
use lettera_sound::strikes::Strikes;
use lettera_sound::typing::{Manifest, Pack, Typing};
use lettera_sound::Sound;

use crate::{Environment, resources, time};

/// The rate until there is a sound card.
const RATE: u32 = 48_000;
/// After this long without a sound the card rests.
const REST: Duration = Duration::from_secs(30);
/// How many samples the card asks for at a time, on a Mac: a key can only be heard from the next time on. The 512
/// that it asks for by itself are 10 milliseconds, and the ear can tell.
const FRAMES: u32 = 128;
/// Before looking for a card again, where there was none.
const RETRY: i64 = 5000;

/// What makes the samples. The sound card has it too.
pub(crate) struct Engine {
    pub typing: Typing,
    pub ambient: Ambient,
}

impl Engine {
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0., 0.]);
        self.typing.render(out);
        self.ambient.render(out);
    }
}

type Shares = Arc<Mutex<Engine>>;

/// Who has the engine only writes some numbers in it: what is there is good also after a panic.
fn lock(engine: &Shares) -> MutexGuard<'_, Engine> {
    engine.lock().unwrap_or_else(PoisonError::into_inner)
}

type Fetch = dyn Fn(&Recording, &dyn Fn(u64)) -> Result<Vec<u8>, String> + Send + Sync;

/// Where the recordings come from.
#[derive(Clone)]
pub(crate) struct Source {
    /// Downloads one, and says how many bytes have come.
    pub fetch: Arc<Fetch>,
    /// If the bytes are those of the catalog.
    pub is: fn(&Recording, &[u8]) -> bool,
    pub decode: fn(&Recording, &[u8]) -> Option<Sound>,
}

/// What happens when a recording has come.
type Then = Rc<dyn Fn(&mut App)>;

/// Something that is coming, or that did not come.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Download {
    /// From 0 to 1.
    Going(f32),
    Failed,
}

pub(crate) struct Sounds {
    engine: Shares,
    /// Without it the sounds are made, but nobody hears them.
    has_card: bool,
    card: Option<Arc<Mutex<cpal::Stream>>>,
    opening: bool,
    resting: bool,
    /// When there was no card, or it went away.
    no_card_at: i64,
    /// Something was heard since the card was looked at.
    used: bool,
    keyboard: TypingSound,
    typing_volume: f64,
    strikes: Strikes,
    modifiers: Modifiers,
    caps_lock: bool,
    held_modifiers: HashSet<String>,
    dice: Dice,
    folder: PathBuf,
    source: Source,
    here: HashSet<&'static str>,
    downloads: HashMap<&'static str, Download>,
    coming: HashMap<&'static str, Shared<Task<bool>>>,
    /// What the user chose last for each channel, and what it does when it has come.
    wanted: HashMap<&'static str, (Variant, Then)>,
}

impl Global for Sounds {}

/// Numbers from 0 to 1 without an order (SplitMix64).
struct Dice(u64);

impl Dice {
    fn new() -> Self {
        Self(time::now_ms() as u64)
    }

    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// Where the recordings are: the same folder as today's app, that keeps the same files.
fn recordings() -> PathBuf {
    let of = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = of("HOME").unwrap_or_default();
    let caches = match std::env::consts::OS {
        "macos" => home.join("Library/Caches"),
        "windows" => of("LOCALAPPDATA").unwrap_or_default(),
        _ => of("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache")),
    };
    caches.join("lettera").join("ambient")
}

/// From the page of the releases. Never more than what the catalog says.
fn from_the_web(recording: &Recording, progress: &dyn Fn(u64)) -> Result<Vec<u8>, String> {
    crate::web::get(&recording.url, recording.size, &|done, _| progress(done))
}

/// Starts to follow the settings and the keys, with the sound card.
#[cfg_attr(test, allow(dead_code))] // The tests have no card and no network.
pub fn start(cx: &mut App) {
    let source = Source { fetch: Arc::new(from_the_web), is: Recording::is, decode: Recording::decode };
    install(true, recordings(), source, cx);
    #[cfg(target_os = "macos")]
    macos::follow_keys(cx);
    cx.intercept_keystrokes(|event, _, cx| {
        // On a Mac only the keys without a known place come from here.
        if physical().is_none() {
            pressed(&event.keystroke, cx);
        }
    })
    .detach();
}

pub(crate) fn install(has_card: bool, folder: PathBuf, source: Source, cx: &mut App) {
    let is_here = |recording: &&Recording| {
        std::fs::metadata(folder.join(&recording.file)).is_ok_and(|file| file.len() == recording.size)
    };
    let here = Recording::all().iter().filter(is_here).map(|recording| recording.variant.id()).collect();
    cx.set_global(Sounds {
        engine: Arc::new(Mutex::new(Engine { typing: Typing::new(RATE), ambient: Ambient::new(RATE) })),
        has_card,
        card: None,
        opening: false,
        resting: false,
        no_card_at: 0,
        used: false,
        keyboard: TypingSound::None,
        typing_volume: cx.global::<Environment>().settings.typing_volume,
        strikes: Strikes::default(),
        modifiers: Modifiers::default(),
        caps_lock: false,
        held_modifiers: HashSet::new(),
        dice: Dice::new(),
        folder,
        source,
        here,
        downloads: HashMap::new(),
        coming: HashMap::new(),
        wanted: HashMap::new(),
    });
    follow_settings(false, cx);
}

/// The settings may have changed. Who chooses a keyboard, or how loud it is, hears it at once.
pub fn follow(cx: &mut App) {
    follow_settings(true, cx);
}

fn follow_settings(by_the_user: bool, cx: &mut App) {
    if !cx.has_global::<Sounds>() {
        return;
    }
    let settings = &cx.global::<Environment>().settings;
    let (keyboard, typing_volume) = (settings.typing_sound, settings.typing_volume);
    let (mix, playing, volume) = (settings.ambient_mix.clone(), settings.ambient_playing, settings.ambient_volume);
    let (needed, sounding, new_keyboard, new_volume) = cx.update_global(|sounds: &mut Sounds, _| {
        let mut engine = lock(&sounds.engine);
        engine.typing.set_volume(typing_volume as f32);
        let needed = engine.ambient.apply(&mix, playing, volume);
        let sounding = !engine.ambient.is_silent() || !needed.is_empty();
        drop(engine);
        let before = std::mem::replace(&mut sounds.keyboard, keyboard);
        let new_volume = std::mem::replace(&mut sounds.typing_volume, typing_volume) != typing_volume;
        (needed, sounding, before != keyboard, new_volume)
    });
    if sounding {
        wake(cx);
    }
    for variant in needed {
        load(variant, cx);
    }
    if new_keyboard {
        load_keyboard(keyboard, by_the_user, cx);
    } else if new_volume && by_the_user {
        tap(cx);
    }
}

// The files.

fn read_keyboard(folder: &Path) -> Option<Pack> {
    let manifest = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
    let manifest = Manifest::from_json(&json::parse(&manifest).ok()?);
    let read = |file: &str| Some((file.to_owned(), files::wav(&std::fs::read(folder.join(file)).ok()?)?));
    Some(Pack::new(&manifest, &manifest.files().into_iter().filter_map(read).collect()))
}

fn load_keyboard(keyboard: TypingSound, then_tap: bool, cx: &mut App) {
    let name = match keyboard {
        TypingSound::None => return lock(&cx.global::<Sounds>().engine).typing.set_pack(None),
        TypingSound::CherryMx => "cherry-mx-black",
        TypingSound::CherryMxBrown => "cherry-mx-brown",
    };
    wake(cx);
    let pack = cx.background_spawn(async move { read_keyboard(&resources("sounds", "public/sounds").join(name)) });
    cx.spawn(async move |cx| {
        let pack = pack.await;
        if pack.is_none() {
            crate::report::complain!("the sounds of {name} could not be read");
        }
        cx.update(|cx| {
            let sounds = cx.global::<Sounds>();
            // Meanwhile the user may have chosen another one.
            if sounds.keyboard == keyboard {
                lock(&sounds.engine).typing.set_pack(pack);
                if then_tap {
                    tap(cx);
                }
            }
        });
    })
    .detach();
}

/// Gives the engine a sound of the mixer: a noise is made, a recording is read, or first downloaded.
fn load(variant: Variant, cx: &mut App) {
    let Some(recording) = Recording::of(variant) else {
        let mut dice = Dice::new();
        let sound = cx.background_spawn(async move { noise(variant, RATE, &mut || dice.roll()) });
        cx.spawn(async move |cx| {
            let sound = sound.await;
            loaded(variant, sound, cx);
        })
        .detach();
        return;
    };
    let sounds = cx.global::<Sounds>();
    let (path, source) = (sounds.folder.join(&recording.file), sounds.source.clone());
    let read = move || {
        let bytes = std::fs::read(&path).ok()?;
        (source.is)(recording, &bytes).then(|| (source.decode)(recording, &bytes)).flatten()
    };
    let first = cx.background_spawn({
        let read = read.clone();
        async move { read() }
    });
    cx.spawn(async move |cx| {
        let mut sound = first.await;
        if sound.is_none() {
            let coming = cx.update(|cx| {
                cx.global_mut::<Sounds>().here.remove(variant.id());
                download(recording, cx)
            });
            if coming.await {
                sound = cx.background_spawn(async move { read() }).await;
            }
        }
        loaded(variant, sound, cx);
    })
    .detach();
}

fn loaded(variant: Variant, sound: Option<Sound>, cx: &mut AsyncApp) {
    cx.update(|cx| {
        cx.update_global(|sounds: &mut Sounds, _| lock(&sounds.engine).ambient.loaded(variant, sound));
        wake(cx);
    });
}

/// Downloads a recording, once also if more than one asks for it. Answers if it is there.
fn download(recording: &'static Recording, cx: &mut App) -> Shared<Task<bool>> {
    let id = recording.variant.id();
    let sounds = cx.global_mut::<Sounds>();
    if let Some(coming) = sounds.coming.get(id) {
        return coming.clone();
    }
    sounds.downloads.insert(id, Download::Going(0.));
    let (source, path) = (sounds.source.clone(), sounds.folder.join(&recording.file));
    let (tell, mut told) = unbounded();
    let work = cx.background_spawn(async move {
        let bytes = (source.fetch)(recording, &|bytes| drop(tell.unbounded_send(bytes)))?;
        if !(source.is)(recording, &bytes) {
            return Err("this is not the file of the catalog".to_owned());
        }
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|error| error.to_string())?;
        lettera_disk::atomic_write(&path, &bytes)
    });
    let task = cx.spawn(async move |cx| {
        while let Some(bytes) = told.next().await {
            cx.update_global(|sounds: &mut Sounds, _| {
                let part = bytes as f32 / recording.size.max(1) as f32;
                sounds.downloads.insert(id, Download::Going(part.min(1.)));
            });
        }
        let done = work.await;
        if let Err(error) = &done {
            crate::report::complain!("{} was not downloaded: {error}", recording.file);
        }
        cx.update_global(|sounds: &mut Sounds, _| {
            sounds.coming.remove(id);
            if done.is_ok() {
                sounds.here.insert(id);
                sounds.downloads.remove(id);
            } else {
                sounds.downloads.insert(id, Download::Failed);
            }
        });
        done.is_ok()
    });
    let task = task.shared();
    cx.global_mut::<Sounds>().coming.insert(id, task.clone());
    task
}

/// Does something for which a sound has to be here: at once, or when it has come. If meanwhile the user
/// chooses another one for the same channel, it does nothing.
pub(crate) fn with(variant: Variant, then: Then, cx: &mut App) {
    let channel = variant.channel().id();
    let sounds = cx.global_mut::<Sounds>();
    sounds.wanted.insert(channel, (variant, then.clone()));
    let recording = Recording::of(variant).filter(|_| !sounds.here.contains(variant.id()));
    let Some(recording) = recording else { return then(cx) };
    let coming = download(recording, cx);
    cx.spawn(async move |cx| {
        if coming.await {
            cx.update(|cx| {
                let wanted = cx.global::<Sounds>().wanted.get(channel);
                if wanted.is_some_and(|(_, now)| Rc::ptr_eq(now, &then)) {
                    then(cx);
                }
            });
        }
    })
    .detach();
}

/// Tries again what did not come.
pub(crate) fn again(channel: Channel, cx: &mut App) {
    let now = cx.global::<Environment>().settings.ambient_mix[channel].variant;
    let sounds = cx.global::<Sounds>();
    let Some((variant, _)) = sounds.coming(channel, now) else { return };
    // What is missing can be a choice of the user, or be in the mix since before.
    let chosen = sounds.wanted.get(channel.id()).filter(|(wanted, _)| *wanted == variant).map(|(_, then)| then.clone());
    let then = move |cx: &mut App| {
        if let Some(chosen) = &chosen {
            chosen(cx);
        }
        lock(&cx.global::<Sounds>().engine).ambient.retry(channel);
        follow_settings(false, cx);
    };
    with(variant, Rc::new(then), cx);
}

impl Sounds {
    /// What a channel is waiting for, or could not have; not the sound that it plays now.
    pub fn coming(&self, channel: Channel, now: Variant) -> Option<(Variant, Download)> {
        let wanted = self.wanted.get(channel.id()).map(|(variant, _)| *variant);
        [wanted, Some(now)].into_iter().flatten().find_map(|variant| Some((variant, *self.downloads.get(variant.id())?)))
    }

    /// The bytes that are still to be downloaded for a sound.
    pub fn to_download(&self, variant: Variant) -> Option<u64> {
        Recording::of(variant).filter(|_| !self.here.contains(variant.id())).map(|recording| recording.size)
    }

    pub fn status(&self, channel: Channel) -> Status {
        lock(&self.engine).ambient.status(channel)
    }

    #[cfg(test)]
    pub fn render(&self, frames: usize) -> Vec<[f32; 2]> {
        let mut out = vec![[0., 0.]; frames];
        lock(&self.engine).render(&mut out);
        out
    }
}

// The keys.

/// The key of the event that is being answered.
#[cfg(target_os = "macos")]
fn physical() -> Option<String> {
    Some(keys::of_mac(lettera_editor::macos::key_code()?)?.to_owned())
}

#[cfg(not(target_os = "macos"))]
fn physical() -> Option<String> {
    None
}

/// The key with the name that browsers give it; one that has none keeps its own, and sounds as the others.
fn code_of(key: &Keystroke) -> String {
    physical().or_else(|| keys::of_char(&key.key)).unwrap_or_else(|| key.key.clone())
}

fn is_silent(cx: &App) -> bool {
    cx.try_global::<Sounds>().is_none_or(|sounds| sounds.keyboard == TypingSound::None)
}

pub(crate) fn pressed(key: &Keystroke, cx: &mut App) {
    // GPUI says so of a modifier that was pressed alone, when it comes up.
    let is_modifier = ["shift", "control", "alt", "platform", "function"].contains(&key.key.as_str());
    if is_silent(cx) || is_modifier {
        return;
    }
    strike(&code_of(key), false, cx);
}

fn strike(code: &str, repeated: bool, cx: &mut App) {
    if cx.global_mut::<Sounds>().strikes.press(code, repeated, false) {
        press(code, cx);
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use gpui::App;
    use lettera_sound::keys;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};

    /// Hears the keys as they come. GPUI knows of an arrow only after the input methods had it, some milliseconds
    /// later than a letter, and the ear can tell.
    pub(super) fn follow_keys(cx: &App) {
        const KEY_DOWN: u64 = 1 << 10;
        let cx = cx.to_async();
        let heard = RcBlock::new(move |event: NonNull<AnyObject>| -> *mut AnyObject {
            // SAFETY: AppKit gives an event of a key that goes down.
            if let Some((code, repeated)) = unsafe { key_of(event.as_ref()) } {
                cx.update(|cx| {
                    if !super::is_silent(cx) {
                        super::strike(code, repeated, cx);
                    }
                });
            }
            event.as_ptr()
        });
        // SAFETY: a class method of NSEvent, with the types that it declares. The app keeps what comes back, and listens
        // as long as it lives.
        unsafe {
            let _: Option<Retained<AnyObject>> =
                msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: KEY_DOWN, handler: &*heard];
        }
    }

    /// Not those of a panel of the system, such as the one that asks where to save.
    unsafe fn key_of(event: &AnyObject) -> Option<(&'static str, bool)> {
        // SAFETY: methods of NSEvent and NSObject, with their types.
        unsafe {
            let window: Option<Retained<AnyObject>> = msg_send![event, window];
            let ours = AnyClass::get(c"GPUIWindow")?;
            let is_ours: Bool = msg_send![&window?, isKindOfClass: ours];
            let (number, repeated): (u16, Bool) = (msg_send![event, keyCode], msg_send![event, isARepeat]);
            is_ours.as_bool().then_some(())?;
            Some((keys::of_mac(number)?, repeated.as_bool()))
        }
    }
}

fn press(code: &str, cx: &mut App) {
    let sounds = cx.global_mut::<Sounds>();
    let dice = &mut sounds.dice;
    lock(&sounds.engine).typing.press(code, time::now_ms() as f64, &mut || dice.roll());
    wake(cx);
}

/// A click for who is choosing.
fn tap(cx: &mut App) {
    let sounds = cx.global_mut::<Sounds>();
    let dice = &mut sounds.dice;
    lock(&sounds.engine).typing.tap(None, time::now_ms() as f64, &mut || dice.roll());
    wake(cx);
}

pub(crate) fn released(key: &Keystroke, cx: &mut App) {
    if !is_silent(cx) {
        release(&code_of(key), cx);
    }
}

fn release(code: &str, cx: &mut App) {
    let sounds = cx.global_mut::<Sounds>();
    sounds.strikes.release(code, false);
    let dice = &mut sounds.dice;
    lock(&sounds.engine).typing.release(code, &mut || dice.roll());
}

/// The keys of these modifiers, on the left where nobody says the side.
fn codes_of(modifiers: Modifiers) -> impl Iterator<Item = &'static str> {
    [
        (modifiers.shift, "ShiftLeft"),
        (modifiers.control, "ControlLeft"),
        (modifiers.alt, "AltLeft"),
        (modifiers.platform, "MetaLeft"),
        (modifiers.function, "Fn"),
    ]
    .into_iter()
    .filter_map(|(on, code)| on.then_some(code))
}

/// A modifier went down or came up, or the capitals were locked.
pub(crate) fn modifiers(event: &ModifiersChangedEvent, cx: &mut App) {
    if is_silent(cx) {
        return;
    }
    let sounds = cx.global_mut::<Sounds>();
    let before = std::mem::replace(&mut sounds.modifiers, event.modifiers);
    let locked = std::mem::replace(&mut sounds.caps_lock, event.capslock.on) != event.capslock.on;
    let mut up = Vec::new();
    let mut down = Vec::new();
    match physical() {
        // Each time is a press: nobody says when it comes up.
        Some(code) if code == "CapsLock" => return press(&code, cx),
        Some(code) if sounds.held_modifiers.contains(&code) => up.push(code),
        // It was already down when the window came in front.
        Some(_) if codes_of(event.modifiers).count() < codes_of(before).count() => {}
        Some(code) => down.push(code),
        None if locked => return press("CapsLock", cx),
        None => {
            up.extend(codes_of(before).filter(|code| !codes_of(event.modifiers).any(|now| now == *code)).map(Into::into));
            down.extend(codes_of(event.modifiers).filter(|code| !codes_of(before).any(|then| then == *code)).map(Into::into));
        }
    }
    for code in up {
        cx.global_mut::<Sounds>().held_modifiers.remove(&code);
        release(&code, cx);
    }
    for code in down {
        cx.global_mut::<Sounds>().held_modifiers.insert(code.clone());
        press(&code, cx);
    }
}

/// The window is not in front any more: the keys may come up without a word.
pub(crate) fn forget_keys(cx: &mut App) {
    if let Some(sounds) = cx.has_global::<Sounds>().then(|| cx.global_mut::<Sounds>()) {
        sounds.strikes.forget();
        sounds.held_modifiers.clear();
        sounds.modifiers = Modifiers::default();
    }
}

// The sound card.

/// Something has to be heard: opens the card, or wakes it.
fn wake(cx: &mut App) {
    let sounds = cx.global_mut::<Sounds>();
    sounds.used = true;
    if !sounds.has_card || sounds.opening {
        return;
    }
    if let Some(card) = &sounds.card {
        if std::mem::take(&mut sounds.resting) {
            let card = card.clone();
            // With some headphones it takes a while.
            cx.background_spawn(async move { play(&card) }).detach();
            watch(cx);
        }
        return;
    }
    if time::now_ms() - sounds.no_card_at < RETRY {
        return;
    }
    sounds.opening = true;
    let engine = sounds.engine.clone();
    let (broken, mut breaks) = unbounded();
    let card = cx.background_spawn(async move { open(engine, broken) });
    cx.spawn(async move |cx| {
        let card = card.await;
        let opened = card.is_ok();
        cx.update(|cx| {
            let sounds = cx.global_mut::<Sounds>();
            (sounds.opening, sounds.resting) = (false, false);
            match card {
                Ok(card) => {
                    sounds.card = Some(Arc::new(Mutex::new(card)));
                    watch(cx);
                }
                Err(error) => {
                    crate::report::complain!("no sound: {error}");
                    sounds.no_card_at = time::now_ms();
                }
            }
        });
        // The headphones were taken away, or another card was chosen: on with the one of now.
        if opened && breaks.next().await.is_some() {
            cx.update(|cx| {
                let sounds = cx.global_mut::<Sounds>();
                sounds.card = None;
                if !lock(&sounds.engine).ambient.is_silent() || sounds.keyboard != TypingSound::None {
                    wake(cx);
                }
            });
        }
    })
    .detach();
}

fn play(card: &Mutex<cpal::Stream>) {
    if let Err(error) = card.lock().unwrap_or_else(PoisonError::into_inner).play() {
        crate::report::complain!("no sound: {error}");
    }
}

/// Lets the card rest when nobody has heard anything for a while: open, it would keep the computer awake.
fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(REST).await;
            let rests = cx.update(|cx| {
                let sounds = cx.global_mut::<Sounds>();
                let Some(card) = sounds.card.clone() else { return true };
                let mut engine = lock(&sounds.engine);
                engine.ambient.forget_unused(time::now_ms() as f64);
                let silent = engine.ambient.is_silent() && engine.typing.is_silent();
                drop(engine);
                sounds.resting = silent && !std::mem::take(&mut sounds.used);
                if sounds.resting {
                    card.lock().unwrap_or_else(PoisonError::into_inner).pause().ok();
                }
                sounds.resting
            });
            if rests {
                return;
            }
        }
    })
    .detach();
}

fn open(engine: Shares, broken: UnboundedSender<()>) -> Result<cpal::Stream, cpal::Error> {
    let device = cpal::default_host().default_output_device().ok_or(ErrorKind::DeviceNotAvailable)?;
    let config = device.default_output_config()?;
    {
        let mut engine = lock(&engine);
        engine.typing.set_rate(config.sample_rate());
        engine.ambient.set_rate(config.sample_rate());
    }
    let (format, frames) = (config.sample_format(), *config.buffer_size());
    let mut config: cpal::StreamConfig = config.into();
    if let (true, cpal::SupportedBufferSize::Range { min, max }) = (cfg!(target_os = "macos"), frames) {
        config.buffer_size = cpal::BufferSize::Fixed(FRAMES.max(min).min(max));
    }
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(&device, config, engine, broken),
        SampleFormat::I16 => stream::<i16>(&device, config, engine, broken),
        SampleFormat::I24 => stream::<cpal::I24>(&device, config, engine, broken),
        SampleFormat::I32 => stream::<i32>(&device, config, engine, broken),
        SampleFormat::U8 => stream::<u8>(&device, config, engine, broken),
        SampleFormat::U16 => stream::<u16>(&device, config, engine, broken),
        SampleFormat::F64 => stream::<f64>(&device, config, engine, broken),
        _ => Err(ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(stream)
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    engine: Shares,
    broken: UnboundedSender<()>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels).max(1);
    let mut frames = Vec::new();
    let write = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        frames.resize(out.len() / channels, [0f32; 2]);
        lock(&engine).render(&mut frames);
        for (to, [left, right]) in out.chunks_mut(channels).zip(&frames) {
            if let [one] = to {
                *one = T::from_sample(((left + right) / 2.).clamp(-1., 1.));
                continue;
            }
            // The left, the right, and nothing in the others.
            let all = [*left, *right].into_iter().chain(std::iter::repeat(0.));
            for (to, sample) in to.iter_mut().zip(all) {
                *to = T::from_sample(sample.clamp(-1., 1.));
            }
        }
    };
    let failed = move |error: cpal::Error| match error.kind() {
        // It goes on by itself.
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
        _ => drop(broken.unbounded_send(())),
    };
    device.build_output_stream(config, write, failed, None)
}
