//! The panel to find a text in all the documents of the folder.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Focusable, FontWeight, HighlightStyle, Role, SharedString, StyledText, Subscription,
    Task, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use lettera_disk::search::{Hit, Options, Totals, search};
use lettera_doc::find::Query;
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::files::is_searched;
use lettera_workspace::paths::{file_name, title_of};

use crate::scrollbar::Scrolled;
use crate::capitals::capitals;
use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus::OpenFolder;
use crate::palette::field_style;
use crate::ui::{check_mark, ghost_button, list_row, lit, nothing, quiet_button, ring, search_box, SCROLL_BAR, toggled};
use crate::Environment;

/// How long after a key the search starts.
const PAUSE: Duration = Duration::from_millis(250);
/// Nobody looks at more, and they have to be kept in order.
const MOST: usize = 5000;
/// How tall a row is.
const ROW: f32 = 26.5;

/// The user chose a hit.
#[derive(Debug, Clone)]
pub struct Chosen {
    pub hit: Hit,
    pub query: Query,
    /// How many hits before it have the same text around.
    pub skip: usize,
}

/// Tells a search that nobody waits for it any more.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

enum Row {
    File(SharedString),
    Hit(usize),
}

pub struct SearchPanel {
    field: Entity<EditorView>,
    query: Query,
    folder: Option<PathBuf>,
    /// By file, and in each one from the top.
    hits: Vec<Hit>,
    rows: Rc<Vec<Row>>,
    /// `None` until the search is over.
    totals: Option<Totals>,
    searching: Option<(Task<()>, Stop)>,
    scroll: UniformListScrollHandle,
    _events: Subscription,
}

impl EventEmitter<Chosen> for SearchPanel {}

impl SearchPanel {
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let texts = &cx.global::<Environment>().texts;
        let (label, placeholder) = (texts.get("workspaceSearch.label"), texts.get("workspaceSearch.placeholder"));
        let field = cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx));
        Some(cx.new(|cx| {
            let events = cx.subscribe(&field, |this: &mut Self, field, event, cx| match event {
                EditorEvent::Changed => {
                    this.query.text = field.read(cx).text().trim().to_owned();
                    this.search(PAUSE, cx);
                }
                EditorEvent::Submitted => this.choose(0, cx),
                _ => {}
            });
            Self {
                field,
                query: Query::default(),
                folder: None,
                hits: Vec::new(),
                rows: Rc::default(),
                totals: None,
                searching: None,
                scroll: UniformListScrollHandle::new(),
                _events: events,
            }
        }))
    }

    /// After a change of the theme.
    pub fn restyle(&mut self, window: &Window, cx: &mut Context<Self>) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        self.field.update(cx, |field, cx| field.set_style(style, cx));
        cx.notify();
    }

    pub fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.select_text(window, cx));
        window.focus(&self.field.focus_handle(cx), cx);
    }

    /// The folder to look in. With another one, everything is looked for again.
    pub fn look_in(&mut self, folder: Option<&str>, _: &mut Window, cx: &mut Context<Self>) {
        let folder = folder.map(PathBuf::from);
        if self.folder != folder {
            self.folder = folder;
            self.search(Duration::ZERO, cx);
        }
    }

    fn search(&mut self, pause: Duration, cx: &mut Context<Self>) {
        // The one before stops here.
        self.searching = None;
        cx.notify();
        let Some(folder) = self.folder.clone().filter(|_| !self.query.text.is_empty()) else {
            return self.show(Vec::new(), None);
        };
        let query = self.query.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Stop(stop.clone());
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            let searched = cx.background_spawn(async move {
                let options = Options { case_sensitive: query.case_sensitive, whole_word: query.whole_word, regex: query.regex };
                let wanted = |path: &Path| is_searched(&path.to_string_lossy());
                let hits = Mutex::new(Vec::new());
                let totals = search(&folder, &query.text, options, wanted, &stop, |more| {
                    let mut hits = hits.lock().unwrap_or_else(PoisonError::into_inner);
                    if hits.len() < MOST {
                        hits.extend(more);
                    }
                });
                let mut hits: Vec<Hit> = hits.into_inner().unwrap_or_else(PoisonError::into_inner);
                // Those of a file are already in order.
                hits.sort_by(|a, b| a.path.cmp(&b.path));
                // An expression that is not finished finds nothing.
                (hits, totals.unwrap_or_default())
            });
            let (hits, totals) = searched.await;
            this.update(cx, |this, cx| {
                this.show(hits, Some(totals));
                cx.notify();
            })
            .ok();
        });
        self.searching = Some((task, stopped));
    }

    fn show(&mut self, hits: Vec<Hit>, totals: Option<Totals>) {
        let mut rows = Vec::new();
        let mut file = None;
        for (ix, hit) in hits.iter().enumerate() {
            if file != Some(&hit.path) {
                rows.push(Row::File(title_of(file_name(&hit.path)).to_owned().into()));
                file = Some(&hit.path);
            }
            rows.push(Row::Hit(ix));
        }
        (self.rows, self.hits, self.totals) = (Rc::new(rows), hits, totals);
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.hits.get(ix).cloned() else { return };
        let same = |other: &&Hit| (&other.path, &other.before, &other.after) == (&hit.path, &hit.before, &hit.after);
        let skip = self.hits[..ix].iter().filter(same).count();
        cx.emit(Chosen { hit, query: self.query.clone(), skip });
    }

    /// A way to look, on or off. `sign` is short, `name` is what a screen reader says.
    fn option(
        &self,
        (sign, name): (&'static str, &'static str),
        field: fn(&mut Query) -> &mut bool,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let texts = &cx.global::<Environment>().texts;
        let on = *field(&mut self.query.clone());
        quiet_button(sign, texts.get(name), colors)
            .debug_selector(|| sign.to_owned())
            .role(Role::CheckBox)
            .aria_toggled(toggled(on))
            .gap_1p5()
            .text_size(px(11.))
            .child(check_mark(on, colors))
            .child(texts.get(sign))
            .on_click(cx.listener(move |this, _, _, cx| {
                let field = field(&mut this.query);
                *field = !*field;
                this.search(Duration::ZERO, cx);
            }))
    }

    fn row(&self, ix: usize, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        match &self.rows[ix] {
            Row::File(name) => div()
                .h(px(ROW))
                .flex()
                // Nearer to its own hits than to those above.
                .items_end()
                .pb(px(2.))
                .px_2()
                .text_color(color(colors.muted_foreground))
                .child(div().min_w_0().truncate().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).child(capitals(name).nearer()))
                .into_any_element(),
            Row::Hit(hit) => {
                let (ix, hit) = (*hit, &self.hits[*hit]);
                let text = format!("{}{}{}", hit.before, hit.found, hit.after);
                let found = hit.before.len()..hit.before.len() + hit.found.len();
                let marked = HighlightStyle {
                    background_color: Some(color(colors.primary.with_alpha(0.25))),
                    ..HighlightStyle::default()
                };
                let quiet = color(colors.muted_foreground);
                let ring = ring(colors);
                list_row(("hit", ix), false, colors)
                    .role(Role::Button)
                    .aria_label(format!("{}: {text}", hit.line))
                    .tab_index(0)
                    .focus_visible(move |s| s.shadow(ring))
                    .debug_selector(|| format!("hit-{ix}"))
                    .h(px(ROW))
                    .gap_2()
                    .px_2()
                    .text_size(px(11.))
                    .child(div().flex_none().w(px(32.)).flex().justify_end().text_color(quiet).child(hit.line.to_string()))
                    .child(div().flex_1().min_w_0().truncate().child(StyledText::new(text).with_highlights([(found, marked)])))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(ix, cx)))
                    .into_any_element()
            }
        }
    }
}

