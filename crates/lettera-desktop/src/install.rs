//! Puts a new version of the app in the place of this one. It is made as the updater of Tauri makes it, which today's app uses, and from the same files.

use std::path::{Path, PathBuf};

/// The names of this system in the manifest of the updates, the best one first.
pub fn targets() -> Vec<String> {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "macos" => vec![format!("darwin-{arch}-app"), format!("darwin-{arch}")],
        "windows" => vec![format!("windows-{arch}-nsis"), format!("windows-{arch}")],
        // Each kind of package has its own file: with another one the system would have the app twice.
        _ => package().map(|kind| format!("linux-{arch}-{kind}")).into_iter().collect(),
    }
}

/// How the app was installed on Linux.
fn package() -> Option<&'static str> {
    if std::env::var_os("APPIMAGE").is_some() {
        return Some("appimage");
    }
    let app = std::env::current_exe().ok()?;
    let knows = |program: &str, option: &str| {
        let answer = std::process::Command::new(program).arg(option).arg(&app).output();
        answer.is_ok_and(|answer| answer.status.success())
    };
    if knows("dpkg", "-S") { Some("deb") } else { knows("rpm", "-qf").then_some("rpm") }
}

/// What has to be opened again: the folder of the app on macOS, the file on Linux.
pub fn app() -> Option<PathBuf> {
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Some(image.into());
    }
    let file = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        return file.ancestors().find(|folder| folder.extension().is_some_and(|end| end == "app")).map(Path::to_owned);
    }
    Some(file)
}

