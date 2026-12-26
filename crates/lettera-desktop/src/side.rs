//! The sidebar: the files, the headings of the document, the statistics of the writing.

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Role, SharedString, Stateful, Window, div,
    prelude::*, px, relative,
};
use lettera_doc::Node;
use lettera_lang::stats::{all_time_words, current_streak, format_duration, last_n_days, today_record};
use lettera_lang::{count, date::Day};
use lettera_model::{NodeType, Value};
use lettera_theme::Palette;
use lettera_workspace::paths::file_name;

use crate::ui::Spoken as _;
use crate::divider::Edge;
use crate::look::color;
use crate::ui::{button, plain};
use crate::window::LetteraWindow;
use crate::writing::Writing;
use crate::{Environment, settings_panel, tables, time};

/// How many of the words are shown.
const MOST_FREQUENT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Files,
    Search,
    Outline,
    Statistics,
    /// The look of a table: only for who is in one.
    Table,
    /// The texts and the width of a picture: only when it is selected.
    Picture,
}

/// What the panel of the statistics shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Today,
    Week,
    Month,
    Words,
}

const PANELS: [(Panel, &str); 4] = [
    (Panel::Files, "sidebar.files"),
    (Panel::Search, "sidebar.tab.search"),
    (Panel::Outline, "sidebar.outline"),
    (Panel::Statistics, "sidebar.stats"),
];
/// With the one for what the cursor is in.
const WITH_TABLE: [(Panel, &str); 5] = [PANELS[0], PANELS[1], PANELS[2], PANELS[3], (Panel::Table, "sidebar.tableSettings")];
const WITH_PICTURE: [(Panel, &str); 5] = [PANELS[0], PANELS[1], PANELS[2], PANELS[3], (Panel::Picture, "sidebar.pictureSettings")];
const VIEWS: [(View, &str); 4] = [
    (View::Today, "stats.today"),
    (View::Week, "stats.week"),
    (View::Month, "stats.month"),
    (View::Words, "stats.frequency"),
];

/// A heading of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub text: String,
    pub level: usize,
    pub pos: usize,
    /// The words up to the next heading, with its own.
    pub words: usize,
}

/// The headings of a document.
pub fn outline(doc: &Node) -> Vec<Heading> {
    let mut headings: Vec<Heading> = Vec::new();
    doc.descendants(|node, pos| {
        if *node.kind() == NodeType::Heading {
            let level = match node.attrs().get("level") {
                Some(Value::Number(level)) => *level as usize,
                _ => 1,
            };
            headings.push(Heading { text: node.text_content(), level, pos, words: 0 });
        }
        if !node.is_textblock() {
            return true;
        }
        if let Some(heading) = headings.last_mut() {
            heading.words += count::block(&node.to_model()).words;
        }
        false
    });
    headings
}

/// Those that are not in a part that the user closed, and whether each one has others inside.
fn visible(headings: &[Heading], collapsed: impl Fn(&Heading) -> bool) -> Vec<(&Heading, bool)> {
    let mut closed: Option<usize> = None;
    let mut out = Vec::new();
    for (ix, heading) in headings.iter().enumerate() {
        if closed.is_some_and(|level| heading.level > level) {
            continue;
        }
        let parent = headings.get(ix + 1).is_some_and(|next| next.level > heading.level);
        closed = (parent && collapsed(heading)).then_some(heading.level);
        out.push((heading, parent));
    }
    out
}

/// Where the arrows go from `at`, among `count`.
fn arrow(event: &KeyDownEvent, at: usize, count: usize) -> Option<usize> {
    Some(match event.keystroke.key.as_str() {
        "right" => (at + 1) % count,
        "left" => (at + count - 1) % count,
        "home" => 0,
        "end" => count - 1,
        _ => return None,
    })
}

/// A row with a name, and a value at the end.
fn row(name: impl Into<SharedString>, value: impl Into<SharedString>, colors: &Palette) -> Stateful<Div> {
    let (name, value) = (name.into(), value.into());
    div()
        .id(name.clone())
        .role(Role::Label)
        .aria_label(format!("{name}: {value}"))
        .flex()
        .justify_between()
        .gap_2()
        .child(div().text_color(color(colors.muted_foreground)).child(name))
        .child(value)
}

