//! What is new in this version, and in those before.

use std::cmp::Ordering;
use std::sync::LazyLock;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, ListAlignment, ListState, Pixels, Role, SharedString, Window,
    div, list, prelude::*, px,
};
use lettera_theme::Palette;

use crate::capitals::capitals;
use crate::Environment;
use crate::controls::{Size, Tone, action, action_icon, link};
use crate::icons::sized;
use crate::look::{self, color};
use crate::prose::prose;
use crate::settings_panel;
use crate::settings_rows::version;
use crate::ui::{Keys, LIT, PANEL_WIDTH, bare, lit, sheet, step_inside};

const RELEASES: &str = "https://github.com/ManoloZocco/Lettera/releases";

/// How high the panel is without its text.
const AROUND: Pixels = px(139.);

/// A thing that changed, with the key of what kind of change it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub kind: String,
    pub title: String,
    pub about: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// As `2026-12-24`.
    pub date: String,
    pub changes: Vec<Change>,
}

/// The notes of the app of today, from the newest: the file where they are written is one for the two apps.
static RELEASED: LazyLock<Vec<Release>> = LazyLock::new(|| read(include_str!("../../../src/content/release-notes.ts")));

/// The list in the source of the notes: names, each with a text in double quotes.
fn read(source: &str) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut rest = source.split_once("RELEASE_NOTES: ReleaseNote[] = [").map_or("", |(_, list)| list);
    while let Some(quote) = rest.find('"') {
        let (before, from) = rest.split_at(quote);
        let name = before.trim_end().strip_suffix(':').and_then(|name| name.rsplit(|c: char| !c.is_alphanumeric()).next()).unwrap_or_default();
        let mut escaped = false;
        let end = from.char_indices().skip(1).find(|(_, c)| {
            let ends = *c == '"' && !escaped;
            escaped = *c == '\\' && !escaped;
            ends
        });
        let Some((end, _)) = end else { break };
        let text: String = serde_json::from_str(&from[..=end]).unwrap_or_default();
        rest = &from[end + 1..];
        if name == "version" {
            releases.push(Release { version: text, ..Release::default() });
            continue;
        }
        let Some(release) = releases.last_mut() else { continue };
        // A change starts with a brace, whatever is first in it.
        if before.contains('{') {
            release.changes.push(Change::default());
        }
        match (name, release.changes.last_mut()) {
            ("date", _) => release.date = text,
            ("tag", Some(change)) => change.kind = text,
            ("title", Some(change)) => change.title = text,
            ("description", Some(change)) => change.about = text,
            _ => {}
        }
    }
    releases
}

/// Compares two versions; what is missing, or is not a number, is 0.
fn compare(a: &str, b: &str) -> Ordering {
    let parts = |version: &str| {
        let digits = |part: &str| part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0_u64);
        let mut parts: Vec<u64> = version.split('.').map(digits).collect();
        while parts.last() == Some(&0) {
            parts.pop();
        }
        parts
    };
    parts(a).cmp(&parts(b))
}

/// The releases until a version. The notes are written before the version is there: a build can have those of the next
/// one. All of them if the version is not known.
fn until<'a>(releases: &'a [Release], version: &str) -> &'a [Release] {
    match releases.iter().position(|release| compare(&release.version, version).is_le()) {
        Some(first) => &releases[first..],
        None => releases,
    }
}

/// If something was written about what changed after `seen`, until `current`.
fn has_news(releases: &[Release], seen: &str, current: &str) -> bool {
    releases.iter().any(|release| compare(&release.version, seen).is_gt() && compare(&release.version, current).is_le())
}

/// The app has started: true if there are news to show. Who opens it for the first time has none.
pub(crate) fn are_to_show(cx: &mut App) -> bool {
    let seen = cx.global::<Environment>().settings.last_seen_version.clone();
    let shows = seen.as_deref().is_some_and(|seen| has_news(&RELEASED, seen, version()));
    if !shows && seen.as_deref() != Some(version()) {
        are_seen(cx);
    }
    shows
}

/// They are not shown by themselves any more.
fn are_seen(cx: &mut App) {
    if cx.global::<Environment>().settings.last_seen_version.as_deref() != Some(version()) {
        settings_panel::change(cx, |settings| settings.last_seen_version = Some(version().to_owned()));
    }
}

