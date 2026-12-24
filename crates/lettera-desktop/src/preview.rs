//! The preview of a Markdown source, in the other pane: it is only read, it follows what is written
//! in the source, and where the source is.

use std::ops::Range;
use std::time::Duration;

use gpui::{Context, Div, Subscription, Task, Toggled, Window, div, prelude::*, px};
use lettera_doc::Node;
use lettera_editor::EditorView;
use lettera_model::NodeType;
use lettera_theme::Palette;
use lettera_workspace::panes::{Content as _, Kind, PreviewStatus, TabId};
use lettera_workspace::scroll::{Anchor, heading_lines, preview_top};

use crate::document::Document;
use crate::environment::Environment;
use crate::look::color;
use crate::ui::button;
use crate::window::LetteraWindow;

/// The preview changes when the typing stops for this long.
const PAUSE: Duration = Duration::from_millis(150);

/// What a preview knows of its source.
pub(crate) struct Following {
    /// The text of the source that it shows, or that it is about to show.
    text: Node,
    /// The lines of the headings in the source, and their blocks in the preview.
    headings: Vec<(usize, usize)>,
    /// The first line that the source shows, once it moves.
    line: Option<f32>,
    render: Option<Task<()>>,
    _source: Option<Subscription>,
}

/// The headings of a source with their blocks. One in a list or in a quote is not in the first list,
/// and is not in the second either.
fn headings(source: &Document, preview: &Document) -> Vec<(usize, usize)> {
    let lines = heading_lines(&lettera_doc::plain::text(source.doc.content()));
    let blocks = preview.doc.content().iter().enumerate();
    let blocks = blocks.filter(|(_, block)| *block.kind() == NodeType::Heading).map(|(ix, _)| ix);
    lines.into_iter().zip(blocks).collect()
}

/// The heading before a line and the one after, with their blocks: `line` is somewhere between.
fn around(line: f64, headings: &[(usize, usize)]) -> (Vec<Anchor>, Range<usize>) {
    let next = headings.partition_point(|(at, _)| *at as f64 <= line);
    let (start, from) = next.checked_sub(1).map_or((1, 0), |ix| headings[ix]);
    let mut anchors = vec![Anchor { line: start as f64, top: 0. }];
    let to = headings.get(next).map(|(line, block)| {
        anchors.push(Anchor { line: *line as f64, top: 0. });
        *block
    });
    (anchors, from..to.unwrap_or(usize::MAX))
}

/// Shows in a preview what the source shows.
fn follow(view: &mut EditorView, following: &Following, lines: usize, window: &Window, cx: &mut Context<EditorView>) {
    let Some(line) = following.line else { return };
    // From 1, as the lines of the headings.
    let line = f64::from(line) + 1.;
    let (mut anchors, blocks) = around(line, &following.headings);
    let Some((visible, all)) = view.heights(blocks.clone(), window) else { return };
    let (visible, all) = (f64::from(visible), f64::from(all));
    // Up to the next heading, or to the end of the document when it is the last on the screen.
    let height = if let [_, next] = anchors.as_mut_slice() {
        next.top = all;
        all + visible
    } else {
        all
    };
    let top = preview_top(line, lines, &anchors, height, visible);
    view.scroll_to_block(blocks.start, px(top as f32), window, cx);
}

impl LetteraWindow {
    /// The tab where the text of this one is written: for a preview, its source.
    pub(crate) fn written_in(&self, id: TabId) -> TabId {
        match self.panes.tab(id).map(|tab| tab.kind) {
            Some(Kind::Preview(source)) => source,
            _ => id,
        }
    }

