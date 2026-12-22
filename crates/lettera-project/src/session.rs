//! `session.json`: the open tabs, the split, the folder and the sidebar, to find them again at the
//! next start. The port of the pure part of `src/lib/session.ts`.

use crate::js::is_truthy;
use crate::json::{self, Json, Object};

/// Name of the file, in the configuration folder.
pub const FILE_NAME: &str = "session.json";

/// The path of a tab that was never saved.
pub const NEW_FILE: &str = "__new__";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitMode {
    None,
    Horizontal,
    Vertical,
    /// Missing or unknown in a file that was read: the app takes it as split.
    Other,
}

/// The files of one pane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pane {
    /// Absolute paths, in tab order.
    pub paths: Vec<String>,
    /// The path of the active tab.
    pub active_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub current_folder: Option<String>,
    pub sidebar_open: bool,
    pub split_mode: SplitMode,
    /// The share of the first pane, as written: the shell limits it to 0.2..0.8 and takes 0.5 if
    /// there is none.
    pub split_ratio: Option<f64>,
    /// 0 or 1.
    pub active_pane: usize,
    pub panes: [Pane; 2],
}

/// `isValidSession`: version 1 and two panes, each with a list of strings. The other fields may be
/// missing or of any type.
pub fn is_valid(value: &Json) -> bool {
    let strings = |pane: &Json| match pane.get("paths") {
        Some(Json::Array(paths)) => paths.iter().all(|p| matches!(p, Json::String(_))),
        _ => false,
    };
    value.get("version") == Some(&Json::Number(1.0))
        && matches!(value.get("panes"), Some(Json::Array(panes)) if panes.len() == 2 && panes.iter().all(strings))
}

fn string(value: Option<&Json>) -> Option<String> {
    value.and_then(Json::as_str).map(|s| s.into_owned())
}

/// Reads `session.json`; `None` if it is not JSON or not a session.
pub fn parse(source: &str) -> Option<Session> {
    let value = json::parse(source).ok()?;
    if !is_valid(&value) {
        return None;
    }
    let pane = |i: usize| {
        let pane = match value.get("panes") {
            Some(Json::Array(panes)) => panes.get(i),
            _ => None,
        };
        let paths = match pane.and_then(|p| p.get("paths")) {
            Some(Json::Array(paths)) => paths.iter().filter_map(|p| string(Some(p))).collect(),
            _ => Vec::new(),
        };
        Pane { paths, active_path: string(pane.and_then(|p| p.get("activePath"))) }
    };
    Some(Session {
        current_folder: string(value.get("currentFolder")),
        sidebar_open: is_truthy(value.get("sidebarOpen")),
        split_mode: match value.get("splitMode").and_then(Json::as_str).as_deref() {
            Some("none") => SplitMode::None,
            Some("horizontal") => SplitMode::Horizontal,
            Some("vertical") => SplitMode::Vertical,
            _ => SplitMode::Other,
        },
        split_ratio: match value.get("splitRatio") {
            Some(Json::Number(n)) => Some(*n),
            _ => None,
        },
        active_pane: usize::from(value.get("activePaneIndex") == Some(&Json::Number(1.0))),
        panes: [pane(0), pane(1)],
    })
}

/// A tab, as far as the session is concerned.
#[derive(Debug, Clone, Copy)]
pub struct TabRef<'a> {
    pub id: &'a str,
    pub path: &'a str,
    /// Previews are not saved: the code tab they render is, and reopens as its rich tab.
    pub preview: bool,
}

/// The tabs of a pane.
#[derive(Debug, Clone, Default)]
pub struct PaneTabs<'a> {
    pub tabs: Vec<TabRef<'a>>,
    pub active_tab_id: Option<&'a str>,
}

/// The rest of the window.
#[derive(Debug, Clone, Copy)]
pub struct Window<'a> {
    pub current_folder: Option<&'a str>,
    pub sidebar_open: bool,
    pub split_mode: SplitMode,
    pub split_ratio: f64,
    pub active_pane: usize,
}

/// `buildSessionSnapshot`: only tabs with a file are kept.
pub fn build(window: Window<'_>, panes: [PaneTabs<'_>; 2]) -> Session {
    let pane = |p: &PaneTabs<'_>| {
        let shown = |t: &&TabRef<'_>| !t.preview;
        let paths: Vec<String> =
            p.tabs.iter().filter(shown).filter(|t| t.path != NEW_FILE).map(|t| t.path.to_owned()).collect();
        let active = p.tabs.iter().filter(shown).find(|t| Some(t.id) == p.active_tab_id);
        let active_path = match active {
            Some(t) if t.path != NEW_FILE => Some(t.path.to_owned()),
            _ => paths.first().cloned(),
        };
        Pane { paths, active_path }
    };
    Session {
        current_folder: window.current_folder.map(str::to_owned),
        sidebar_open: window.sidebar_open,
        split_mode: window.split_mode,
        split_ratio: Some(window.split_ratio),
        active_pane: window.active_pane,
        panes: [pane(&panes[0]), pane(&panes[1])],
    }
}

impl Session {
    /// A session worth restoring has a file in some pane.
    pub fn has_content(&self) -> bool {
        self.panes.iter().any(|p| !p.paths.is_empty())
    }

    /// The text of `session.json`. [`SplitMode::Other`], which only a read file has, is `none`.
    pub fn to_json(&self) -> String {
        let optional = |s: &Option<String>| s.as_deref().map_or(Json::Null, Json::string);
        let pane = |p: &Pane| {
            let mut o = Object::new();
            o.push("paths", Json::Array(p.paths.iter().map(|p| Json::string(p)).collect()));
            o.push("activePath", optional(&p.active_path));
            Json::Object(o)
        };
        let mode = match self.split_mode {
            SplitMode::Horizontal => "horizontal",
            SplitMode::Vertical => "vertical",
            SplitMode::None | SplitMode::Other => "none",
        };
        let mut o = Object::new();
        o.push("version", Json::Number(1.0));
        o.push("currentFolder", optional(&self.current_folder));
        o.push("sidebarOpen", Json::Bool(self.sidebar_open));
        o.push("splitMode", Json::string(mode));
        o.push("splitRatio", self.split_ratio.map_or(Json::Null, Json::Number));
        o.push("activePaneIndex", Json::Number(if self.active_pane == 1 { 1.0 } else { 0.0 }));
        o.push("panes", Json::Array(self.panes.iter().map(pane).collect()));
        Json::Object(o).to_pretty()
    }
}