/// Installs these bytes, that were verified. On Windows it is the installer that waits for the end of the app: it gives back its file, to start then.
pub fn install(bytes: &[u8]) -> Result<Option<PathBuf>, String> {
    let app = app().ok_or("the app is not where it can be updated")?;
    if cfg!(target_os = "windows") {
        // In a folder of its own: nobody can have prepared something beside it.
        let folder = std::env::temp_dir().join(format!("lettera-update-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
        let file = folder.join("lettera-setup.exe");
        std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
        return Ok(Some(file));
    }
    let done = if cfg!(target_os = "macos") {
        replace_folder(bytes, &app)
    } else {
        match package() {
            Some("appimage") => replace_file(bytes, &app),
            Some(kind) => install_package(bytes, kind),
            None => Err("the app is not of a package".into()),
        }
    };
    done.map(|()| None)
}

/// Starts the installer of Windows, that shows how it goes and opens the app again.
pub fn start(installer: &Path) -> Result<(), String> {
    std::process::Command::new(installer).args(["/P", "/UPDATE", "/R"]).spawn().map(|_| ()).map_err(|error| error.to_string())
}

/// A folder beside something, so that to move from one to the other is only a new name. It goes away at the end.
struct Beside(PathBuf);

impl Beside {
    fn new(app: &Path) -> std::io::Result<Self> {
        let folder = app.parent().unwrap_or(Path::new("/")).join(format!(".lettera-update-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `new` takes the place of `app`, or everything stays as it was.
fn exchange(new: &Path, app: &Path, old: &Path) -> std::io::Result<()> {
    std::fs::rename(app, old)?;
    std::fs::rename(new, app).inspect_err(|_| {
        let _ = std::fs::rename(old, app);
    })
}

fn only_app(folder: &Path) -> Option<PathBuf> {
    let mut apps = std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path());
    apps.find(|path| path.extension().is_some_and(|end| end == "app") && path.join("Contents/MacOS").is_dir())
}

fn replace_folder(bytes: &[u8], app: &Path) -> Result<(), String> {
    let unpack = |folder: &Path| {
        // What is in an archive cannot go out of the folder.
        tar::Archive::new(flate2::read::GzDecoder::new(bytes)).unpack(folder).map_err(|error| error.to_string())?;
        only_app(folder).ok_or_else(|| "there is no app in the update".to_owned())
    };
    match Beside::new(app) {
        Ok(beside) => {
            let new = unpack(&beside.0)?;
            match exchange(&new, app, &beside.0.join("old")) {
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => as_administrator(&new, app),
                done => done.map_err(|error| error.to_string()),
            }
        }
        // The folder of the apps is of an administrator: the new one waits elsewhere.
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            let beside = Beside::new(&std::env::temp_dir().join("app")).map_err(|error| error.to_string())?;
            let new = unpack(&beside.0)?;
            as_administrator(&new, app)
        }
        Err(error) => Err(error.to_string()),
    }
}

/// The same, after macOS asked for the password. The names go as arguments: they are never a part of the command.
fn as_administrator(new: &Path, app: &Path) -> Result<(), String> {
    const SCRIPT: &str = r#"on run {new, app}
set old to app & ".old"
do shell script "/bin/rm -rf " & quoted form of old & " && /bin/mv " & quoted form of app & " " & quoted form of old & " && { /bin/mv " & quoted form of new & " " & quoted form of app & " || { /bin/mv " & quoted form of old & " " & quoted form of app & "; exit 1; }; } && /bin/rm -rf " & quoted form of old with administrator privileges
end run"#;
    let answer = std::process::Command::new("/usr/bin/osascript").args(["-e", SCRIPT]).arg(new).arg(app).output();
    match answer {
        Ok(answer) if answer.status.success() => Ok(()),
        Ok(answer) => Err(String::from_utf8_lossy(&answer.stderr).trim().to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// An app that is a file.
fn replace_file(bytes: &[u8], app: &Path) -> Result<(), String> {
    let replace = || {
        let beside = Beside::new(app)?;
        let new = beside.0.join("new");
        std::fs::write(&new, bytes)?;
        std::fs::set_permissions(&new, std::fs::metadata(app)?.permissions())?;
        exchange(&new, app, &beside.0.join("old"))
    };
    if !bytes.starts_with(b"\x7fELF") {
        return Err("the update is not an app".into());
    }
    replace().map_err(|error: std::io::Error| error.to_string())
}

/// A package of the system, that asks for the password by itself.
fn install_package(bytes: &[u8], kind: &str) -> Result<(), String> {
    let beside = Beside::new(&std::env::temp_dir().join("app")).map_err(|error| error.to_string())?;
    let file = beside.0.join(format!("lettera.{kind}"));
    std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
    // The rpm of the newest systems refuses what has not a signature of theirs. Ours was verified already.
    let command: &[&str] = if kind == "deb" { &["dpkg", "-i"] } else { &["rpm", "-U", "--nosignature"] };
    let answer = std::process::Command::new("pkexec").args(command).arg(&file).output().map_err(|error| error.to_string())?;
    if answer.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&answer.stderr).trim().to_owned()) }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const APP: &[u8] = include_bytes!("../../lettera-update/tests/data/app.tar.gz");

    #[test]
    fn a_new_app_takes_the_place_of_the_old_one() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("La mia Lettera.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/vecchio"), "").unwrap();
        replace_folder(APP, &app).unwrap();
        assert_eq!(std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap(), "nuova\n");
        assert_ne!(std::fs::metadata(app.join("Contents/MacOS/lettera")).unwrap().permissions().mode() & 0o111, 0);
        assert!(!app.join("Contents/vecchio").exists());
        // Nothing is left beside it.
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);

        // What is not an app leaves everything as it was.
        assert!(replace_folder(b"altro", &app).is_err());
        assert!(app.join("Contents/Info.plist").exists());
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_app_that_cannot_be_moved_stays() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("app");
        std::fs::write(&app, "vecchia").unwrap();
        assert!(exchange(&folder.path().join("non c'è"), &app, &folder.path().join("old")).is_err());
        assert_eq!(std::fs::read_to_string(&app).unwrap(), "vecchia");
        assert!(replace_file(b"<html>", &app).is_err());
        replace_file(b"\x7fELF nuova", &app).unwrap();
        assert_eq!(std::fs::read(&app).unwrap(), b"\x7fELF nuova");
    }
}
