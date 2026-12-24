//! The messages at the bottom of a window, which go away by themselves.

use std::time::Duration;

use gpui::{SharedString, Task};

/// What the button of a notice does to its document.
#[derive(Debug, Clone, PartialEq)]
pub enum Remedy {
    /// Takes the file as it is on the disk.
    Reload(String),
    /// Puts a file back where it was.
    Move { from: String, to: String },
    /// Makes a project of the open folder.
    CreateProject,
    /// Writes a copy of a file without its unwanted escapes.
    Repair(String),
}

pub struct Notice {
    /// A new notice with the same key takes the place of the old one.
    pub key: String,
    pub text: SharedString,
    pub detail: Option<SharedString>,
    pub button: Option<(SharedString, Remedy)>,
    /// What takes it away in time.
    pub _end: Task<()>,
}

/// How long a notice stays; more, if there is something to decide.
pub fn duration(has_button: bool) -> Duration {
    Duration::from_secs(if has_button { 20 } else { 6 })
}
