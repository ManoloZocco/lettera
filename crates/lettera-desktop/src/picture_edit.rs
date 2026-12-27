//! What can be done to a picture that is in a document: the commands of its menu, and the panel with its texts and its width.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{Action, AnyElement, Context, Entity, Focusable, PathPromptOptions, Subscription, Window, div, prelude::*, px};
use lettera_doc::{Node, commands};
use lettera_editor::{EditorEvent, EditorView, NewPicture, PICTURE_SHARES, Place, is_picture};
use lettera_model::{Attrs, Value};
use lettera_theme::Palette;
use lettera_workspace::panes::{Tab, TabId};

use crate::scrollbar::Scrolls as _;
use crate::compile::{area, field};
use crate::look::{self, color};
use crate::notices::Mood;
use crate::palette::field_style;
use crate::picture_dialog::{Answer, Cut, For, PictureDialog};
use crate::popup::Item;
use crate::side::Panel;
use crate::controls::chip;
use crate::ui::{Step, under_caption, outlined, steps};
use crate::window::home;
use crate::{Environment, LetteraWindow, Texts, pictures, recent, web};

/// A command of the menu of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    FromFile,
    FromWeb,
    Cut,
    Caption,
    Alt,
    Wide,
    Full,
    Delete,
}

/// Changes the picture that is selected.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = lettera, no_json)]
pub struct EditPicture(pub Edit);

/// Asks for the address of a picture to put in the document.
#[derive(Debug, Clone, Default, PartialEq, Action)]
#[action(namespace = lettera, no_json)]
pub struct InsertFromWeb;

/// Asks for the size of a picture that will come.
#[derive(Debug, Clone, Default, PartialEq, Action)]
#[action(namespace = lettera, no_json)]
pub struct InsertPlaceholder;

/// Those of the menu, with their names, and if there is a line above.
const EDITS: [(Edit, &str, bool); 8] = [
    (Edit::FromFile, "image.replaceFromFile", false),
    (Edit::FromWeb, "image.replaceFromUrl", false),
    (Edit::Cut, "image.editImage", false),
    (Edit::Caption, "image.editCaption", true),
    (Edit::Alt, "image.editAlt", false),
    (Edit::Wide, "image.wideWidth", true),
    (Edit::Full, "image.fullWidth", false),
    (Edit::Delete, "image.delete", true),
];

fn text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attrs().get(name) {
        Some(Value::String(text)) => Some(text).filter(|text| !text.is_empty()).map(String::as_str),
        _ => None,
    }
}

/// If there is a picture to cut: a drawing has no points, and one that will come is not there.
fn can_cut(node: &Node) -> bool {
    text(node, "src").is_some_and(|src| !src.split(['?', '#']).next().unwrap_or(src).to_ascii_lowercase().ends_with(".svg") && !src.starts_with("data:image/svg"))
}

/// The rows of the menu for a picture.
pub fn items<T>(node: &Node, texts: &Texts, does: impl Fn(Edit) -> T) -> Vec<Item<T>> {
    items_of(EDITS.into_iter().filter(|(edit, ..)| *edit != Edit::Cut || can_cut(node)), node, texts, does)
}

fn items_of<T>(there: impl Iterator<Item = (Edit, &'static str, bool)>, node: &Node, texts: &Texts, does: impl Fn(Edit) -> T) -> Vec<Item<T>> {
    let preset = text(node, "widthPreset");
    let item = |(edit, name, apart)| {
        let item = Item::new(texts.get(name), does(edit)).apart(apart);
        match edit {
            Edit::Wide => item.on(preset == Some("wide")),
            Edit::Full => item.on(preset == Some("full")),
            Edit::Delete => item.red(),
            _ => item,
        }
    };
    there.map(item).collect()
}

/// Those of the button that is over the picture: one that is there is not replaced from here.
pub(crate) fn own_items<T>(node: &Node, texts: &Texts, does: impl Fn(Edit) -> T) -> Vec<Item<T>> {
    let will_come = node.attrs().get("placeholder") == Some(&Value::Bool(true));
    let there = EDITS.into_iter().filter(|(edit, ..)| match edit {
        Edit::FromFile | Edit::FromWeb => will_come,
        Edit::Cut => !will_come && can_cut(node),
        _ => true,
    });
    // There is a line only after the ways to replace it.
    let there = there.map(|(edit, name, apart)| (edit, name, apart && (will_come || edit != Edit::Caption)));
    items_of(there, node, texts, does)
}

/// The texts of the picture that is selected.
pub(crate) struct Fields {
    view: Entity<EditorView>,
    pos: usize,
    alt: Entity<EditorView>,
    caption: Entity<EditorView>,
    _events: [Subscription; 2],
}

impl Fields {
    pub(crate) fn restyle(&self, window: &Window, cx: &mut gpui::App) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        for field in [&self.alt, &self.caption] {
            field.update(cx, |field, cx| field.set_style(style.clone(), cx));
        }
    }
}

