//! What went wrong: it is written in a file beside the settings, and "Copy error report" gives it to who can
//! make sense of it. Nothing goes anywhere by itself.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The file, when there is one. In the tests and before the start there is none.
static LOG: Mutex<Option<PathBuf>> = Mutex::new(None);
/// More than this and it starts again: the last ones are what counts.
const LARGEST: u64 = 512 * 1024;
/// How many lines of it are in the report.
const LINES: usize = 150;

/// Something went wrong, and who uses the app was not told or cannot do anything about it.
macro_rules! complain {
    ($($message:tt)*) => {
        $crate::report::write("ERROR", &format!($($message)*))
    };
}
pub(crate) use complain;

pub fn write(kind: &str, message: &str) {
    eprintln!("{message}");
    let Ok(log) = LOG.lock() else { return };
    if let Some(mut file) = log.as_ref().and_then(|path| OpenOptions::new().append(true).create(true).open(path).ok()) {
        // There is nobody to tell that this did not work.
        let _ = writeln!(file, "[{}] [{kind}] {message}", jiff::Timestamp::now());
    }
}

/// From now on what goes wrong is kept, also what ends the app.
pub fn start(folder: &Path) {
    let folder = folder.join("logs");
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let path = folder.join("lettera.log");
    if path.metadata().is_ok_and(|file| file.len() > LARGEST) {
        // The report reads also the one before.
        let _ = std::fs::rename(&path, folder.join("lettera.old.log"));
        let _ = File::create(&path);
    }
    if let Ok(mut log) = LOG.lock() {
        *log = Some(path);
    }
    write("INFO", concat!("Lettera ", env!("CARGO_PKG_VERSION"), " started"));
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        write("PANIC", &format!("{panic}\n{}", std::backtrace::Backtrace::force_capture()));
        before(panic);
    }));
}

/// The last lines of the log.
fn last_lines(log: &Path) -> String {
    let read = |path: &Path| std::fs::read(path).map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default();
    let all = read(&log.with_file_name("lettera.old.log")) + &read(log);
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

/// The report, as today's app writes it.
pub fn text() -> String {
    // A copy: who reads may be slow, and nobody must wait to write.
    let log = LOG.lock().ok().and_then(|log| log.clone());
    let lines = log.map(|log| last_lines(&log)).filter(|lines| !lines.is_empty());
    let (version, os, arch) = (env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    format!(
        "# Lettera Crash Report\n\n**Timestamp:** {}\n**App Version:** {version}\n\n## System Info\n```\napp_version: {version}\nos: {os}\narch: {arch}\ninterface: GPUI\n```\n\n## Logs (tail)\n```\n{}\n```",
        jiff::Timestamp::now(),
        lines.as_deref().unwrap_or("(empty)"),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_the_last_lines() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("lettera.log");
        assert_eq!(last_lines(&log), "");
        std::fs::write(folder.path().join("lettera.old.log"), "prima\n").unwrap();
        std::fs::write(&log, (0..LINES - 1).map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let lines = last_lines(&log);
        assert!(lines.starts_with("prima\n0\n") && lines.ends_with(&format!("\n{}", LINES - 2)), "{lines}");
        std::fs::write(&log, (0..LINES).map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        assert!(last_lines(&log).starts_with("0\n1\n"));
    }
}
