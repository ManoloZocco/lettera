//! The statistics of the writing: the words of the session, and the file with those of every day. It
//! has the format of today's app, in the folder of this one.

use std::path::Path;

use gpui::{App, Global};
use lettera_lang::session::{Session, SessionStats, apply_flush};
use lettera_lang::stats::{self, DeviceCount, WritingStats, apply_retention, upsert_daily_record};

use crate::{Environment, time};

pub const FILE: &str = "writing-stats.json";
/// Who counts, among the devices of the user. Not in the settings, which can travel.
const DEVICE: &str = "device-id";

pub struct Writing {
    pub stats: WritingStats,
    session: Session,
    device: String,
    /// There is a file that cannot be read: it is not written over.
    unreadable: bool,
}

impl Global for Writing {}

impl Writing {
    pub fn words_today(&self) -> usize {
        self.session.words_today(&self.stats, time::today()) as usize
    }

    /// What was written since the app opened.
    pub fn session(&self) -> SessionStats {
        self.session.stats(time::now_ms())
    }

    /// `folder` is the one of this computer, `home` the one of the settings.
    fn change(&mut self, folder: &Path, home: &Path, change: impl FnOnce(&WritingStats, &str) -> WritingStats) {
        if self.device.is_empty() {
            self.device = uuid::Uuid::new_v4().to_string();
            std::fs::create_dir_all(folder).ok();
            std::fs::write(folder.join(DEVICE), &self.device).ok();
        }
        self.stats = change(&self.stats, &self.device);
        if self.unreadable {
            return;
        }
        let written = serde_json::to_vec_pretty(&self.stats).map_err(|error| error.to_string());
        if let Err(error) = written.and_then(|text| lettera_disk::atomic_write(&home.join(FILE), &text)) {
            crate::report::complain!("{FILE} was not saved: {error}");
        }
    }
}

/// Changes the statistics, writes them and gives them to the other devices.
fn change(cx: &mut App, change: impl FnOnce(&WritingStats, &str) -> WritingStats) {
    let environment = cx.global::<Environment>();
    let (folder, home) = (environment.config_dir.clone(), environment.home());
    cx.global_mut::<Writing>().change(&folder, &home, change);
    if let Ok(text) = serde_json::to_string_pretty(&cx.global::<Writing>().stats) {
        cx.global::<Environment>().share(FILE, text);
    }
}

/// Adds what another device counted: each one has its own count of a day.
pub fn receive(text: &str, cx: &mut App) {
    let Ok(incoming) = serde_json::from_str(text) else { return };
    let merged = stats::receive(&cx.global::<Writing>().stats, &incoming, time::today());
    if let Some(merged) = merged {
        change(cx, |_, _| merged);
    }
}

/// The statistics of a folder, or nothing if they cannot be read.
fn read(home: &Path) -> Option<WritingStats> {
    let read = match std::fs::read_to_string(home.join(FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(WritingStats::default()),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = &read {
        crate::report::complain!("{FILE} was not read: {error}");
    }
    read.ok()
}

/// The settings are in another place. `takes` is if the statistics that are there take the place of those of now;
/// otherwise the two are put together.
pub fn follow(takes: bool, cx: &mut App) {
    let there = read(&cx.global::<Environment>().home());
    let writing = cx.global_mut::<Writing>();
    writing.unreadable = there.is_none();
    let there = there.unwrap_or_default();
    if takes {
        writing.stats = apply_retention(&there, time::today());
    } else {
        change(cx, |stats, _| stats::receive(stats, &there, time::today()).unwrap_or_else(|| stats.clone()));
    }
}

pub fn start(cx: &mut App) {
    let environment = cx.global::<Environment>();
    let (folder, read) = (&environment.config_dir, read(&environment.home()));
    let device = std::fs::read_to_string(folder.join(DEVICE)).unwrap_or_default().trim().to_owned();
    let (unreadable, stats) = (read.is_none(), apply_retention(&read.unwrap_or_default(), time::today()));
    cx.set_global(Writing { stats, session: Session::new(time::now_ms()), device, unreadable });
}

/// The user is writing now.
pub fn active(cx: &mut App) {
    cx.global_mut::<Writing>().session.record_activity(time::now_ms());
}

/// Some edits made a document of `before` words one of `after`.
pub fn written(before: usize, after: usize, cx: &mut App) {
    cx.global_mut::<Writing>().session.record_words(before, after);
}

/// Adds the session to the record of the day, and writes the file.
pub fn keep(file: Option<&str>, cx: &mut App) {
    let goal = cx.global::<Environment>().settings.daily_word_goal;
    let Some(flush) = cx.global_mut::<Writing>().session.flush(time::now_ms()) else { return };
    change(cx, |stats, device| apply_flush(stats, flush, time::today(), file, goal, device));
}

/// Adds a finished session of the Pomodoro to the record of the day.
pub fn pomodoro_done(file: Option<&str>, cx: &mut App) {
    let files: Vec<_> = file.map(str::to_owned).into_iter().collect();
    let count = DeviceCount { words: 0., seconds: 0., pomodoros: 1. };
    change(cx, |stats, device| {
        upsert_daily_record(stats, &time::today().key(), count, &files, Some(device))
    });
}