pub struct Closed;

pub struct NewsPanel {
    releases: &'static [Release],
    list: ListState,
    focus: FocusHandle,
    text: FocusHandle,
}

impl EventEmitter<Closed> for NewsPanel {}

impl Focusable for NewsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.text.clone()
    }
}

impl NewsPanel {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let releases = until(&RELEASED, version());
        cx.new(|cx| Self {
            releases,
            list: ListState::new(releases.len(), ListAlignment::Top, px(400.)),
            focus: cx.focus_handle(),
            text: cx.focus_handle().tab_stop(true),
        })
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let page = self.list.viewport_bounds().size.height * 0.9;
        let by: Pixels = match event.keystroke.key.as_str() {
            "down" => px(40.),
            "up" => px(-40.),
            "pagedown" | "space" => page,
            "pageup" => -page,
            "home" => return self.go_to(0, cx),
            "end" => return self.go_to(self.releases.len(), cx),
            _ => return,
        };
        self.list.scroll_by(by);
        cx.stop_propagation();
        cx.notify();
    }

    fn go_to(&mut self, release: usize, cx: &mut Context<Self>) {
        self.list.scroll_to(gpui::ListOffset { item_ix: release, offset_in_item: px(0.) });
        cx.stop_propagation();
        cx.notify();
    }

    fn close(cx: &mut Context<Self>) {
        are_seen(cx);
        cx.emit(Closed);
    }

    fn release(release: &Release, is_first: bool, colors: &Palette, cx: &App) -> gpui::AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let (strong, quiet) = (color(colors.foreground), color(colors.muted_foreground));
        let changes = release.changes.iter().map(|change| {
            let kind = texts.get(&format!("whatsNew.tag.{}", change.kind));
            let (ink, back, edge) = match change.kind.as_str() {
                "new" => (color(colors.primary_foreground), color(colors.primary), color(colors.primary)),
                "improved" => (strong, strong.opacity(0.1), color(colors.border)),
                _ => (strong, gpui::transparent_black(), strong.opacity(0.4)),
            };
            let tag = div()
                .flex_none()
                .mt_0p5()
                .px_1p5()
                .py_0p5()
                .rounded_lg()
                .border_1()
                .border_color(edge)
                .bg(back)
                .text_color(ink)
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::MEDIUM)
                .child(capitals(&kind));
            let words = div()
                .flex_1()
                .min_w_0()
                .child(div().text_size(px(14.)).line_height(px(20.)).child(prose(change.title.clone())))
                .child(div().mt_0p5().text_size(px(12.)).line_height(px(19.5)).text_color(quiet).child(prose(change.about.clone())));
            div().w_full().flex().items_start().gap_3().child(tag).child(words)
        });
        // The width of the list, or the text is measured to go to a new line and then painted on one.
        div()
            .w_full()
            .px_6()
            .pt(px(if is_first { 20. } else { 4. }))
            .pb_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(format!("v{}", release.version)))
                    .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).child(texts.date_of(&release.date))),
            )
            .children(changes)
            .into_any_element()
    }

    /// What a screen reader says of all this.
    fn spoken(&self, cx: &App) -> SharedString {
        let texts = &cx.global::<Environment>().texts;
        // The older ones are on the page of the releases.
        let releases = self.releases.iter().take(3).map(|release| {
            let changes = release.changes.iter().map(|change| format!("{}: {}. {}", texts.get(&format!("whatsNew.tag.{}", change.kind)), change.title, change.about));
            format!("{}, {}.\n{}", release.version, texts.date_of(&release.date), changes.collect::<Vec<_>>().join("\n"))
        });
        releases.collect::<Vec<_>>().join("\n").into()
    }
}