/// Changes some attributes of the picture that is selected.
fn set(view: &Entity<EditorView>, changes: &[(&str, Value)], window: &mut Window, cx: &mut gpui::App) {
    let mut attrs = Attrs::new();
    for (name, value) in changes {
        attrs.insert(*name, value.clone());
    }
    view.update(cx, |view, cx| {
        if let Some((pos, ..)) = view.selected_picture() {
            view.run(window, cx, |tr| commands::change_picture(tr, pos, &attrs));
        }
    });
}

impl LetteraWindow {
    /// The view that has a selected picture, with its tab.
    fn with_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<(TabId, Entity<EditorView>, Node)> {
        let view = self.active_view(window, cx).filter(|view| view.read(cx).can_write())?;
        let (_, node, _) = view.read(cx).selected_picture()?;
        Some((self.panes.active()?.id(), view, node))
    }

    pub(crate) fn edit_picture(&mut self, what: Edit, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some((id, view, node)) = self.with_picture(window, cx) else { return };
        let toggle = |preset: &str| match text(&node, "widthPreset") == Some(preset) {
            true => Value::Null,
            false => Value::String(preset.into()),
        };
        match what {
            Edit::FromFile => self.replace_picture(id, &view, window, cx),
            Edit::FromWeb => self.ask_picture(id, &view, true, For::Web, window, cx),
            Edit::Cut => self.cut_picture(id, &view, &node, window, cx),
            Edit::Caption | Edit::Alt => {
                // In the panel if it is there, or under the picture.
                let in_panel = self.sidebar_open && self.panel == Panel::Picture;
                self.make_picture_fields(&view, window, cx);
                let Some(fields) = &self.picture_fields else { return };
                let field = if what == Edit::Alt { &fields.alt } else { &fields.caption }.clone();
                let style = field_style(&look::palette(window, cx), px(if in_panel { 12. } else { 14. }), cx);
                field.update(cx, |field, cx| field.set_style(style, cx));
                if in_panel {
                    window.focus(&field.focus_handle(cx), cx);
                } else {
                    self.format.update(cx, |bar, cx| bar.write_under_picture(field, window, cx));
                }
            }
            Edit::Wide => set(&view, &[("widthPreset", toggle("wide")), ("width", Value::Null)], window, cx),
            Edit::Full => set(&view, &[("widthPreset", toggle("full")), ("width", Value::Null)], window, cx),
            Edit::Delete => {
                view.update(cx, |view, cx| view.run(window, cx, commands::delete_selection));
            }
        }
    }

    /// Opens a dialog for a picture that will go where the cursor is.
    pub(crate) fn insert_picture(&mut self, what: For, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some(view) = self.active_view(window, cx) else { return };
        let Some(id) = self.panes.active().map(Tab::id) else { return };
        self.ask_picture(id, &view, false, what, window, cx);
    }

    fn ask_picture(&mut self, id: TabId, view: &Entity<EditorView>, replaces: bool, what: For, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = view.update(cx, |view, _| view.keep_place(None)) else { return };
        self.open_picture_dialog(id, (view.downgrade(), place, replaces), what, window, cx);
    }

    fn open_picture_dialog(&mut self, id: TabId, place: (gpui::WeakEntity<EditorView>, Place, bool), what: For, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.panes.tab(id).and_then(|tab| tab.path.clone());
        self.palette = None;
        let is_over = matches!(what, For::Cut(_)).then(|| place.0.clone());
        // A field is made of a text, and an empty one always is.
        let Some(dialog) = PictureDialog::new(what, document, place, window, cx) else { return };
        let events = cx.subscribe_in(&dialog, window, |this, dialog, Answer(attrs), window, cx| {
            let place = dialog.read(cx).place.clone();
            this.picture_dialog = None;
            place.0.update(cx, |view, cx| view.cover_picture(false, cx)).ok();
            this.picture_answered(place, attrs.clone(), window, cx);
            this.give_keys(window, cx);
            cx.notify();
        });
        if let Some(view) = is_over {
            view.update(cx, |view, cx| view.cover_picture(true, cx)).ok();
        }
        self.picture_dialog = Some((dialog, events));
        self.give_keys(window, cx);
        cx.notify();
    }

