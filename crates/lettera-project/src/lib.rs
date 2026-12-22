//! The logic of a Lettera project: backup snapshots, version history, the session, the binder and
//! the compilation of a manuscript. It is the port of `src/lib/{backup,history,session,binder,
//! compile}.ts`, with the same results, defects included.
//!
//! The crate is pure: it reads no files, opens no network, does not look at the clock or at the time
//! zone and draws no random numbers. Dates, instants and new identifiers come in as arguments.
//!
//! The files it reads (`lettera.json`, `session.json`, the manifest of a snapshot) can be written by
//! anybody: a field with an unexpected value is never a reason to panic.

pub mod backup;
pub mod binder;
pub mod compile;
pub mod date;
pub mod history;
mod js;
pub mod json;
pub mod session;

use std::fmt;

/// Why something cannot be read or done. In each case the TypeScript app throws too, except where
/// the function says otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The text is not JSON; the byte where it stops being it.
    Syntax(usize),
    /// Arrays and objects nested beyond [`json::MAX_DEPTH`].
    TooDeep,
    /// A value that must be a list, or an entry of one, is something else; its name.
    NotAList(&'static str),
    /// `headingLevel` asks for an impossible number of `#`.
    HeadingLevel,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Syntax(at) => write!(f, "not JSON, from byte {at}"),
            Error::TooDeep => write!(f, "nested more than {} levels", json::MAX_DEPTH),
            Error::NotAList(name) => write!(f, "\"{name}\" is not the list it should be"),
            Error::HeadingLevel => f.write_str("impossible heading level"),
        }
    }
}

impl std::error::Error for Error {}