    /// Turns the active document into its source with the preview beside it, or back.
    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A second time while the file is read, or written, does nothing.
        if self.switching {
            return;
        }
        let status = self.panes.preview_status();
        if status == PreviewStatus::Unavailable {
            return;
        }
        self.switching = true;
        cx.spawn_in(window, async move |this, cx| {
            match status {
                PreviewStatus::Active { source, .. } => Self::leave_preview(&this, source, cx).await,
                _ => Self::enter_preview(&this, cx).await,
            }
            this.update(cx, |this, _| this.switching = false).ok();
        })
        .detach();
    }

    /// Writes a tab to its file, if it has one. False if it could not.
    async fn write_down(this: &gpui::WeakEntity<Self>, id: TabId, cx: &mut gpui::AsyncWindowContext) -> bool {
        let now = |this: &Self| this.panes.tab(id).map(|tab| (tab.content.modified, tab.content.doc.clone()));
        let save = this.update_in(cx, |this, window, cx| {
            let to_save = this.panes.tab(id).is_some_and(|tab| tab.unsaved && tab.path.is_some());
            to_save.then(|| (now(this), this.save(id, window, cx)))
        });
        match save {
            Ok(Some((before, save))) => save.await || {
                // If more was typed meanwhile the file has not all of it, but it was written.
                let after = this.read_with(cx, |this, _| now(this)).ok().flatten();
                before.zip(after).is_some_and(|(before, after)| before.0 != after.0 && !before.1.is_same(&after.1))
            },
            Ok(None) => true,
            Err(_) => false,
        }
    }

    async fn enter_preview(this: &gpui::WeakEntity<Self>, cx: &mut gpui::AsyncWindowContext) {
        loop {
            let Ok(Some(id)) = this.read_with(cx, |this, _| this.panes.active().map(|tab| tab.id())) else { return };
            // A source is not written now: what is on the disk does not matter for its preview.
            let is_source = this.read_with(cx, |this, _| this.panes.tab(id).is_some_and(|tab| tab.content.is_plain()));
            if !is_source.unwrap_or(true) && !Self::write_down(this, id, cx).await {
                return;
            }
            let tab = this.read_with(cx, |this, _| {
                this.panes.tab(id).map(|tab| (tab.path.clone(), tab.content.clone(), tab.unsaved))
            });
            let Ok(Some((path, document, unsaved))) = tab else { return };
            // Something was typed during the save, and the file has not it.
            if unsaved && path.is_some() && !document.is_plain() {
                continue;
            }
            let before = document.doc.clone();
            let read = cx.background_spawn({
                let path = path.clone();
                async move {
                    let source = document.to_source(path.as_deref())?;
                    let preview = source.to_rich(path.as_deref());
                    Ok::<_, String>((source, preview))
                }
            });
            let read = read.await;
            let done = this.update_in(cx, |this, window, cx| {
                let (source, preview) = match read {
                    Ok(read) => read,
                    Err(error) => {
                        this.cannot_open(path.as_deref().unwrap_or_default(), &error, cx);
                        return true;
                    }
                };
                // The user went on writing: that is not in the file, and it starts again.
                if this.panes.tab(id).is_some_and(|tab| !tab.content.doc.is_same(&before)) {
                    return false;
                }
                if this.panes.enter_preview(id, |_| source.clone())
                    && let PreviewStatus::Active { preview: shown, .. } = this.panes.preview_status()
                {
                    let following = Following {
                        text: source.doc.clone(),
                        headings: headings(&source, &preview),
                        line: None,
                        render: None,
                        _source: None,
                    };
                    this.panes.update(shown, false, |tab| tab.content = preview.clone());
                    this.previews.insert(shown, following);
                    this.tabs_changed(window, cx);
                }
                true
            });
            if done.unwrap_or(true) {
                return;
            }
        }
    }

    async fn leave_preview(this: &gpui::WeakEntity<Self>, source: TabId, cx: &mut gpui::AsyncWindowContext) {
        if !Self::write_down(this, source, cx).await {
            return;
        }
        this.update_in(cx, |this, window, cx| {
            // The user may be in another tab by now: nothing moves under their hands.
            if !matches!(this.panes.preview_status(), PreviewStatus::Active { source: now, .. } if now == source) {
                return;
            }
            let unsaved = this.panes.tab(source).is_some_and(|tab| tab.unsaved);
            this.panes.leave_preview(unsaved);
            this.tabs_changed(window, cx);
        })
        .ok();
    }

    /// Brings the previews up to date with their sources, after a pause in the typing.
    pub(crate) fn render_previews(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previews: Vec<(TabId, TabId)> = self.panes.tabs()
            .filter_map(|tab| if let Kind::Preview(source) = tab.kind { Some((tab.id(), source)) } else { None })
            .collect();
        self.previews.retain(|id, _| previews.iter().any(|(preview, _)| preview == id));
        for (id, source) in previews {
            let Some(text) = self.panes.tab(source).map(|tab| tab.content.doc.clone()) else { continue };
            if self.previews.get(&id).is_none_or(|following| following.text.is_same(&text)) {
                continue;
            }
            let render = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                let source = this.read_with(cx, |this, _| {
                    this.panes.tab(source).map(|tab| (tab.content.clone(), tab.path.clone()))
                });
                let Ok(Some((source, path))) = source else { return };
                let read = cx.background_spawn(async move {
                    let preview = source.to_rich(path.as_deref());
                    (headings(&source, &preview), preview)
                });
                let (headings, preview) = read.await;
                this.update_in(cx, |this, window, cx| {
                    // Not a document that can be shown: the last one stays.
                    if preview.is_plain() {
                        return;
                    }
                    if let Some(following) = this.previews.get_mut(&id) {
                        following.headings = headings;
                    }
                    this.panes.update(id, false, |tab| tab.content = preview.clone());
                    this.follow(None, window, cx);
                    this.follow_source(id, window, cx);
                })
                .ok();
            });
            if let Some(following) = self.previews.get_mut(&id) {
                following.text = text;
                following.render = Some(render);
            }
        }
        self.watch_sources(window, cx);
    }

    /// Listens to the sources that are shown, to scroll with them.
    fn watch_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.previews.iter().filter(|(_, f)| f._source.is_none()).map(|(id, _)| *id).collect();
        for id in ids {
            let source = self.written_in(id);
            let Some(view) = self.view(source, window, cx) else { continue };
            let events = cx.observe_in(&view, window, move |this, view, window, cx| {
                let line = view.read(cx).first_shown();
                let on = cx.global::<Environment>().settings.markdown_preview_scroll_sync;
                let Some(following) = this.previews.get_mut(&id) else { return };
                // Where it was while nobody followed it does not count.
                let before = following.line.replace(line).unwrap_or_default();
                if !on {
                    following.line = None;
                } else if before != line {
                    this.follow_source(id, window, cx);
                }
            });
            if let Some(following) = self.previews.get_mut(&id) {
                following._source = Some(events);
            }
        }
    }

    fn follow_source(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.global::<Environment>().settings.markdown_preview_scroll_sync {
            return;
        }
        let lines = self.panes.tab(self.written_in(id)).map_or(1, |tab| tab.content.doc.content().iter().count());
        let Some(view) = self.shown_view(id, cx) else { return };
        if let Some(following) = self.previews.get(&id) {
            view.update(cx, |view, cx| follow(view, following, lines, window, cx));
        }
    }

    /// Ties the previews to their sources, or lets them go on their own.
    pub fn toggle_following(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = !cx.global::<Environment>().settings.markdown_preview_scroll_sync;
        cx.global_mut::<Environment>().change(|settings| settings.markdown_preview_scroll_sync = on);
        for id in self.previews.keys().copied().collect::<Vec<_>>() {
            let source = self.shown_view(self.written_in(id), cx).map(|view| view.read(cx).first_shown());
            if let Some(following) = self.previews.get_mut(&id) {
                following.line = source.filter(|_| on);
            }
            self.follow_source(id, window, cx);
        }
        cx.notify();
    }

    /// The button over a preview, that ties it to its source.
    pub(crate) fn follow_button(&self, id: TabId, colors: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        if !matches!(self.panes.tab(id)?.kind, Kind::Preview(_)) {
            return None;
        }
        let on = cx.global::<Environment>().settings.markdown_preview_scroll_sync;
        let label = self.texts(cx).get("markdownPreview.scrollSync");
        let sign = color(if on { colors.primary } else { colors.muted_foreground });
        let toggle = button("follow-source", label, colors)
            .debug_selector(|| "follow-source".to_owned())
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .text_color(sign)
            .child("⇅")
            .on_click(cx.listener(|this, _, window, cx| this.toggle_following(window, cx)));
        Some(div().absolute().top_2().right_4().occlude().child(toggle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_between_the_headings_around_it() {
        let headings = [(3, 1), (10, 4)];
        let at = |line: f64| {
            let (anchors, blocks) = around(line, &headings);
            (anchors.iter().map(|anchor| anchor.line).collect::<Vec<_>>(), blocks)
        };
        assert_eq!(at(1.), (vec![1., 3.], 0..1));
        assert_eq!(at(3.), (vec![3., 10.], 1..4));
        assert_eq!(at(9.5), (vec![3., 10.], 1..4));
        assert_eq!(at(12.), (vec![10.], 4..usize::MAX));
        assert_eq!(around(5., &[]), (vec![Anchor { line: 1., top: 0. }], 0..usize::MAX));
    }
}
