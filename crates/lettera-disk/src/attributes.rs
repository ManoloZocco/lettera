//! What a system knows of a file besides its content and its permissions, for a write that puts a new
//! file in the place of the old one.

use std::fs::{File, Metadata};
use std::path::Path;

/// Gives to `new` the date of creation of the file that it replaces and, on macOS, its tags, its access
/// control list and the other extended attributes.
///
/// Not every disk has them, the network ones above all: what cannot be carried over is left, since a
/// document has to be saved all the same.
pub(crate) fn carry_over(old: &Path, found: &Metadata, new: &File) {
    #[cfg(target_os = "macos")]
    if let Ok(old) = File::open(old) {
        macos::copy_attributes(&old, new);
    }
    #[cfg(any(target_os = "macos", windows))]
    if let Ok(created) = found.created() {
        #[cfg(target_os = "macos")]
        use std::os::macos::fs::FileTimesExt;
        #[cfg(windows)]
        use std::os::windows::fs::FileTimesExt;
        let _ = new.set_times(std::fs::FileTimes::new().set_created(created));
    }
    let _ = (old, found, new);
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_int, c_void};
    use std::fs::File;
    use std::os::fd::AsRawFd;

    // <copyfile.h> and <sys/xattr.h>, in the library that every program has.
    const COPYFILE_ACL: u32 = 1 << 0;
    const COPYFILE_XATTR: u32 = 1 << 2;

    extern "C" {
        fn fcopyfile(from: c_int, to: c_int, state: *mut c_void, flags: u32) -> c_int;
        fn fremovexattr(file: c_int, name: *const c_char, options: c_int) -> c_int;
    }

    pub(super) fn copy_attributes(old: &File, new: &File) {
        // Not COPYFILE_STAT: with it the file would keep the date of the last change too.
        // SAFETY: both files are open for the whole call, and a null state asks for the usual behavior.
        unsafe { fcopyfile(old.as_raw_fd(), new.as_raw_fd(), std::ptr::null_mut(), COPYFILE_ACL | COPYFILE_XATTR) };
        // It says how the old content was encoded, and the new one may be in UTF-8.
        // SAFETY: the file is open, and the name ends with a zero.
        unsafe { fremovexattr(new.as_raw_fd(), c"com.apple.TextEncoding".as_ptr(), 0) };
    }
}

#[cfg(all(test, any(target_os = "macos", windows)))]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::atomic_write;
    use std::fs;
    use std::time::{Duration, SystemTime};
    use tempfile::tempdir;

    #[cfg(target_os = "macos")]
    use std::os::macos::fs::FileTimesExt;
    #[cfg(windows)]
    use std::os::windows::fs::FileTimesExt;

    #[test]
    fn atomic_write_keeps_the_date_of_creation_and_not_that_of_the_last_change() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("tesi.md");
        fs::write(&target, "prima").unwrap();
        let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let file = fs::OpenOptions::new().write(true).open(&target).unwrap();
        file.set_times(fs::FileTimes::new().set_created(past).set_modified(past)).unwrap();
        drop(file);

        atomic_write(&target, b"dopo").unwrap();

        let found = fs::metadata(&target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"dopo");
        assert_eq!(found.created().unwrap(), past);
        assert!(found.modified().unwrap() > past + Duration::from_secs(1));
    }

    #[cfg(target_os = "macos")]
    fn run(program: &str, arguments: &[&str], file: &std::path::Path) -> String {
        let done = std::process::Command::new(program).args(arguments).arg(file).output().unwrap();
        assert!(done.status.success(), "{program} {arguments:?}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8_lossy(&done.stdout).into_owned()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn atomic_write_keeps_the_tags_of_the_finder_and_the_access_control_list() {
        const TAGS: &str = "com.apple.metadata:_kMDItemUserTags";
        let dir = tempdir().unwrap();
        let target = dir.path().join("tesi.md");
        fs::write(&target, "prima").unwrap();
        run("/usr/bin/xattr", &["-w", TAGS, "(\"Rosso\\n6\")"], &target);
        run("/usr/bin/xattr", &["-w", "com.apple.TextEncoding", "macintosh;0"], &target);
        run("/bin/chmod", &["+a", "everyone allow read"], &target);
        let tags = run("/usr/bin/xattr", &["-p", TAGS], &target);

        // The second time too: the first copy has to be as good as the file.
        for text in ["dopo", "ancora"] {
            atomic_write(&target, text.as_bytes()).unwrap();

            assert_eq!(fs::read_to_string(&target).unwrap(), text);
            assert_eq!(run("/usr/bin/xattr", &["-p", TAGS], &target), tags);
            assert!(run("/bin/ls", &["-le"], &target).contains("everyone allow read"));
            assert!(!run("/usr/bin/xattr", &[], &target).contains("TextEncoding"));
        }
    }
}