/// A bar that fills up with `share`.
fn bar(share: f32, fill: gpui::Hsla, colors: &Palette) -> Div {
    div()
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(color(colors.foreground.with_alpha(0.1)))
        .child(div().h_full().rounded_full().w(relative(share.clamp(0., 1.))).bg(fill))
}

/// A number with its name below.
fn figure(value: String, name: SharedString, colors: &Palette) -> Stateful<Div> {
    div()
        .id(name.clone())
        .role(Role::Label)
        .aria_label(format!("{name}: {value}"))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .p_2()
        .rounded_lg()
        .bg(color(colors.foreground.with_alpha(0.05)))
        .child(div().font_weight(FontWeight::MEDIUM).child(value))
        .child(div().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(name))
}

impl LetteraWindow {
    /// Opens the sidebar with a panel.
    pub(crate) fn open_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if !self.sidebar_open {
            self.toggle_sidebar(cx);
        }
        self.show_panel(panel, cx);
    }

    fn show_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = panel;
        self.show_view(self.view, cx);
    }

    fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        if self.panel == Panel::Statistics {
            // The days have what was written up to now.
            self.keep_statistics(cx);
        }
        self.count(cx);
        cx.notify();
    }

    /// Some names of which one is chosen.
    fn tabs<T: Copy + PartialEq + 'static>(
        &self,
        (label, all): (&str, &'static [(T, &'static str)]),
        now: T,
        focus: &[FocusHandle],
        show: fn(&mut Self, T, &mut Context<Self>),
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<T> {
        let texts = self.texts(cx);
        let label = texts.get(label);
        let names: Vec<_> = all.iter().map(|(_, key)| texts.get(key)).collect();
        let tabs = names.into_iter().enumerate().map(|(ix, name)| {
            let selected = all[ix].0 == now;
            let focus_ = focus.to_vec();
            button(all[ix].1, name.clone(), colors)
                .debug_selector(|| all[ix].1.to_owned())
                .role(Role::Tab)
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(all.len())
                .track_focus(&focus[ix])
                .tab_stop(selected)
                .text_size(px(12.))
                .px(px(5.))
                .when(selected, |tab| tab.bg(color(colors.sidebar_accent)).font_weight(FontWeight::MEDIUM))
                .when(!selected, |tab| tab.text_color(color(colors.muted_foreground)))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| show(this, all[ix].0, cx)))
                .on_key_down(cx.listener(move |this, event, window: &mut Window, cx| {
                    if let Some(to) = arrow(event, ix, all.len()) {
                        cx.stop_propagation();
                        window.focus(&focus_[to], cx);
                        show(this, all[to].0, cx);
                    }
                }))
        });
        div().id(label.clone()).role(Role::TabList).aria_label(label).flex().flex_none().flex_wrap().gap_1().children(tabs.collect::<Vec<_>>())
    }

    pub(crate) fn sidebar(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = self.texts(cx).get("sidebar.landmark");
        let width = self.sidebar_width(window, cx);
        let edge = self.edge(Edge::Sidebar, colors, window, cx);
        let view = self.active_view(window, cx);
        let view = view.as_ref().map(|view| view.read(cx));
        // One can be selected in a cell: it comes first.
        let all = match view {
            Some(view) if view.can_write() && view.selected_picture().is_some() => &WITH_PICTURE[..],
            Some(view) if tables::table_of(view).is_some() => &WITH_TABLE[..],
            _ => &PANELS[..],
        };
        // Out of the table there is no panel for it, but who goes back in finds it again.
        let now = if all.iter().any(|(panel, _)| *panel == self.panel) { self.panel } else { Panel::Files };
        let tabs = self.tabs(("sidebar.tabsLabel", all), now, &self.panel_focus, Self::show_panel, colors, cx);
        let panel = match now {
            Panel::Files => self.files_panel(colors, window, cx).into_any_element(),
            Panel::Search => div().flex_1().min_h_0().children(self.search_panel(window, cx)).into_any_element(),
            Panel::Outline => self.outline_panel(colors, cx),
            Panel::Statistics => self.statistics_panel(colors, cx),
            Panel::Table => self.table_panel(colors, window, cx),
            Panel::Picture => self.picture_panel(colors, window, cx),
        };
        div()
            .id("side")
            .role(Role::Complementary)
            .aria_label(label)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .p_2()
            .gap_2()
            .bg(color(colors.background))
            .text_color(color(colors.sidebar_foreground))
            .child(tabs)
            .child(panel)
            .child(edge)
    }

    /// Goes to a heading of the active document.
    fn go_to_heading(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.panes.active().map(|tab| tab.id()) else { return };
        self.select_in(id, pos + 1, pos + 1, window, cx);
        self.give_keys(window, cx);
    }

    fn outline_panel(&self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let quiet = color(colors.muted_foreground);
        if self.outline.is_empty() {
            let text = self.panes.active().filter(|tab| !tab.content.is_plain());
            let text = texts.get(if text.is_some() { "sidebar.outlineEmpty" } else { "sidebar.noOutline" });
            return div().id("no-outline").role(Role::Status).spoken().aria_label(text.clone()).p_2().text_color(quiet).child(text).into_any_element();
        }
        let now = self.outline.iter().rev().find(|heading| heading.pos <= self.status.cursor).map(|heading| heading.pos);
        let (label, untitled, words) = (texts.get("sidebar.outline"), texts.get("sidebar.untitledHeading"), texts.get("common.words"));
        let headings = visible(&self.outline, |heading| self.collapsed.contains(&heading.text));
        let rows: Vec<_> = headings.into_iter().enumerate().map(|(ix, (heading, parent))| {
            let name = if heading.text.trim().is_empty() { untitled.clone() } else { heading.text.clone().into() };
            let count = texts.number(heading.words);
            let (pos, text, selected) = (heading.pos, heading.text.clone(), now == Some(heading.pos));
            let closed = self.collapsed.contains(&text);
            let title = texts.with(if closed { "sidebar.outlineExpand" } else { "sidebar.outlineCollapse" }, "title", &name);
            let mark = if parent {
                button(("fold", ix), title, colors)
                    .debug_selector(|| format!("fold-{ix}"))
                    .aria_expanded(!closed)
                    .px_0()
                    .child(if closed { "▸" } else { "▾" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&text) {
                            this.collapsed.insert(text.clone());
                        }
                        cx.notify();
                    }))
                    .w(px(18.))
                    .into_any_element()
            } else {
                div().w(px(18.)).flex_none().into_any_element()
            };
            div()
                .flex()
                .items_center()
                .pl(px(10. * heading.level.saturating_sub(1) as f32))
                .child(mark)
                .child(
                    button(("heading", ix), format!("{name}, {count} {words}").into(), colors)
                        .debug_selector(|| format!("heading-{ix}"))
                        .aria_level(heading.level)
                        .aria_selected(selected)
                        .flex_1()
                        .min_w_0()
                        .justify_between()
                        .gap_2()
                        .when(selected, |row| row.bg(color(colors.primary.with_alpha(0.12))))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(div().flex_none().text_size(px(11.)).text_color(quiet).child(count))
                        .on_click(cx.listener(move |this, _, window, cx| this.go_to_heading(pos, window, cx))),
                )
        }).collect();
        div()
            .id("outline")
            .role(Role::Navigation)
            .aria_label(label)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }

    fn statistics_panel(&self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let tabs = self.tabs(("stats.viewsLabel", &VIEWS), self.view, &self.view_focus, Self::show_view, colors, cx);
        let texts = self.texts(cx);
        let writing = cx.global::<Writing>();
        let goal = cx.global::<Environment>().settings.daily_word_goal;
        let stats = &writing.stats;
        let number = |value: f64| texts.number(value as usize);
        let body = match self.view {
            View::Today => {
                let record = today_record(stats, time::today());
                let files = record.map(|record| record.files_worked_on.as_slice()).unwrap_or_default();
                let names = files.iter().enumerate().map(|(ix, file)| plain(file_name(file).to_owned()).id(ix).truncate());
                let words = writing.words_today();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(row(texts.get("stats.wordsToday"), texts.number(words), colors).debug_selector(|| "words-today".into()))
                    .when(goal > 0., |body| {
                        let label = texts.with("stats.goalLabel", "count", &number(goal));
                        let reached = (words as f64 >= goal).then(|| texts.get("stats.goalReached"));
                        body.child(self.progress(words, goal, colors, cx).w_full())
                            .child(div().flex().justify_end().gap_1().text_size(px(11.)).children(reached.map(plain)).child(plain(label)))
                    })
                    .child(row(texts.get("stats.activeTime"), format_duration(record.map_or(0., |record| record.active_seconds)), colors))
                    .when(!files.is_empty(), |body| {
                        body.child(plain(texts.get("stats.files")).text_color(color(colors.muted_foreground))).children(names)
                    })
            }
            View::Week | View::Month => {
                let week = self.view == View::Week;
                let days = last_n_days(&stats.daily, if week { 7 } else { 30 }, time::today());
                let total = days.iter().map(|(_, words)| words).sum();
                let most = days.iter().map(|(_, words)| *words).fold(1., f64::max);
                let name = texts.get(if week { "stats.thisWeek" } else { "stats.last30Days" });
                let days = days.into_iter().enumerate().filter_map(|(ix, (key, words))| {
                    let day = Day::parse(&key)?;
                    let (weekday, share) = (texts.weekday(day), (words / most) as f32);
                    let label = texts.with("stats.wordsOnDay", "day", &format!("{weekday} {}", texts.day(day)));
                    let label = label.replace("{{count}}", &number(words));
                    let day = div().id(("day", ix)).role(Role::ListItem).aria_label(label);
                    Some(if week {
                        let short: String = weekday.chars().take(2).collect();
                        let height = if words > 0. { share.max(0.04) } else { 0. };
                        day.flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .text_size(px(10.))
                            .child(div().h(px(14.)).children((words > 0.).then(|| number(words))))
                            .child(
                                div().flex().items_end().w_full().h(px(60.)).child(
                                    div().w_full().h(relative(height)).rounded_t_sm().bg(color(colors.primary.with_alpha(0.6))),
                                ),
                            )
                            .child(div().text_color(color(colors.muted_foreground)).child(short))
                    } else {
                        // Five shades, from none to the best day.
                        let shade = if words <= 0. { colors.foreground.with_alpha(0.05) } else {
                            colors.primary.with_alpha(0.2 * (share * 4.).floor().min(3.) + 0.2)
                        };
                        day.size(px(26.)).rounded_sm().bg(color(shade))
                    })
                });
                let days: Vec<_> = days.collect();
                let days = div().id("days").role(Role::List).aria_label(name.clone()).flex().gap_1().children(days);
                let total = format!("{} {}", number(total), texts.get("common.words"));
                div().flex().flex_col().gap_3().child(row(name, total, colors)).child(if week { days } else { days.flex_wrap() })
            }
            View::Words => match self.frequency.as_ref().filter(|frequency| !frequency.entries.is_empty()) {
                None => div().child(plain(texts.get("stats.freqEmpty")).text_color(color(colors.muted_foreground))),
                Some(frequency) => {
                    let figures = [
                        (frequency.total_words, "stats.freqTotal"),
                        (frequency.unique_words, "stats.freqUnique"),
                        (frequency.total_analyzed, "stats.freqAnalyzed"),
                    ];
                    let most = frequency.entries[0].count as f32;
                    let entries = frequency.entries.iter().take(MOST_FREQUENT).enumerate().map(|(ix, entry)| {
                        let percent = format!("{:.1}%", entry.percent);
                        let percent = if texts.is_italian() { percent.replace('.', ",") } else { percent };
                        div()
                            .id(("word", ix))
                            .role(Role::ListItem)
                            .aria_label(format!("{}: {}, {percent}", entry.word, entry.count))
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .child(div().w(px(84.)).flex_none().truncate().child(entry.word.clone()))
                            .child(bar(entry.count as f32 / most, color(colors.primary.with_alpha(0.5)), colors).flex_1())
                            .child(div().w(px(28.)).flex().justify_end().child(texts.number(entry.count)))
                            .child(div().w(px(40.)).flex().justify_end().text_color(color(colors.muted_foreground)).child(percent))
                    });
                    let name = texts.get("stats.freqTopWords");
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().flex().gap_1().children(figures.map(|(n, key)| figure(texts.number(n), texts.get(key), colors))))
                        .child(div().text_color(color(colors.muted_foreground)).child(name.clone()))
                        .child(div().id("words").role(Role::List).aria_label(name).flex().flex_col().gap_0p5().children(entries))
                }
            },
        };
        let streaks = (goal > 0.).then(|| {
            let now = current_streak(&stats.daily, goal, time::today());
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(color(colors.border))
                .child(plain(texts.get("stats.streaks")))
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(figure(texts.number(now), texts.get("stats.current"), colors))
                        .child(figure(number(stats.longest_streak), texts.get("stats.longest"), colors)),
                )
        });
        let summary = div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(color(colors.border))
            .child(row(texts.get("stats.daysTracked"), texts.number(stats.daily.len()), colors))
            .child(row(texts.get("stats.allTimeWords"), number(all_time_words(stats)), colors));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(tabs)
            .child(
                div()
                    .id("statistics")
                    .role(Role::TabPanel)
                    .aria_label(texts.get("sidebar.stats"))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .px_1()
                    .child(body)
                    .children(streaks)
                    .child(summary),
            )
            .into_any_element()
    }

    /// How far the words of today are from the goal.
    fn progress(&self, words: usize, goal: f64, colors: &Palette, cx: &App) -> Stateful<Div> {
        let done = words as f64 >= goal;
        div()
            .id("goal")
            .role(Role::ProgressIndicator)
            .aria_label(cx.global::<Environment>().texts.get("stats.goalProgress"))
            .aria_numeric_value((words as f64).min(goal))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(goal)
            .child(bar((words as f64 / goal) as f32, color(if done { colors.success } else { colors.primary }), colors))
    }

    /// The goal of the day, for the status bar.
    pub(crate) fn goal(&self, colors: &Palette, cx: &App) -> Option<impl IntoElement + use<>> {
        let environment = cx.global::<Environment>();
        let goal = environment.settings.daily_word_goal;
        if goal <= 0. {
            return None;
        }
        let texts = &environment.texts;
        let words = cx.global::<Writing>().words_today();
        let percent = (words as f64 / goal * 100.).round().min(100.);
        let clear = texts.get("status.clearGoal");
        let text = format!("{percent}% ({}/{})", texts.number(words), texts.number(goal as usize));
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(self.progress(words, goal, colors, cx).w(px(64.)))
                .child(text)
                .child(
                    button("clear-goal", clear, colors)
                        .debug_selector(|| "clear-goal".into())
                        .child("×")
                        .on_click(|_, _, cx| settings_panel::change(cx, |settings| settings.daily_word_goal = 0.)),
                ),
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::document::Document;

    #[test]
    fn a_heading_has_the_words_of_its_part() {
        let doc = Document::of("a.md", "prima\n\n# Uno\n\ndue **tre** quat**tro**\n\n## Due\n\n- a\n- b c\n\n# \n\n# Tre\n").unwrap().doc;
        let found = outline(&doc);
        let short: Vec<_> = found.iter().map(|h| (h.text.as_str(), h.level, h.words)).collect();
        assert_eq!(short, [("Uno", 1, 4), ("Due", 2, 4), ("", 1, 0), ("Tre", 1, 1)]);
        let names = |closed: &str| -> Vec<(String, bool)> {
            visible(&found, |h| h.text == closed).into_iter().map(|(h, parent)| (h.text.clone(), parent)).collect()
        };
        assert_eq!(names("nessuno").len(), 4);
        assert_eq!(names("Uno"), [("Uno".into(), true), (String::new(), false), ("Tre".into(), false)]);
    }
}
