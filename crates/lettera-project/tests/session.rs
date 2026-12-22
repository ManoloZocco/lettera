//! The pure cases of `tests/session.test.ts` and of the session snapshot in
//! `src/lib/markdown-preview.test.ts`.

#![allow(clippy::unwrap_used)]

use lettera_project::session::{build, parse, PaneTabs, Session, SplitMode, TabRef, Window, NEW_FILE};

fn tab<'a>(id: &'a str, path: &'a str) -> TabRef<'a> {
    TabRef { id, path, preview: false }
}

fn pane<'a>(tabs: Vec<TabRef<'a>>, active: &'a str) -> PaneTabs<'a> {
    PaneTabs { tabs, active_tab_id: Some(active) }
}

fn window() -> Window<'static> {
    Window {
        current_folder: Some("/work/novel"),
        sidebar_open: true,
        split_mode: SplitMode::None,
        split_ratio: 0.5,
        active_pane: 0,
    }
}

fn well_formed() -> String {
    build(window(), [pane(vec![tab("t1", "/work/novel/ch1.md")], "t1"), PaneTabs::default()]).to_json()
}

fn paths(session: &Session, i: usize) -> Vec<&str> {
    session.panes[i].paths.iter().map(String::as_str).collect()
}

#[test]
fn captures_open_file_paths_active_tab_and_layout() {
    let window = Window { split_mode: SplitMode::Horizontal, split_ratio: 0.6, active_pane: 1, ..window() };
    let first = pane(vec![tab("t1", "/work/novel/ch1.md"), tab("t2", "/work/novel/ch2.md")], "t2");
    let second = pane(vec![tab("t3", "/work/novel/notes.md")], "t3");
    let got = build(window, [first, second]);
    assert_eq!(got.current_folder.as_deref(), Some("/work/novel"));
    assert_eq!((got.split_mode, got.split_ratio, got.active_pane), (SplitMode::Horizontal, Some(0.6), 1));
    assert_eq!(paths(&got, 0), ["/work/novel/ch1.md", "/work/novel/ch2.md"]);
    assert_eq!(got.panes[0].active_path.as_deref(), Some("/work/novel/ch2.md"));
    assert_eq!(paths(&got, 1), ["/work/novel/notes.md"]);
    assert_eq!(parse(&got.to_json()), Some(got));
}

#[test]
fn excludes_unsaved_scratch_documents() {
    let got = build(window(), [pane(vec![tab("t1", NEW_FILE), tab("t2", "/work/a.md")], "t1"), PaneTabs::default()]);
    assert_eq!(paths(&got, 0), ["/work/a.md"]);
    assert_eq!(got.panes[0].active_path.as_deref(), Some("/work/a.md"));
}

fn preview(id: &str) -> TabRef<'_> {
    TabRef { id, path: "/work/code.md", preview: true }
}

#[test]
fn does_not_contain_preview_tabs() {
    let first = pane(vec![tab("alt", "/work/altro.md"), tab("code-1", "/work/code.md"), preview("preview-1")], "code-1");
    let second = pane(vec![preview("preview-2")], "preview-2");
    let got = build(window(), [first, second]);
    assert_eq!(paths(&got, 0), ["/work/altro.md", "/work/code.md"]);
    assert!(paths(&got, 1).is_empty());
    assert_eq!(got.panes[1].active_path, None);
}

#[test]
fn picks_the_first_remaining_path_as_active_when_the_active_tab_is_a_preview() {
    let first = pane(vec![tab("alt", "/work/altro.md"), tab("code-1", "/work/code.md"), preview("preview-1")], "preview-1");
    let got = build(window(), [first, PaneTabs::default()]);
    assert_eq!(got.panes[0].active_path.as_deref(), Some("/work/altro.md"));
}

#[test]
fn accepts_a_well_formed_session() {
    assert!(parse(&well_formed()).is_some());
    // Fields outside `panes` may be missing or of any type.
    let bare = parse(r#"{"version":1,"panes":[{"paths":[]},{"paths":[],"activePath":7}],"splitRatio":"x"}"#).unwrap();
    assert_eq!((bare.split_mode, bare.split_ratio, bare.sidebar_open), (SplitMode::Other, None, false));
}

#[test]
fn rejects_malformed_payloads() {
    for text in [
        "null",
        "{}",
        "[]",
        "",
        r#"{"version":2,"panes":[{"paths":[]},{"paths":[]}]}"#,
        r#"{"version":"1","panes":[{"paths":[]},{"paths":[]}]}"#,
        r#"{"version":1,"panes":[{"paths":[123]},{"paths":[]}]}"#,
        r#"{"version":1,"panes":[{"paths":[]}]}"#,
        r#"{"version":1,"panes":[null,{"paths":[]}]}"#,
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
}

#[test]
fn is_true_only_when_at_least_one_pane_has_files() {
    assert!(parse(&well_formed()).unwrap().has_content());
    assert!(!build(window(), [PaneTabs::default(), PaneTabs::default()]).has_content());
}

#[test]
fn writes_what_stringify_writes() {
    let expected = "{\n  \"version\": 1,\n  \"currentFolder\": null,\n  \"sidebarOpen\": false,\n  \
                    \"splitMode\": \"none\",\n  \"splitRatio\": 0.5,\n  \"activePaneIndex\": 0,\n  \"panes\": [\n    \
                    {\n      \"paths\": [],\n      \"activePath\": null\n    },\n    {\n      \"paths\": [],\n      \
                    \"activePath\": null\n    }\n  ]\n}";
    let window = Window { current_folder: None, sidebar_open: false, ..window() };
    assert_eq!(build(window, [PaneTabs::default(), PaneTabs::default()]).to_json(), expected);
}