    /// Asks for a file to put in the place of the picture.
    fn replace_picture(&mut self, id: TabId, view: &Entity<EditorView>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = view.update(cx, |view, _| view.keep_place(None)) else { return };
        let document = self.panes.tab(id).and_then(|tab| tab.path.clone());
        let prompt = Some(self.texts(cx).get("image.replaceFromFile"));
        let files = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt });
        let view = view.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let file = files.await.ok().and_then(Result::ok).flatten().unwrap_or_default().into_iter().find(|file| is_picture(file));
            let kept = match file {
                Some(file) => {
                    let new = pictures::New::Picture(NewPicture::File(file));
                    Some(cx.background_spawn(async move { pictures::keep(new, document.as_deref(), recent::now()) }).await)
                }
                None => None,
            };
            this.update_in(cx, |this, window, cx| {
                let attrs = match kept {
                    Some(Ok(src)) => Some(commands::picture(src)),
                    Some(Err(error)) => {
                        let text = this.texts(cx).get("image.addFailed");
                        this.notify(Mood::Bad, "picture", text, Some(error.into()), None, cx);
                        None
                    }
                    None => None,
                };
                this.picture_answered((view, place, true), attrs, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn cut_picture(&mut self, id: TabId, view: &Entity<EditorView>, node: &Node, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(src), Some(tab)) = (text(node, "src").map(str::to_owned), self.panes.tab(id)) else { return };
        let folder = home(tab).map(PathBuf::from);
        let Some(place) = view.update(cx, |view, _| view.keep_place(None)) else { return };
        let size = view.read(cx).selected_picture_place().map(|(at, _)| (at.size.width.as_f32(), at.size.height.as_f32()));
        let (view, web) = (view.downgrade(), cx.global::<web::Web>().clone());
        let open = cx.background_spawn(async move { Cut::open(&src, size, folder.as_deref().map(Path::new), &web) });
        // Asked again, the last one counts.
        self.picture_opening = Some(cx.spawn_in(window, async move |this, cx| {
            let open = open.await;
            this.update_in(cx, |this, window, cx| match open {
                // Something else can have been opened meanwhile.
                Ok(cut) if !this.is_covered() && view.upgrade().is_some() => this.open_picture_dialog(id, (view, place, true), For::Cut(cut), window, cx),
                Ok(_) => this.picture_answered((view, place, true), None, window, cx),
                Err(error) => {
                    let text = this.texts(cx).get("image.loadFailed");
                    this.notify(Mood::Bad, "picture", text, Some(error.into()), None, cx);
                    this.picture_answered((view, place, true), None, window, cx);
                }
            })
            .ok();
        }));
    }

    /// Puts a picture in the place that was kept for it; without one the place is forgotten.
    fn picture_answered(&mut self, (view, place, replaces): (gpui::WeakEntity<EditorView>, Place, bool), attrs: Option<Attrs>, window: &mut Window, cx: &mut Context<Self>) {
        view.update(cx, |view, cx| match attrs {
            Some(mut attrs) if replaces => {
                // It is not one that will come any more.
                attrs.insert("placeholder", Value::Bool(false));
                for name in ["phWidth", "phHeight", "relativeSrc"] {
                    attrs.insert(name, Value::Null);
                }
                view.change_picture(place, &attrs, window, cx);
            }
            attrs => {
                view.insert_pictures(place, attrs.as_slice(), window, cx);
            }
        })
        .ok();
        self.read_files(cx);
    }

    /// The fields for the texts of the picture that is selected, if they are not there.
    fn make_picture_fields(&mut self, view: &Entity<EditorView>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pos, node, _)) = view.read(cx).selected_picture() else { return };
        let (alt, caption) = (text(&node, "alt").unwrap_or_default(), text(&node, "caption").unwrap_or_default());
        if let Some(fields) = self.picture_fields.as_ref().filter(|fields| fields.view == *view && fields.pos == pos) {
            for (field, now) in [(&fields.alt, alt), (&fields.caption, caption)] {
                // Changed elsewhere, or undone. What is written in the field is in the document at once.
                if field.read(cx).text() != now
                    && let Ok(doc) = lettera_doc::plain::document(now)
                {
                    field.update(cx, |field, cx| field.follow(&doc, window, cx));
                }
            }
            return;
        }
        let texts = &cx.global::<Environment>().texts;
        let labels = [texts.get("image.altPlaceholder"), texts.get("image.captionPlaceholder")];
        let [alt_label, caption_label] = labels;
        let (Some(alt), Some(caption)) = (field(alt_label, alt, window, cx), area(caption_label, caption, window, cx)) else { return };
        let follow = |field: &Entity<EditorView>, name: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.subscribe_in(field, window, move |this, field, event, window, cx| {
                let Some(fields) = &this.picture_fields else { return };
                let is_same = fields.view.read(cx).selected_picture().is_some_and(|(now, ..)| now == fields.pos);
                match event {
                    EditorEvent::Changed if is_same => {
                        let written = field.read(cx).text();
                        let value = if written.is_empty() { Value::Null } else { Value::String(written) };
                        set(&fields.view, &[(name, value)], window, cx);
                    }
                    EditorEvent::Submitted => this.give_keys(window, cx),
                    _ => {}
                }
            })
        };
        let events = [follow(&alt, "alt", window, cx), follow(&caption, "caption", window, cx)];
        self.picture_fields = Some(Fields { view: view.clone(), pos, alt, caption, _events: events });
    }

    /// The texts and the width of the picture that is selected.
    pub(crate) fn picture_panel(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((_, view, node)) = self.with_picture(window, cx) else { return div().into_any_element() };
        self.make_picture_fields(&view, window, cx);
        let Some(fields) = &self.picture_fields else { return div().into_any_element() };
        let texts = self.texts(cx);
        let edge = color(colors.control_border);
        let boxed = |label: &str, field: &Entity<EditorView>| {
            let field = div().min_h(px(28.)).px_2().py_1().rounded_lg().border_1().border_color(edge).child(field.clone());
            under_caption(texts.get(label), colors).child(field)
        };
        let share = view.read(cx).selected_picture().and_then(|(_, _, share)| share).unwrap_or(100.);
        let step: Step = {
            let view = view.clone();
            Rc::new(move |up, window, cx| {
                let next = (share + if up { 5. } else { -5. }).clamp(PICTURE_SHARES.0, PICTURE_SHARES.1);
                set(&view, &[("width", Value::Number(next)), ("widthPreset", Value::Null)], window, cx);
            })
        };
        let label = texts.get("image.widthSlider");
        let width = steps("picture-width", label.clone(), (share, format!("{share}%").into()), PICTURE_SHARES, step, colors);
        let preset = text(&node, "widthPreset").map(str::to_owned);
        let has_width = preset.is_some() || matches!(node.attrs().get("width"), Some(Value::Number(_)));
        let presets = [(Edit::Wide, "wide", "image.wideWidth"), (Edit::Full, "full", "image.fullWidth")].into_iter().enumerate().map(|(ix, (edit, value, key))| {
            let name = texts.get(key);
            chip(("picture-preset", ix), name.clone(), None, preset.as_deref() == Some(value), colors)
                .px_2()
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| this.edit_picture(edit, window, cx)))
        });
        let presets: Vec<_> = presets.collect();
        let own = {
            let (name, view) = (texts.get("image.ownWidth"), view.clone());
            chip(("picture-preset", 2), name.clone(), None, !has_width, colors)
                .px_2()
                .child(name)
                .on_click(move |_, window, cx| set(&view, &[("width", Value::Null), ("widthPreset", Value::Null)], window, cx))
        };
        let acts = EDITS.into_iter().filter(|(edit, ..)| match edit {
            Edit::Cut => can_cut(&node),
            edit => matches!(edit, Edit::FromFile | Edit::FromWeb | Edit::Delete),
        });
        let acts: Vec<_> = acts.map(|(edit, key, _)| {
            outlined(key, texts.get(key), colors).debug_selector(|| key.into()).on_click(cx.listener(move |this, _, window, cx| this.edit_picture(edit, window, cx)))
        }).collect();
        div()
            .id("picture-panel")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .p_3()
            .text_size(px(12.))
            .child(boxed("image.altLabel", &fields.alt))
            .child(boxed("image.captionLabel", &fields.caption))
            .child(under_caption(label, colors).child(width.h(px(26.)).justify_between().border_1().border_color(color(colors.control_border)).bg(color(colors.background))))
            .child(div().flex().flex_wrap().gap_1().children(presets).child(own))
            .child(div().flex().flex_col().gap_1().children(acts))
            .scrolled("bar")
            .into_any_element()
    }
}