impl Render for NewsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let spoken = self.spoken(cx);
        let texts = &cx.global::<Environment>().texts;
        // The newest with something to say: most of the versions have nothing that is seen.
        let latest = self.releases.first().map_or(version(), |release| &release.version);
        let title = texts.with("whatsNew.title", "version", latest);
        let (all, done) = (texts.get("whatsNew.seeAll"), texts.get("whatsNew.gotIt"));
        let keys: Keys<Self> = (Self::close, |this, forward, window, cx| {
            step_inside(&this.focus, forward, window, cx);
        });
        let (strong, primary, line) = (color(colors.foreground), color(colors.primary), color(colors.border));
        let date = self.releases.first().map(|release| texts.day_of(&release.date));
        let date = date.map(|date| div().mt_0p5().text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)).child(date));
        let close = texts.get("common.close");
        let head = div()
            .flex()
            .items_start()
            .gap_3()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(line)
            .child(div().flex_none().mt_0p5().rounded_xl().bg(primary.opacity(0.1)).p_2().child(sized("sparkles", 18., primary)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                    .children(date),
            )
            .child(
                bare("news-close", close, &colors)
                    .debug_selector(|| "news-close".into())
                    .tab_index(0)
                    .group(LIT)
                    .size(px(24.))
                    .hover(move |s| s.text_color(strong).bg(strong.opacity(0.05)))
                    .child(lit("x", 16., &colors))
                    .on_click(cx.listener(|_, _, _, cx| Self::close(cx))),
            )
            .into_any_element();
        let releases = self.releases;
        let rows = list(self.list.clone(), move |ix, _, cx| Self::release(&releases[ix], ix == 0, &colors, cx)).size_full();
        let body = div()
            .id("news")
            .role(Role::Document)
            .aria_label(spoken)
            .track_focus(&self.text)
            .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .relative()
            .h(window.viewport_size().height * 0.8 - AROUND)
            .child(rows)
            // Above the text, that would cover it.
            .when(self.text.is_focused(window) && window.last_input_was_keyboard(), |body| {
                body.child(div().absolute().inset_0().border_2().border_color(color(colors.ring)))
            })
            .into_any_element();
        let foot = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_6()
            .py_3()
            .border_t_1()
            .border_color(line)
            .bg(gpui::black().opacity(0.02))
            .child(
                link("news-all", all, 11., &colors)
                    .role(Role::Link)
                    .debug_selector(|| "news-all".into())
                    .child(action_icon("external-link", 11., Tone::Ghost, &colors))
                    .on_click(|_, _, cx| cx.open_url(RELEASES)),
            )
            .child(
                action("news-done", done.clone(), Tone::Primary, Size::Large, &colors)
                    .debug_selector(|| "news-done".into())
                    .px_4()
                    .font_weight(FontWeight::MEDIUM)
                    .child(done)
                    .on_click(cx.listener(|_, _, _, cx| Self::close(cx))),
            )
            .into_any_element();
        sheet(("whats-new", title, PANEL_WIDTH), Some(&self.focus), keys, &colors, vec![head, body, foot], cx)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn releases(versions: &[&str]) -> Vec<Release> {
        versions.iter().map(|version| Release { version: (*version).into(), ..Release::default() }).collect()
    }

    #[test]
    fn every_note_is_read() {
        let source = include_str!("../../../src/content/release-notes.ts");
        let list = source.split_once("= [").unwrap().1;
        assert_eq!(RELEASED.len(), list.matches("\n    version: \"").count());
        let changes: Vec<_> = RELEASED.iter().flat_map(|release| &release.changes).collect();
        assert_eq!(changes.len(), list.matches("\n        title:").count());
        for change in changes {
            assert!(!change.title.is_empty() && !change.about.is_empty(), "{change:?}");
            assert!(["new", "improved", "fixed"].contains(&change.kind.as_str()), "{change:?}");
        }
        assert!(RELEASED.iter().all(|release| release.date.len() == 10));
        assert!(RELEASED.windows(2).all(|pair| compare(&pair[0].version, &pair[1].version).is_gt()));
    }

    #[test]
    fn a_build_does_not_have_the_notes_of_the_next_one() {
        let all = releases(&["0.10.0", "0.9.0", "0.2.5"]);
        let first = |version: &str| until(&all, version).first().unwrap().version.clone();
        assert_eq!([first("0.10.0"), first("0.9.9"), first("0.9"), first("0.0.1")], ["0.10.0", "0.9.0", "0.9.0", "0.10.0"]);
        assert_eq!(until(&all, "0.9.3").len(), 2);
    }

    #[test]
    fn there_are_news_only_if_something_was_written_since_the_last_time() {
        let all = releases(&["0.2.80", "0.2.77"]);
        assert!(!has_news(&all, "0.2.80", "0.2.82"));
        assert!(has_news(&all, "0.2.78", "0.2.82"));
        assert!(!has_news(&all, "0.2.77", "0.2.79"));
    }
}
