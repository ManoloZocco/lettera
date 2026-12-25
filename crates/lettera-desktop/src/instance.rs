//! Only one app at a time for a folder of settings, where the system starts another one for each file
//! that is opened (Windows and Linux): the second gives its files to the first, and ends.
//!
//! Who has the lock on a file is the first. It listens on the machine only, and beside the lock it
//! writes where, with a secret that only who can read the folder knows.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;

const LOCK: &str = "instance.lock";
const PLACE: &str = "instance.json";
const DONE: &[u8] = b"ok\n";
/// The most that who calls may say.
const LIMIT: u64 = 1 << 20;
/// How long one waits for an answer of the other, that may be starting or ending.
const PATIENCE: Duration = Duration::from_secs(5);

/// The files that another start of the app was given. They may be none: the user wants to see the app.
pub struct Call {
    pub files: Vec<String>,
    caller: TcpStream,
}

impl Call {
    /// The files are taken. Without this who called starts by itself.
    pub fn done(mut self) {
        drop(self.caller.write_all(DONE));
    }
}

/// What makes this app the first, as long as it lives.
pub struct First(#[expect(dead_code, reason = "the system frees it with the file")] File);

pub enum Turn {
    First(First),
    /// The files went to the app that is open.
    Given,
}

/// Becomes the first app of the `folder`, that gets what the others are given, or gives it the files.
pub fn take_turn(folder: &Path, files: &[String], calls: UnboundedSender<Call>) -> io::Result<Turn> {
    fs::create_dir_all(folder)?;
    let lock = File::options().create(true).truncate(false).write(true).open(folder.join(LOCK))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => {
                listen(folder, calls)?;
                return Ok(Turn::First(First(lock)));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
            Err(fs::TryLockError::WouldBlock) => {}
        }
        match give(folder, files) {
            Ok(()) => return Ok(Turn::Given),
            Err(error) if start.elapsed() > PATIENCE => return Err(error),
            // It has not written yet where it is, or it is going away.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn listen(folder: &Path, calls: UnboundedSender<Call>) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let secret = uuid::Uuid::new_v4().to_string();
    let place = serde_json::json!([listener.local_addr()?.port(), secret]).to_string();
    // Never half written, for who reads it now.
    let new = folder.join(format!("{PLACE}.new"));
    drop(fs::remove_file(&new));
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&new)?.write_all(place.as_bytes())?;
    fs::rename(&new, folder.join(PLACE))?;
    std::thread::Builder::new().name("instance".into()).spawn(move || {
        for caller in listener.incoming().flatten() {
            if let Ok(call) = hear(caller, &secret)
                && calls.unbounded_send(call).is_err()
            {
                return;
            }
        }
    })?;
    Ok(())
}

/// What somebody says, if it knows the secret.
fn hear(caller: TcpStream, secret: &str) -> io::Result<Call> {
    // Who says nothing does not keep out the others.
    caller.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut line = String::new();
    BufReader::new((&caller).take(LIMIT)).read_line(&mut line)?;
    let (said, files): (String, Vec<String>) = {
        let mut value: serde_json::Value = serde_json::from_str(&line)?;
        (serde_json::from_value(value[0].take())?, serde_json::from_value(value[1].take())?)
    };
    if said != secret {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(Call { files, caller })
}

fn give(folder: &Path, files: &[String]) -> io::Result<()> {
    let (port, secret): (u16, String) = {
        let mut value: serde_json::Value = serde_json::from_slice(&fs::read(folder.join(PLACE))?)?;
        (serde_json::from_value(value[0].take())?, serde_json::from_value(value[1].take())?)
    };
    let mut first = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    first.set_read_timeout(Some(PATIENCE))?;
    first.write_all(format!("{}\n", serde_json::json!([secret, files])).as_bytes())?;
    let mut answer = [0; DONE.len()];
    first.read_exact(&mut answer)?;
    if answer == DONE { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use futures::StreamExt as _;
    use futures::channel::mpsc::unbounded;
    use futures::executor::block_on;

    use super::*;

    #[test]
    fn the_second_app_gives_its_files_to_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let (sender, mut calls) = unbounded();
        let first = take_turn(folder.path(), &[], sender).unwrap();
        assert!(matches!(first, Turn::First(_)));
        let answers = std::thread::spawn(move || {
            let call = block_on(calls.next()).unwrap();
            let files = call.files.clone();
            call.done();
            files
        });
        let files = ["/a/due è.md".to_owned(), "/a/tre\n.md".to_owned()];
        assert!(matches!(take_turn(folder.path(), &files, unbounded().0), Ok(Turn::Given)));
        assert_eq!(answers.join().unwrap(), files);

        // When the first ends, another takes its place, and what it wrote is not in the way.
        drop(first);
        assert!(matches!(take_turn(folder.path(), &files, unbounded().0), Ok(Turn::First(_))));
        // For other settings the app is another.
        let other = tempfile::tempdir().unwrap();
        assert!(matches!(take_turn(other.path(), &[], unbounded().0), Ok(Turn::First(_))));
    }

    #[test]
    fn who_does_not_know_the_secret_is_not_heard() {
        let folder = tempfile::tempdir().unwrap();
        let (sender, mut calls) = unbounded();
        let _first = take_turn(folder.path(), &[], sender).unwrap();
        let place = folder.path().join(PLACE);
        let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&place).unwrap()).unwrap();
        value[1] = "un altro".into();
        fs::write(&place, value.to_string()).unwrap();
        assert!(give(folder.path(), &["/a.md".into()]).is_err());
        assert!(calls.try_recv().is_err());
    }
}