impl Render for SearchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let quiet = color(colors.muted_foreground);
        let texts = &cx.global::<Environment>().texts;
        let label = texts.get("workspaceSearch.label");
        let status = match self.totals {
            _ if self.folder.is_none() => texts.get("workspaceSearch.noFolder"),
            None => SharedString::default(),
            Some(Totals { hits: 0, .. }) => texts.get("workspaceSearch.noResults"),
            Some(totals) => {
                let text = texts.with("workspaceSearch.matches", "count", &texts.number(totals.hits as usize));
                text.replace("{{files}}", &texts.number(totals.files as usize)).into()
            }
        };
        let (results, open) = (texts.get("workspaceSearch.results"), texts.get("sidebar.openFolder"));
        let options = [
            self.option(("workspaceSearch.options.caseSensitive", "find.caseSensitive"), |q| &mut q.case_sensitive, &colors, cx),
            self.option(("workspaceSearch.options.wholeWord", "find.wholeWord"), |q| &mut q.whole_word, &colors, cx),
            self.option(("workspaceSearch.options.regex", "find.regex"), |q| &mut q.regex, &colors, cx),
        ];
        let list = uniform_list(
            "hits",
            self.rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.filter(|ix| *ix < this.rows.len()).map(|ix| this.row(ix, &colors, cx)).collect::<Vec<_>>()
            }),
        );
        let Some(_) = self.folder else {
            let button = ghost_button("search-open-folder", open.clone(), &colors)
                .gap_2()
                .h(px(28.))
                .px_3()
                .text_size(px(11.))
                .child(lit("folder-open", 13., &colors))
                .child(open)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenFolder), cx));
            let none = nothing("search-status", Some("search"), status, &colors);
            return div().size_full().flex().flex_col().items_center().justify_center().gap_3().child(none).child(button);
        };
        let field = div().id("search-field").role(Role::Search).aria_label(label).child(search_box(&self.field, &colors, window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_none().px_2().pt_2().pb_1().child(field))
            .child(div().flex().flex_none().flex_wrap().gap_x_3().px_3().pb_1().children(options))
            .child(
                div()
                    .id("search-status")
                    .role(Role::Status)
                    .spoken()
                    .aria_label(status.clone())
                    .flex_none()
                    .px_3()
                    .when(!status.is_empty(), |line| line.pb_1())
                    .text_size(px(11.))
                    .text_color(quiet)
                    .child(status),
            )
            .child(
                div()
                    .id("search-hits")
                    .role(Role::Group)
                    .aria_label(results)
                    .flex_1()
                    .min_h_0()
                    .pl_1()
                    .pr(px(SCROLL_BAR + 4.))
                    .pb_2()
                    .child(Scrolled::over("bar", list.track_scroll(&self.scroll).size_full(), self.scroll.0.borrow().base_handle.clone()).hides()),
            )
    }
}
