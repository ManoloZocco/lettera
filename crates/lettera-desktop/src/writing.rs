//! The statistics of the writing: the words of the session, and the file with those of every day. It
//! has the format of today's app, in the folder of this one.

use gpui::{App, Global};
use lettera_lang::session::{Session, apply_flush};
use lettera_lang::stats::{WritingStats, apply_retention};

use crate::{Environment, time};

const FILE: &str = "writing-stats.json";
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
}

pub fn start(cx: &mut App) {
    let folder = &cx.global::<Environment>().config_dir;
    let read = match std::fs::read_to_string(folder.join(FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(WritingStats::default()),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = &read {
        eprintln!("{FILE} was not read: {error}");
    }
    let device = std::fs::read_to_string(folder.join(DEVICE)).unwrap_or_default().trim().to_owned();
    let (unreadable, stats) = (read.is_err(), apply_retention(&read.unwrap_or_default(), time::today()));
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
    let environment = cx.global::<Environment>();
    let (folder, goal) = (environment.config_dir.clone(), environment.settings.daily_word_goal);
    let writing = cx.global_mut::<Writing>();
    let Some(flush) = writing.session.flush(time::now_ms()) else { return };
    if writing.device.is_empty() {
        writing.device = uuid::Uuid::new_v4().to_string();
        std::fs::create_dir_all(&folder).ok();
        std::fs::write(folder.join(DEVICE), &writing.device).ok();
    }
    writing.stats = apply_flush(&writing.stats, flush, time::today(), file, goal, &writing.device);
    if writing.unreadable {
        return;
    }
    let written = serde_json::to_vec_pretty(&writing.stats).map_err(|error| error.to_string());
    if let Err(error) = written.and_then(|text| lettera_disk::atomic_write(&folder.join(FILE), &text)) {
        eprintln!("{FILE} was not saved: {error}");
    }
}
