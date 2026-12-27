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

use crate::scrollbar::Scrolls as _;
use crate::motion::Enters as _;
use crate::capitals::capitals;
use crate::divider::Edge;
use crate::look::color;
use crate::icons::sized;
use crate::ui::{SCROLL_BAR, Reads as _, caption, list_row, lit, nothing, plain, quiet_button, ring};
use crate::window::LetteraWindow;
use crate::writing::Writing;
use crate::{Environment, tables, time};

/// How many of the words are shown.
const MOST_FREQUENT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Files,
    Search,
    Outline,
    Statistics,
    /// The versions of the document: only for one that can have them.
    Versions,
    /// The look of a deck of cards: only for one.
    Cards,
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

/// One of a few names in a row: what it shows, the key of its name, its icon.
type Tab<T> = (T, &'static str, Option<&'static str>);

const PANELS: [Tab<Panel>; 4] = [
    (Panel::Files, "sidebar.files", Some("files")),
    (Panel::Search, "sidebar.tab.search", Some("search")),
    (Panel::Outline, "sidebar.outline", Some("list-tree")),
    (Panel::Statistics, "sidebar.stats", Some("chart-column")),
];
const VIEWS: [Tab<View>; 4] = [
    (View::Today, "stats.today", None),
    (View::Week, "stats.week", None),
    (View::Month, "stats.month", None),
    (View::Words, "stats.frequency", None),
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
fn row(name: SharedString, value: impl Into<SharedString>, size: f32, colors: &Palette) -> Stateful<Div> {
    let value = value.into();
    let is_big = size > 12.;
    div()
        .id(name.clone())
        .reads(format!("{name}: {value}"))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(div().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(capitals(&name)))
        .child(
            div()
                .flex_none()
                .text_size(px(size))
                .line_height(relative(1.45))
                .when(is_big, |value| value.font_weight(FontWeight::MEDIUM))
                .when(!is_big, |value| value.text_color(color(colors.muted_foreground)))
                .child(value),
        )
}

/// A row of the summary, with its icon.
fn total(picture: &'static str, name: SharedString, value: String, colors: &Palette) -> Stateful<Div> {
    let quiet = color(colors.muted_foreground);
    div()
        .id(name.clone())
        .reads(format!("{name}: {value}"))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.))
        .line_height(px(16.5))
        .text_color(quiet)
        .child(div().flex().items_center().gap_1().child(sized(picture, 10., quiet)).child(name))
        .child(value)
}

/// The title of a part, after an icon.
fn part(picture: &'static str, ink: gpui::Hsla, name: SharedString, colors: &Palette) -> Div {
    div().flex().items_center().gap_1p5().child(sized(picture, 12., ink)).child(caption(name, colors))
}

/// A bar that fills up with `share`.
fn bar(id: &'static str, share: f32, fill: gpui::Hsla, colors: &Palette) -> Div {
    div()
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(color(colors.foreground.with_alpha(0.1)))
        .child(div().h_full().rounded_full().bg(fill).widens(id, share.clamp(0., 1.)))
}

/// A number with its name below.
fn figure(value: String, name: SharedString, size: f32, colors: &Palette) -> Stateful<Div> {
    div()
        .id(name.clone())
        .reads(format!("{name}: {value}"))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .p_2()
        .rounded_xl()
        .bg(color(colors.foreground.with_alpha(0.05)))
        .child(div().text_size(px(size)).line_height(relative(1.45)).font_weight(FontWeight::MEDIUM).child(value))
        .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)).child(name))
}

impl LetteraWindow {
    /// If the active document is a deck of cards.
    fn is_deck(&self) -> bool {
        self.panes.active().is_some_and(|tab| tab.content.deck.is_some())
    }

