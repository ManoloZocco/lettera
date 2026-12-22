//! Words and writing statistics of Lettera, without I/O: no file, clock or time zone. The date of today and the
//! current instant are arguments.
//!
//! - [`count`]: words and characters of a document, reading time (`doc-stats.ts`, `StatusBarDocument.tsx`);
//! - [`frequency`]: the most used words (`word-frequency.ts`);
//! - [`stats`]: the daily records, streaks, retention and merge (`writing-stats.ts`);
//! - [`language`]: the language of a document, for the spell checker (`language-detect.ts`);
//! - [`session`]: the words and the active time of the current session (`useSessionStats.ts`);
//! - [`date`]: civil days.
//!
//! The results are those of the app, defects included, except where a module says otherwise.

pub mod count;
pub mod date;
pub mod frequency;
pub mod language;
pub mod session;
pub mod stats;