    /// Who comes to a deck finds its settings, and who leaves it finds the files.
    pub(crate) fn follow_the_deck(&mut self) {
        let is_deck = self.is_deck();
        if is_deck != std::mem::replace(&mut self.was_deck, is_deck) {
            match self.panel {
                Panel::Cards if !is_deck => self.panel = Panel::Files,
                _ if is_deck => self.panel = Panel::Cards,
                _ => {}
            }
        }
    }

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
        (label, all): (&str, Vec<Tab<T>>),
        now: T,
        focus: &[FocusHandle],
        show: fn(&mut Self, T, &mut Context<Self>),
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let texts = self.texts(cx);
        let label = texts.get(label);
        let count = all.len();
        let ways: Vec<(T, FocusHandle)> = all.iter().zip(focus).map(|((shows, ..), focus)| (*shows, focus.clone())).collect();
        let tabs = all.into_iter().enumerate().map(|(ix, (shows, key, picture))| {
            let (name, selected, ways) = (texts.get(key), shows == now, ways.clone());
            let ink = color(colors.foreground);
            quiet_button(key, name.clone(), colors)
                .debug_selector(|| key.to_owned())
                .role(Role::Tab)
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .track_focus(&focus[ix])
                .tab_stop(selected)
                .flex_none()
                .gap_1()
                .h(px(24.5))
                .px_2()
                .text_size(px(11.))
                .when(selected, |tab| tab.bg(color(colors.foreground.with_alpha(0.05))).text_color(ink).font_weight(FontWeight::MEDIUM))
                .children(picture.map(|picture| if selected { sized(picture, 12., ink) } else { lit(picture, 12., colors) }))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| show(this, shows, cx)))
                .on_key_down(cx.listener(move |this, event, window: &mut Window, cx| {
                    if let Some((shows, focus)) = arrow(event, ix, count).and_then(|to| ways.get(to)) {
                        cx.stop_propagation();
                        window.focus(focus, cx);
                        show(this, *shows, cx);
                    }
                }))
        });
        div().id(label.clone()).role(Role::TabList).aria_label(label).flex().items_center().children(tabs.collect::<Vec<_>>())
    }

    /// The panels that there are now.
    fn panels(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Tab<Panel>> {
        let mut all = PANELS.to_vec();
        if self.is_deck() {
            all.insert(1, (Panel::Cards, "sidebar.cardSettings", Some("layout-template")));
        }
        let view = self.active_view(window, cx);
        // One can be selected in a cell: it comes first.
        match view.as_ref().map(|view| view.read(cx)) {
            Some(view) if view.can_write() && view.selected_picture().is_some() => {
                all.insert(1, (Panel::Picture, "sidebar.pictureSettings", Some("image")));
            }
            Some(view) if tables::table_of(view).is_some() => {
                all.insert(1, (Panel::Table, "sidebar.tableSettings", Some("table2")));
            }
            _ => {}
        }
        // Who asks for the versions where there are none is told why.
        if self.has_versions(cx) || self.panel == Panel::Versions {
            all.push((Panel::Versions, "sidebar.versions", Some("history")));
        }
        all
    }

    pub(crate) fn sidebar(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = self.texts(cx).get("sidebar.landmark");
        let width = self.sidebar_width(window, cx);
        let edge = self.edge(Edge::Sidebar, colors, window, cx);
        let has_tabs = self.folder.is_some() || self.panes.active().is_some() || self.panel != Panel::Files;
        let all = self.panels(window, cx);
        // Out of the table there is no panel for it, but who goes back in finds it again.
        let now = if has_tabs && all.iter().any(|(panel, ..)| *panel == self.panel) { self.panel } else { Panel::Files };
        let tabs = has_tabs.then(|| {
            let tabs = self.tabs(("sidebar.tabsLabel", all), now, &self.panel_focus, Self::show_panel, colors, cx);
            let view = (now == Panel::Files && self.folder.is_some()).then(|| self.view_button(colors, cx));
            div()
                .flex()
                .flex_none()
                .items_start()
                .gap_1()
                .px_2()
                .pt_2()
                .pb_1()
                .child(tabs.flex_1().min_w_0().flex_wrap().gap_1())
                .children(view)
        });
        let inset = |panel: AnyElement| div().flex_1().min_h_0().flex().flex_col().child(panel).into_any_element();
        let panel = match now {
            Panel::Files => self.files_panel(colors, window, cx).into_any_element(),
            Panel::Search => div().flex_1().min_h_0().children(self.search_panel(window, cx)).into_any_element(),
            Panel::Outline => self.outline_panel(colors, window, cx),
            Panel::Statistics => self.statistics_panel(colors, window, cx),
            Panel::Versions => self.versions_panel(colors, cx),
            Panel::Cards => {
                let deck = self.panes.active().map(lettera_workspace::panes::Tab::id).and_then(|id| self.cards(id, window, cx));
                deck.map(|deck| deck.update(cx, |deck, cx| deck.settings_panel(colors, window, cx))).unwrap_or_else(|| gpui::Empty.into_any_element())
            }
            Panel::Table => inset(self.table_panel(colors, window, cx)),
            Panel::Picture => inset(self.picture_panel(colors, window, cx)),
        };
        div()
            .id("side")
            .debug_selector(|| "side".into())
            .role(Role::Complementary)
            .aria_label(label)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(color(colors.background))
            .text_color(color(colors.sidebar_foreground))
            .children(tabs)
            .child(panel)
            .children(self.project_button(colors, cx))
            .child(edge)
    }

    /// Goes to a heading of the active document.
    fn go_to_heading(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.panes.active().map(|tab| tab.id()) else { return };
        self.select_in(id, pos + 1, pos + 1, window, cx);
        self.give_keys(window, cx);
    }

    fn outline_panel(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let quiet = color(colors.muted_foreground);
        if self.outline.is_empty() {
            let has_text = self.panes.active().is_some_and(|tab| !tab.content.is_plain());
            let none = nothing("no-outline", Some("list-tree"), texts.get(if has_text { "sidebar.outlineEmpty" } else { "sidebar.noOutline" }), colors);
            return none.when(!has_text, |none| none.flex_1()).when(has_text, |none| none.py_8()).into_any_element();
        }
        let now = self.outline.iter().rev().find(|heading| heading.pos <= self.status.cursor).map(|heading| heading.pos);
        let (label, untitled, words) = (texts.get("sidebar.outline"), texts.get("sidebar.untitledHeading"), texts.get("common.words"));
        let headings = visible(&self.outline, |heading| self.collapsed.contains(&heading.text));
        let rows = self.outline_seen.list(headings.len(), (24., 0.), window, cx, |ix| {
            let (heading, parent) = headings[ix];
            let name = if heading.text.trim().is_empty() { untitled.clone() } else { heading.text.clone().into() };
            let count = texts.number(heading.words);
            let (pos, text, selected) = (heading.pos, heading.text.clone(), now == Some(heading.pos));
            let closed = self.collapsed.contains(&text);
            let title = texts.with(if closed { "sidebar.outlineExpand" } else { "sidebar.outlineCollapse" }, "title", &name);
            let mark = if parent {
                quiet_button(("fold", ix), title, colors)
                    .debug_selector(|| format!("fold-{ix}"))
                    .aria_expanded(!closed)
                    .flex_none()
                    .size(px(24.))
                    .child(lit(if closed { "chevron-right" } else { "chevron-down" }, 10., colors))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&text) {
                            this.collapsed.insert(text.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                let mark = sized("chevron-right", 10., quiet.opacity(0.4));
                div().size(px(24.)).flex_none().flex().items_center().justify_center().child(mark).into_any_element()
            };
            let ring = ring(colors);
            div()
                .flex()
                .items_center()
                .pl(px(12. * heading.level.saturating_sub(1) as f32 + 4.))
                .child(mark)
                .child(
                    list_row(("heading", ix), false, colors)
                        .debug_selector(|| format!("heading-{ix}"))
                        .role(Role::Button)
                        .aria_label(format!("{name}, {count} {words}"))
                        .aria_level(heading.level)
                        .aria_selected(selected)
                        .tab_index(0)
                        .focus_visible(move |s| s.shadow(ring))
                        .flex_1()
                        .min_w_0()
                        .h(px(24.))
                        .gap_1p5()
                        .px_2()
                        .text_size(px(12.))
                        .when(selected, |row| row.bg(color(colors.primary.with_alpha(0.1))).text_color(color(colors.foreground)))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(div().flex_none().text_size(px(11.)).text_color(quiet).child(format!("{count}w")))
                        .on_click(cx.listener(move |this, _, window, cx| this.go_to_heading(pos, window, cx))),
                )
                .into_any_element()
        });
        div()
            .id("outline")
            .role(Role::Navigation)
            .aria_label(label)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pl_1()
            .pr(px(SCROLL_BAR + 4.))
            .pt_1()
            .pb_2()
            .child(rows)
            .scrolled_by("bar", self.outline_seen.scroll())
            .hides()
            .into_any_element()
    }

    fn statistics_panel(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tabs = self.tabs(("stats.viewsLabel", VIEWS.to_vec()), self.view, &self.view_focus, Self::show_view, colors, cx);
        let texts = self.texts(cx);
        let writing = cx.global::<Writing>();
        let goal = cx.global::<Environment>().settings.daily_word_goal;
        let stats = &writing.stats;
        let quiet = color(colors.muted_foreground);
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
                    .gap_4()
                    .child(row(texts.get("stats.wordsToday"), texts.number(words), 14., colors).debug_selector(|| "words-today".into()))
                    .when(goal > 0., |body| {
                        let label = texts.with("stats.goalLabel", "count", &number(goal));
                        let reached = (words as f64 >= goal).then(|| plain(texts.get("stats.goalReached")).text_color(color(colors.foreground)));
                        let ends = div()
                            .flex()
                            .justify_between()
                            .text_size(px(11.))
                            .text_color(quiet)
                            .child("0")
                            .child(div().flex().gap_1().children(reached).child(plain(label)));
                        // Nearer to its number than to what comes next.
                        body.child(div().flex().flex_col().gap_1().mt(px(-10.)).child(self.progress(words, goal, colors, cx).w_full()).child(ends))
                    })
                    .child(row(texts.get("stats.activeTime"), format_duration(record.map_or(0., |record| record.active_seconds)), 12., colors))
                    .when(!files.is_empty(), |body| {
                        let names = names.map(|name| name.text_size(px(11.)).text_color(quiet));
                        body.child(div().flex().flex_col().gap_0p5().child(caption(texts.get("stats.files"), colors).mb_0p5()).children(names))
                    })
            }
            View::Week | View::Month => {
                let week = self.view == View::Week;
                // Six in a row.
                let side = (self.sidebar_width(window, cx) - 2. * 12. - 5. * 4.) / 6.;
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
                            .gap_0p5()
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .text_color(quiet)
                            .child(div().h(px(16.5)).children((words > 0.).then(|| number(words))))
                            .child(
                                div().flex().items_end().w_full().h(px(60.)).child(
                                    div().w_full().rounded_t_sm().bg(color(colors.primary.with_alpha(0.6))).rises(("day-bar", ix), height),
                                ),
                            )
                            .child(short)
                    } else {
                        // Five shades, from none to the best day.
                        let shade = if words <= 0. { colors.foreground.with_alpha(0.05) } else {
                            colors.primary.with_alpha(0.2 * (share * 4.).floor().min(3.) + 0.2)
                        };
                        day.h(px(side)).w(px(side)).rounded_sm().bg(color(shade))
                    })
                });
                let days: Vec<_> = days.collect();
                let shades = [colors.foreground.with_alpha(0.05), colors.primary.with_alpha(0.2), colors.primary.with_alpha(0.4), colors.primary.with_alpha(0.6), colors.primary.with_alpha(0.8)];
                let legend = (!week).then(|| {
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_1()
                        .text_size(px(11.))
                        .text_color(quiet)
                        .child(texts.get("stats.less"))
                        .children(shades.map(|shade| div().size(px(10.)).rounded_sm().bg(color(shade))))
                        .child(texts.get("stats.more"))
                });
                let days = div().id("days").role(Role::List).aria_label(name.clone()).flex().gap_1().children(days);
                let total = format!("{} {}", number(total), texts.get("common.words"));
                div().flex().flex_col().gap_4().child(row(name, total, 14., colors)).child(if week { days } else { days.flex_wrap() }).children(legend)
            }
            View::Words => match self.frequency.as_ref().filter(|frequency| !frequency.entries.is_empty()) {
                None => div().py_4().text_size(px(11.)).text_color(quiet).text_center().child(plain(texts.get("stats.freqEmpty"))),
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
                            .py(px(2.))
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .text_color(quiet)
                            .child(div().w(px(16.)).flex_none().flex().justify_end().child(texts.number(ix + 1)))
                            .child(div().w(px(96.)).flex_none().truncate().text_color(color(colors.foreground)).font_weight(FontWeight::MEDIUM).child(entry.word.clone()))
                            .child(
                                div().flex_1().h(px(12.)).rounded_sm().overflow_hidden().bg(color(colors.foreground.with_alpha(0.05))).child(
                                    div().h_full().rounded_sm().bg(color(colors.primary.with_alpha(0.4))).widens(("word-bar", ix), entry.count as f32 / most),
                                ),
                            )
                            .child(div().w(px(32.)).flex_none().flex().justify_end().child(texts.number(entry.count)))
                            .child(div().w(px(40.)).flex_none().flex().justify_end().child(percent))
                    });
                    let name = texts.get("stats.freqTopWords");
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(div().flex().gap_2().children(figures.map(|(n, key)| figure(texts.number(n), texts.get(key), 14., colors))))
                        .child(part("chart-column", color(colors.primary), name.clone(), colors).mb(px(-6.)))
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
                .pt_3()
                .border_t_1()
                .border_color(color(colors.border))
                .child(part("flame", color(colors.warning), texts.get("stats.streaks"), colors))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(figure(texts.number(now), texts.get("stats.current"), 18., colors))
                        .child(figure(number(stats.longest_streak), texts.get("stats.longest"), 18., colors)),
                )
        });
        let summary = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .pt_3()
            .border_t_1()
            .border_color(color(colors.border))
            .child(total("calendar", texts.get("stats.daysTracked"), texts.number(stats.daily.len()), colors))
            .child(total("trending-up", texts.get("stats.allTimeWords"), number(all_time_words(stats)), colors));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tabs.flex_none().gap_0p5().px_3().py_2().border_b_1().border_color(color(colors.border)))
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
                    .p_3()
                    .child(body)
                    .children(streaks)
                    .child(summary)
                    .scrolled("bar")
                    .hides(),
            )
            .into_any_element()
    }

    /// How far the words of today are from the goal.
    pub(crate) fn progress(&self, words: usize, goal: f64, colors: &Palette, cx: &App) -> Stateful<Div> {
        let done = words as f64 >= goal;
        div()
            .id("goal")
            .role(Role::ProgressIndicator)
            .aria_label(cx.global::<Environment>().texts.get("stats.goalProgress"))
            .aria_numeric_value((words as f64).min(goal))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(goal)
            .child(bar("goal-bar", (words as f64 / goal) as f32, color(if done { colors.success } else { colors.primary }), colors))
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
