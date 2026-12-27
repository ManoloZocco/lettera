//! Card mode: a document as a deck of cards, each with an editor of its own.

use std::sync::Arc;

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton, Pixels, PromptButton,
    PromptLevel, Role, ScrollHandle, SharedString, Subscription, Window, div, linear_color_stop, linear_gradient, prelude::*, px, white,
};
use lettera_cards::{Align, Card, Deck, Fill, Fit, Overrides, STRIP_FONT, STRIP_GAP, STRIP_HEIGHT, Settings, WIDTH, Zone};
use lettera_doc::{Node, Selection};
use lettera_editor::{Colors, EditorEvent, EditorView, Style};
use lettera_theme::{Palette, Theme};
use lettera_workspace::panes::{Kind, Tab, TabId};

use crate::scrollbar::Scrolls as _;
use crate::motion::{Enters as _, Pace};
use crate::ui::Disabled as _;
use crate::notices::Mood;
use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::Environment;
use crate::cards_panel::{Fields, Pop, Pops, Section, Set};
use crate::controls::{ACTION, Size, Tone, action};
use crate::document::Document;
use crate::icons::sized;
use crate::look::{self, color};
use crate::menus::{AddCard, CopyCard, DeleteCard, MoveCardDown, MoveCardUp, UndoCards};
use crate::popup::Menus;
use crate::side::Panel;
use crate::ui::{bare, hint, toggled};
use crate::window::{LetteraWindow, home, show_pictures};
use crate::{snippets, spelling, window};

/// The least that a card is wide when all of them are on the screen, with its border.
const SMALL: f64 = 200.;
/// How far those are from one another, and from the edges.
const GAP: f64 = 16.;
const AROUND: f64 = 24.;
/// The names of a card, and of its button, for what changes under the pointer.
const CARD: &str = "card";
const DELETE: &str = "card-delete";
/// How many changes of the cards can be undone.
const PAST: usize = 20;

pub enum CardsEvent {
    Changed,
    /// The cursor moved, maybe to another card.
    Selected,
    /// Something that the editor of a card asks.
    Editor(Entity<EditorView>, EditorEvent),
    /// For a screen reader.
    Say(SharedString),
    /// To the files that the settings say.
    Export,
    /// Shows the settings of the deck, or hides them.
    Settings,
    /// The card with the cursor, as a picture.
    Copy,
    /// Back to a document.
    Leave,
}

struct Item {
    /// The same as long as the card is there.
    key: u64,
    own: Overrides,
    view: Entity<EditorView>,
    fit: Fit,
    _events: [Subscription; 2],
}

/// A card as it was.
#[derive(Clone)]
struct Slot {
    key: u64,
    card: Card,
}

pub struct CardsView {
    /// As it is in the tab.
    pub(crate) deck: Arc<Deck>,
    items: Vec<Item>,
    /// The card with the cursor, or the last that had it.
    active: usize,
    /// All the cards are on the screen, small.
    is_panorama: bool,
    /// How wide a card is then.
    small: f64,
    /// The card that the keys are moving, and where it was.
    held: Option<(u64, usize)>,
    /// If the sidebar has the settings of the deck: the window says it.
    pub(crate) has_panel: bool,
    pub(crate) pops: Pops,
    pub(crate) menus: Menus<Set>,
    pub(crate) open: Vec<Section>,
    pub(crate) fields: Fields,
    /// The name of a look to save, while the user writes it, and the button for it.
    pub(crate) preset: Option<(Entity<EditorView>, Subscription)>,
    pub(crate) preset_focus: FocusHandle,
    pub(crate) is_exporting: bool,
    past: Vec<Vec<Slot>>,
    folder: Option<String>,
    last_key: u64,
    /// The last one of those that were there at first: the others are seen to come.
    first_keys: u64,
    /// In the panorama nobody writes in a card.
    canvas_focus: FocusHandle,
    scroll: ScrollHandle,
    pub(crate) panel_scroll: ScrollHandle,
}

impl EventEmitter<CardsEvent> for CardsView {}

impl Focusable for CardsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.is_panorama { self.canvas_focus.clone() } else { self.view().focus_handle(cx) }
    }
}

/// A card that the user is dragging.
#[derive(Clone)]
struct Dragged {
    key: u64,
    name: SharedString,
    colors: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = &self.colors;
        div().px_3().py_1().rounded_lg().text_size(px(13.)).bg(color(colors.background)).text_color(color(colors.foreground)).child(self.name.clone())
    }
}

fn rgb([r, g, b]: [u8; 3]) -> gpui::Hsla {
    gpui::rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
}

/// What is behind the text of a card.
pub(crate) fn background(settings: &Settings) -> gpui::Background {
    let paint = |color: &str| rgb(lettera_cards::rgb(color).unwrap_or([255; 3]));
    match &settings.background.gradient {
        Some(gradient) if settings.background.fill == Fill::Gradient => linear_gradient(
            gradient.direction.angle(),
            linear_color_stop(paint(&gradient.from), 0.),
            linear_color_stop(paint(&gradient.to), 1.),
        ),
        _ => paint(&settings.background.color).into(),
    }
}

/// The look of the text of a card, with letters of a size on a card of [`WIDTH`]. `scale` is how much larger this one is.
fn style(settings: &Settings, own: &Overrides, size: f64, scale: f64, cx: &App) -> Style {
    let accent = cx.global::<Environment>().settings.accent_color;
    // What is not text, as a table, goes with the card whatever the theme of the app is.
    let palette = if settings.is_dark() { Theme::Dark } else { Theme::Light }.palette(accent);
    let text = rgb(settings.text_color());
    let base = look::style(false, &palette, cx);
    Style {
        font: own.body_font.clone().unwrap_or_else(|| settings.fonts.body.clone()).into(),
        size: px((size * scale) as f32),
        line_height: settings.spacing.line_height.line_height() as f32,
        measure: Pixels::MAX,
        align: match own.align.unwrap_or(settings.align) {
            Align::Left => lettera_editor::Align::Left,
            Align::Center => lettera_editor::Align::Center,
            Align::Right => lettera_editor::Align::Right,
            Align::Justify => lettera_editor::Align::Justify,
        },
        paragraph_gap: (settings.spacing.paragraph_gap.paragraph_gap() / size) as f32,
        first_indent: 0.,
        top: px(0.),
        bottom: px(0.),
        bottom_share: 0.,
        side: px(0.),
        // A heading at the start of a card is as low as in today's app.
        airy: true,
        colors: Colors { background: gpui::transparent_black(), text, cursor: text, selection: text.opacity(0.22), ..base.colors.clone() },
        ..base
    }
}

/// If a text is in a card with the letters of the deck.
fn fits<'a>(settings: &'a Settings, window: &'a Window, cx: &'a App) -> impl FnMut(&Node) -> bool + 'a {
    let own = Overrides::default();
    let (width, height) = settings.room(&own);
    let style = style(settings, &own, settings.font_size, 1., cx);
    move |doc| f64::from(EditorView::height(doc, &style, px(width as f32), window)) <= height
}

impl CardsView {
    pub fn new(deck: Arc<Deck>, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            fields: Fields::new(&deck.settings, window, cx),
            preset: None,
            preset_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            deck,
            items: Vec::new(),
            active: 0,
            is_panorama: false,
            small: SMALL - 4.,
            held: None,
            has_panel: false,
            pops: Pops::new(cx),
            menus: Menus::default(),
            open: vec![Section::Canvas, Section::Typography],
            is_exporting: false,
            past: Vec::new(),
            folder,
            last_key: 0,
            first_keys: 0,
            canvas_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
        };
        this.items = this.deck.clone().cards.iter().map(|card| this.item(card, None, window, cx)).collect();
        this.first_keys = this.last_key;
        this
    }

    fn item(&mut self, card: &Card, key: Option<u64>, window: &mut Window, cx: &mut Context<Self>) -> Item {
        let key = key.unwrap_or_else(|| {
            self.last_key += 1;
            self.last_key
        });
        let size = self.deck.settings.font_size;
        let style = style(&self.deck.settings, &card.own, size, self.scale(cx), cx);
        let folder = self.folder.clone();
        let view = cx.new(|cx| {
            let mut view = EditorView::new(card.doc.clone(), style, window, cx);
            show_pictures(&mut view, folder, cx);
            equip(&mut view, cx);
            view
        });
        let events = cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            EditorEvent::Changed => this.edited(key, window, cx),
            EditorEvent::Selected => cx.emit(CardsEvent::Selected),
            EditorEvent::Measured => this.fit_all(window, cx),
            event => cx.emit(CardsEvent::Editor(view.clone(), event.clone())),
        });
        let focus = view.focus_handle(cx);
        let focused = cx.on_focus_in(&focus, window, move |this, _, cx| {
            if let Some(ix) = this.items.iter().position(|item| item.key == key)
                && ix != this.active
            {
                this.leave_card(cx);
                this.active = ix;
                cx.emit(CardsEvent::Selected);
                cx.notify();
            }
        });
        let mut item = Item { key, own: card.own.clone(), view, fit: Fit { size, overflows: false }, _events: [events, focused] };
        self.fit(&mut item, window, cx);
        item
    }

    /// A card that is not being written shows its start.
    fn leave_card(&self, cx: &mut Context<Self>) {
        if let Some(item) = self.items.get(self.active) {
            item.view.update(cx, |view, cx| view.scroll_by(-Pixels::MAX, cx));
        }
    }

    pub(crate) fn view(&self) -> &Entity<EditorView> {
        &self.items[self.active.min(self.items.len() - 1)].view
    }

    pub(crate) fn active(&self) -> usize {
        self.active.min(self.items.len() - 1)
    }

    /// How much larger than [`WIDTH`] a card is.
    fn scale(&self, cx: &App) -> f64 {
        if self.is_panorama { self.small / WIDTH } else { cx.global::<Environment>().settings.editor_zoom.clamp(0.5, 2.5) }
    }

    /// Makes the letters of a card as large as they can be.
    fn fit(&self, item: &mut Item, window: &mut Window, cx: &mut Context<Self>) {
        let (settings, scale) = (&self.deck.settings, self.scale(cx));
        let (width, height) = settings.room(&item.own);
        item.fit = {
            let view = item.view.read(cx);
            let tall = |size| view.height_with(&style(settings, &item.own, size, 1., cx), px(width as f32), window);
            lettera_cards::fit(settings, height, |size| tall(size).into())
        };
        item.own.font_size = (item.fit.size != settings.font_size).then_some(item.fit.size);
        let style = style(settings, &item.own, item.fit.size, scale, cx);
        if item.view.read(cx).style() != &style {
            item.view.update(cx, |view, cx| view.set_style(style, cx));
        }
    }

    fn fit_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut items = std::mem::take(&mut self.items);
        for item in &mut items {
            self.fit(item, window, cx);
        }
        self.items = items;
        cx.notify();
    }

    /// Other colours, another zoom or another size of the cards.
    pub(crate) fn restyle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fit_all(window, cx);
        self.fields.restyle(window, cx);
        if let Some((field, _)) = &self.preset {
            field.update(cx, |field, cx| field.set_style(crate::palette::field_style(&look::palette(window, cx), px(12.), cx), cx));
        }
    }

    /// Other settings of the app.
    pub(crate) fn equip(&mut self, cx: &mut Context<Self>) {
        for item in &self.items {
            item.view.update(cx, equip);
        }
    }

    pub(crate) fn set_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        for item in &self.items {
            item.view.update(cx, |view, cx| show_pictures(view, folder.clone(), cx));
        }
        self.folder = folder;
    }

    // What changes the deck.

    fn slots(&self, cx: &App) -> Vec<Slot> {
        let card = |item: &Item| Card { doc: item.view.read(cx).editor().state().doc().clone(), own: item.own.clone() };
        self.items.iter().map(|item| Slot { key: item.key, card: card(item) }).collect()
    }

    /// The deck with its cards as they are now, also in the size of their letters.
    pub(crate) fn on_the_screen(&self, cx: &App) -> Deck {
        let mut deck = Deck::clone(&self.deck);
        deck.cards = self.slots(cx).into_iter().map(|slot| slot.card).collect();
        deck
    }

    /// The tab gets the deck that is on the screen.
    fn commit(&mut self, cx: &mut Context<Self>) {
        self.deck = Arc::new(self.on_the_screen(cx));
        cx.emit(CardsEvent::Changed);
        cx.notify();
    }

    /// The text of a card changed.
    fn edited(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.items.iter().position(|item| item.key == key) else { return };
        let mut item = self.items.remove(ix);
        self.fit(&mut item, window, cx);
        // To undo a change of the cards must not undo what was written after it.
        let doc = item.view.read(cx).editor().state().doc().clone();
        self.items.insert(ix, item);
        self.past.retain_mut(|slots| match slots.iter_mut().find(|slot| slot.key == key) {
            Some(slot) => {
                slot.card.doc = doc.clone();
                true
            }
            None => false,
        });
        self.commit(cx);
    }

    /// Other settings of the deck.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Settings), window: &mut Window, cx: &mut Context<Self>) {
        let deck = Arc::make_mut(&mut self.deck);
        let before = deck.settings.clone();
        change(&mut deck.settings);
        if deck.settings == before {
            return;
        }
        deck.settings.font_size_min = deck.settings.font_size_min.min(deck.settings.font_size);
        self.fields.follow(&self.deck.settings, window, cx);
        self.fit_all(window, cx);
        self.commit(cx);
    }

    /// Shows a deck that changed elsewhere: it tells nobody.
    pub(crate) fn follow(&mut self, deck: &Arc<Deck>, window: &mut Window, cx: &mut Context<Self>) {
        if Arc::ptr_eq(&self.deck, deck) {
            return;
        }
        self.deck = deck.clone();
        // What was there before is of another deck: going back to it would lose what is new.
        self.past.clear();
        if deck.cards.len() == self.items.len() {
            for (item, card) in self.items.iter_mut().zip(&deck.cards) {
                item.own = card.own.clone();
                item.view.update(cx, |view, cx| view.follow(&card.doc, window, cx));
            }
        } else {
            self.items = deck.cards.iter().map(|card| self.item(card, None, window, cx)).collect();
            self.active = self.active();
        }
        self.fields.follow(&deck.settings, window, cx);
        self.fit_all(window, cx);
    }

    fn remember(&mut self, cx: &App) {
        if self.past.len() == PAST {
            self.past.remove(0);
        }
        self.past.push(self.slots(cx));
    }

    /// Goes to a card, with the cursor at its start.
    fn go_to(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.activate(ix.min(self.items.len() - 1), window, cx);
        self.scroll.scroll_to_item(self.active);
    }

    /// Where a card starts in the document with all of them, that has a line between a card and the next.
    fn start_of(&self, ix: usize, cx: &App) -> usize {
        self.items[..ix].iter().map(|item| item.view.read(cx).editor().state().doc().content().size() + 1).sum()
    }

    /// Where the card with the cursor starts in that document.
    pub(crate) fn start(&self, cx: &App) -> usize {
        self.start_of(self.active(), cx)
    }

    /// Selects a part of the document with all the cards.
    pub(crate) fn select(&mut self, anchor: usize, head: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = (0..self.items.len()).rev().find(|ix| self.start_of(*ix, cx) <= anchor) else { return };
        let start = self.start_of(ix, cx);
        if self.is_panorama {
            self.show(false, window, cx);
        }
        self.go_to(ix, window, cx);
        let selection = Selection::Text { anchor: anchor - start, head: head.saturating_sub(start) };
        self.view().clone().update(cx, |view, cx| view.select(selection, window, cx));
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_card(cx);
        (self.active, self.held) = (ix, None);
        window.focus(&self.view().focus_handle(cx), cx);
        cx.emit(CardsEvent::Selected);
        cx.notify();
    }

    fn add(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.remember(cx);
        let item = self.item(&Card::empty(), None, window, cx);
        self.items.insert(at.min(self.items.len()), item);
        self.go_to(at, window, cx);
        self.commit(cx);
    }

    /// Moves a card to the place of another.
    fn move_to(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return;
        }
        self.remember(cx);
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.go_to(to, window, cx);
        self.commit(cx);
        self.say("cardMode.dnd.drop", from, to, cx);
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.active();
        if let Some(to) = if forward { Some(from + 1) } else { from.checked_sub(1) } {
            self.move_to(from, to, window, cx);
        }
    }

    /// Throws a card away, after a question if there is something in it.
    fn delete(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = self.slots(cx).into_iter().find(|slot| slot.key == key) else { return };
        if self.items.len() == 1 {
            return;
        }
        let answer = (!slot.card.is_empty()).then(|| {
            let texts = self.texts(cx);
            let buttons = [PromptButton::ok(texts.get("common.delete")), PromptButton::cancel(texts.get("common.cancel"))];
            window.prompt(PromptLevel::Warning, &texts.get("cardMode.deleteConfirm"), None, &buttons, cx)
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Some(answer) = answer
                && answer.await != Ok(0)
            {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                let Some(ix) = this.items.iter().position(|item| item.key == key).filter(|_| this.items.len() > 1) else { return };
                this.remember(cx);
                this.items.remove(ix);
                this.go_to(ix.min(this.items.len() - 1), window, cx);
                this.commit(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The last change of the cards, not of what is in them.
    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slots) = self.past.pop() else { return };
        let mut old = std::mem::take(&mut self.items);
        self.items = slots
            .iter()
            .map(|slot| match old.iter().position(|item| item.key == slot.key) {
                Some(ix) => old.remove(ix),
                None => self.item(&slot.card, Some(slot.key), window, cx),
            })
            .collect();
        self.fit_all(window, cx);
        self.go_to(self.active(), window, cx);
        self.commit(cx);
    }

    /// Divides the texts again in as many cards as they need.
    fn repaginate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remember(cx);
        let mut deck = Deck::clone(&self.deck);
        deck.repaginate(fits(&self.deck.settings, window, cx));
        self.items = deck.cards.iter().map(|card| self.item(card, None, window, cx)).collect();
        self.go_to(self.active(), window, cx);
        self.commit(cx);
    }

    fn show(&mut self, panorama: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_panorama = panorama;
        self.fit_all(window, cx);
        window.focus(&self.focus_handle(cx), cx);
    }

    // How it looks.

    pub(crate) fn texts<'a>(&self, cx: &'a App) -> &'a crate::Texts {
        &cx.global::<Environment>().texts
    }

    /// The strip above or below the text.
    fn strip(&self, zone: &Zone, font: &str, number: String, scale: f64) -> Div {
        let px = |size: f64| px((size * scale) as f32);
        let number = |left: bool| (zone.number == Some(left)).then(|| div().flex_none().child(number.clone()));
        let text = div().flex_1().min_w_0().truncate().font_family(font.to_owned()).children(zone.text.clone());
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(STRIP_HEIGHT))
            .gap(px(STRIP_GAP))
            .text_size(px(STRIP_FONT))
            .line_height(px(STRIP_HEIGHT))
            .opacity(0.82)
            .children(number(true))
            .child(text)
            .children(number(false))
    }

    /// The card itself: only what is in its picture.
    fn card(&self, ix: usize, scale: f64, cx: &App) -> Div {
        let (item, settings) = (&self.items[ix], &self.deck.settings);
        let zones = settings.zones(&item.own);
        let number = settings.number(ix, self.items.len());
        let px = |size: f64| px((size * scale) as f32);
        let empty = item.view.read(cx).editor().state().doc().content().size() <= 2 && !self.is_panorama;
        let hint = empty.then(|| div().absolute().inset_0().opacity(0.45).text_size(px(item.fit.size)).child(self.texts(cx).get("cardMode.placeholder")));
        let body = div().relative().flex_1().min_h_0().children(hint).child(item.view.clone());
        div()
            .w(px(WIDTH))
            .h(px(settings.ratio.height()))
            .flex()
            .flex_col()
            .gap(px(STRIP_GAP))
            .overflow_hidden()
            .bg(background(settings))
            .text_color(rgb(settings.text_color()))
            .pt(px(settings.margins.top))
            .pb(px(settings.margins.bottom))
            .pl(px(settings.margins.left))
            .pr(px(settings.margins.right))
            .children(zones.header.map(|zone| self.strip(&zone, &settings.header.font, number.clone(), scale)))
            .child(body)
            .children(zones.footer.map(|zone| self.strip(&zone, &settings.footer.font, number.clone(), scale)))
    }

    /// The keys on the handle of a card: Space takes it and leaves it, the arrows move it, Escape puts it back.
    fn handle_key(&mut self, key: u64, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.items.iter().position(|item| item.key == key) else { return };
        let from = self.held.filter(|(held, _)| *held == key).map(|(_, from)| from);
        let to = match (event.keystroke.key.as_str(), from) {
            ("space" | "enter", None) => {
                self.remember(cx);
                self.held = Some((key, at));
                self.say("cardMode.dnd.pickup", at, at, cx);
                at
            }
            ("space" | "enter", Some(from)) => {
                self.held = None;
                if from == at {
                    self.past.pop();
                }
                self.say("cardMode.dnd.drop", from, at, cx);
                at
            }
            ("up" | "left", Some(from)) if at > 0 => {
                self.say("cardMode.dnd.over", from, at - 1, cx);
                at - 1
            }
            ("down" | "right", Some(from)) if at + 1 < self.items.len() => {
                self.say("cardMode.dnd.over", from, at + 1, cx);
                at + 1
            }
            ("escape", Some(from)) => {
                self.held = None;
                self.past.pop();
                self.say("cardMode.dnd.cancel", from, from, cx);
                from
            }
            _ => return,
        };
        cx.stop_propagation();
        if to != at {
            let item = self.items.remove(at);
            self.items.insert(to, item);
            self.active = to;
            self.scroll.scroll_to_item(to);
            self.fit_all(window, cx);
            self.commit(cx);
        }
        cx.notify();
    }

    fn say(&self, key: &str, card: usize, place: usize, cx: &mut Context<Self>) {
        let [name, place, all] = [card + 1, place + 1, self.items.len()].map(|number| number.to_string());
        let said = self.texts(cx).get(key).replace("{{n}}", &name).replace("{{position}}", &place).replace("{{total}}", &all);
        cx.emit(CardsEvent::Say(said.into()));
    }

    /// A card to write in. What can be done with it is around it, while the pointer or the cursor is there.
    fn editing(&self, ix: usize, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (item, scale) = (&self.items[ix], self.scale(cx));
        let (key, count, muted) = (item.key, self.items.len(), color(colors.muted_foreground));
        let has_keys = item.view.focus_handle(cx).is_focused(window);
        let texts = self.texts(cx);
        let n = (ix + 1).to_string();
        let label = texts.get("cardMode.cardLabel").replace("{{n}}", &n).replace("{{total}}", &count.to_string());
        let handle = texts.with("cardMode.dragHandle", "n", &n);
        let dragged = Dragged { key, name: label.clone().into(), colors: *colors };
        let height = px((self.deck.settings.ratio.height() * scale) as f32);
        let shown = if has_keys { 1. } else { 0. };
        let number = div().absolute().top(px(-18.)).left_0().text_size(px(11.)).line_height(px(16.5)).text_color(muted).child(n);
        let size = div()
            .absolute()
            .top(px(4.))
            .left_full()
            .ml(px(6.))
            .px(px(5.))
            .py(px(1.))
            .rounded(px(3.))
            .text_size(px(11.))
            .line_height(px(16.5))
            .whitespace_nowrap()
            .text_color(muted)
            .bg(color(colors.foreground).opacity(0.1))
            .opacity(shown)
            .group_hover(CARD, |s| s.opacity(1.))
            .child(format!("{}px", item.fit.size.round()));
        let grip = bare(("card-handle", key as usize), handle.clone(), colors)
            .debug_selector(|| format!("card-handle-{ix}"))
            .tab_index(0)
            .tooltip(hint(handle))
            .absolute()
            .left(px(-34.))
            .top(height / 2. - px(12.))
            .size(px(24.))
            .cursor_grab()
            .opacity(shown)
            .group_hover(CARD, |s| s.opacity(1.))
            .focus(|s| s.opacity(1.))
            .child(sized("grip-vertical", 16., muted))
            .on_key_down(cx.listener(move |this, event, window, cx| this.handle_key(key, event, window, cx)))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
        let delete = (count > 1).then(|| {
            let (name, red) = (texts.get("cardMode.deleteCard"), color(colors.destructive));
            bare(("card-delete", key as usize), name.clone(), colors)
                .debug_selector(|| format!("card-delete-{ix}"))
                .group(DELETE)
                .tab_index(0)
                .tooltip(hint(name))
                .absolute()
                .top(px(-26.))
                .right_0()
                .size(px(24.))
                .rounded_sm()
                .opacity(shown)
                .group_hover(CARD, |s| s.opacity(1.))
                .focus(|s| s.opacity(1.))
                .hover(move |s| s.bg(red.opacity(0.12)))
                .child(sized("trash2", 14., muted).group_hover(DELETE, move |s| s.text_color(red)))
                .on_click(cx.listener(move |this, _, window, cx| this.delete(key, window, cx)))
        });
        let warning = item.fit.overflows.then(|| {
            let (full, divide) = (texts.get("cardMode.overflowWarning"), texts.get("cardMode.redistribute"));
            let button = action(("card-divide", key as usize), divide.clone(), Tone::Alarm, Size::Medium, colors)
                .debug_selector(|| format!("card-divide-{ix}"))
                .px_3()
                .font_weight(FontWeight::MEDIUM)
                .shade(Shade::Small)
                .child(divide.to_uppercase())
                .on_click(cx.listener(|this, _, window, cx| this.repaginate(window, cx)));
            let status = div().id(("card-full", key as usize)).role(Role::Status).spoken().aria_label(full);
            div().absolute().bottom(px(-32.)).left_0().right_0().flex().justify_center().child(status).child(button)
        });
        let shadow = |down: f32, blur: f32, wide: f32, ink: gpui::Hsla| BoxShadow::new(px(0.), px(down), ink).blur_radius(px(blur / 2.)).spread_radius(px(wide));
        let around = if item.fit.overflows {
            let red = color(colors.destructive);
            vec![shadow(0., 0., 2., red), shadow(0., 15., 0., gpui::rgba(0xef44_444d).into())]
        } else if has_keys {
            vec![shadow(2., 16., 0., gpui::black().opacity(0.15)), shadow(0., 0., 2., gpui::rgba(0x3b82_f666).into())]
        } else {
            vec![shadow(2., 8., 0., gpui::black().opacity(0.1))]
        };
        let target = vec![shadow(0., 0., 2., color(colors.primary))];
        div()
            .id(("card", key as usize))
            .debug_selector(|| format!("card-{ix}"))
            .role(Role::Group)
            .aria_label(label)
            .group(CARD)
            .relative()
            .flex_none()
            .child(number)
            .child(size)
            .child(grip)
            .children(delete)
            .child(
                self.card(ix, scale, cx)
                    .rounded_sm()
                    .shadow(around)
                    .drag_over::<Dragged>(move |card, _, _, _| card.shadow(target.clone()))
                    .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                        if let Some(from) = this.items.iter().position(|item| item.key == dragged.key) {
                            this.move_to(from, ix, window, cx);
                        }
                    }))
                    .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                        if this.active != ix {
                            this.activate(ix, window, cx);
                        }
                    })),
            )
            .children(warning)
            .into_any_element()
    }

    /// A small card, to go to it.
    fn thumbnail(&self, ix: usize, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let card = Card { doc: self.items[ix].view.read(cx).editor().state().doc().clone(), own: Overrides::default() };
        let words = Some(card.snippet()).filter(|words| !words.is_empty()).unwrap_or_else(|| texts.get("cardMode.panorama.emptyCard").to_string());
        let n = (ix + 1).to_string();
        let mut label = texts.get("cardMode.panorama.cardName").replace("{{n}}", &n).replace("{{text}}", &words);
        let is_full = self.items[ix].fit.overflows;
        if is_full {
            label = format!("{label}. {}", texts.get("cardMode.overflow"));
        }
        let primary = color(colors.primary);
        let ring = vec![BoxShadow::new(px(0.), px(0.), white().opacity(0.85)).spread_radius(px(2.))];
        let full = is_full.then(|| div().absolute().top(px(6.)).right(px(6.)).size(px(8.)).rounded_full().bg(gpui::rgb(0x00ef_4444)).shadow(ring));
        let lifted = vec![BoxShadow::new(px(0.), px(4.), gpui::black().opacity(0.18)).blur_radius(px(8.))];
        let number = div()
            .absolute()
            .bottom(px(6.))
            .right(px(6.))
            .px(px(6.))
            .py(px(2.))
            .rounded_sm()
            .text_size(px(10.))
            .line_height(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(gpui::black().opacity(0.7))
            .text_color(white())
            .child(n);
        div()
            .relative()
            .flex_none()
            .group(CARD)
            .p(px(2.))
            // Under the card: over it, it would be seen through the button.
            .child(self.card(ix, self.scale(cx), cx).rounded_sm().group_hover(CARD, move |s| s.shadow(lifted)))
            .child(
                div()
                    .id(("thumbnail", ix))
                    .debug_selector(|| format!("thumbnail-{ix}"))
                    .role(Role::Button)
                    .aria_label(SharedString::from(label))
                    .tab_index(0)
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_pointer()
                    .rounded(px(6.))
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .hover(move |s| s.border_color(primary))
                    .focus_visible(move |s| s.border_color(primary))
                    .child(number)
                    .children(full)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show(false, window, cx);
                        this.go_to(ix, window, cx);
                    })),
            )
            .into_any_element()
    }

    fn top_bar(&self, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let texts = self.texts(cx);
        let (strong, muted, border, primary) = (color(colors.foreground), color(colors.muted_foreground), color(colors.border), color(colors.primary));
        let place = texts.get("cardMode.slideCount").replace("{{current}}", &(self.active() + 1).to_string()).replace("{{total}}", &self.items.len().to_string());
        let view = |ix: usize, (key, tip): (&str, &str), picture: &'static str, panorama: bool| {
            let on = self.is_panorama == panorama;
            let ink = if on { strong } else { muted };
            bare(("cards-view", ix), texts.get(key), colors)
                .debug_selector(|| format!("cards-view-{ix}"))
                .group(ACTION)
                .tab_index(0)
                .tooltip(hint(texts.get(tip)))
                .aria_toggled(toggled(on))
                .h(px(28.))
                .px(px(10.))
                .gap(px(6.))
                .rounded_sm()
                .text_color(ink)
                .when(on, |button| button.bg(color(colors.background)).shade(Shade::Small))
                .when(!on, |button| button.hover(move |s| s.text_color(strong)))
                .child(sized(picture, 14., ink).group_hover(ACTION, move |s| s.text_color(strong)))
                .child(texts.get(key))
                .on_click(cx.listener(move |this, _, window, cx| this.show(panorama, window, cx)))
        };
        let views = div()
            .id("cards-views")
            .role(Role::Group)
            .aria_label(texts.get("cardMode.viewMode"))
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .rounded_lg()
            .border_1()
            .border_color(border)
            .bg(strong.opacity(0.05))
            .child(view(0, ("cardMode.editing", "cardMode.editingView"), "list", false))
            .child(view(1, ("cardMode.panorama", "cardMode.panoramaView"), "layout-grid", true));
        // A button of the bar: with a color while what it is for is on the screen.
        let button = |id: &'static str, label: SharedString, tip: &str, picture: &'static str, on: bool| {
            bare(id, label, colors)
                .debug_selector(|| id.to_owned())
                .tab_index(0)
                .tooltip(hint(texts.get(tip)))
                .flex_none()
                .h(px(30.))
                .px(px(10.))
                .gap(px(6.))
                .border_1()
                .map(|button| {
                    if on {
                        return button.bg(primary.opacity(0.15)).border_color(primary.opacity(0.4));
                    }
                    button.bg(strong.opacity(0.1)).border_color(border).hover(move |s| s.bg(strong.opacity(0.15)))
                })
                .child(sized(picture, 14., strong))
        };
        let label = texts.get(if self.is_exporting { "cardMode.exporting" } else { "cardMode.exportButton" });
        let is_lit = self.is_exporting || self.pops.is_open(Pop::Export);
        let export = bare("cards-export", label.clone(), colors)
            .debug_selector(|| "cards-export".into())
            .tab_index(0)
            .flex_none()
            .h(px(30.))
            .px(px(13.))
            .gap(px(6.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(colors.primary_foreground))
            .bg(if is_lit { primary.opacity(0.8) } else { primary })
            .when(!is_lit, |button| button.hover(move |s| s.bg(primary.opacity(0.9))))
            .child(sized("download", 14., color(colors.primary_foreground)))
            .child(label);
        let settings = button("cards-panel", texts.get("cardMode.settingsToggle"), "cardMode.toggleSettings", "settings", self.has_panel)
            .aria_toggled(toggled(self.has_panel))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(CardsEvent::Settings)));
        let leave = button("cards-leave", texts.get("cardMode.exitShort"), "cardMode.exit", "x", false)
            .child(texts.get("cardMode.exitShort"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(CardsEvent::Leave)));
        let export = if self.is_exporting {
            export.disabled()
        } else {
            self.opens(export, Pop::Export, cx)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(40.))
            .px_4()
            .border_b_1()
            .border_color(border)
            .bg(color(colors.background))
            .text_size(px(12.))
            .line_height(px(16.))
            .child(views)
            .child(div().flex_1())
            .child(div().id("cards-place").role(Role::Status).spoken().aria_label(place.clone()).text_color(muted).child(place))
            .child(export)
            .child(settings)
            .child(leave)
            .children(self.export_panel(colors, cx))
    }

    /// The small cards take all the width that there is.
    fn fill(&mut self, width: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let width = f64::from(width) - 2. * AROUND;
        let count = ((width + GAP) / (SMALL + GAP)).floor().max(1.);
        let small = ((width - GAP * (count - 1.)) / count).floor().max(SMALL) - 4.;
        if (small - self.small).abs() > 0.5 {
            self.small = small;
            self.fit_all(window, cx);
        }
    }

    fn canvas(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let texts = self.texts(cx);
        let (label, add) = (if self.is_panorama { "cardMode.panoramaLabel" } else { "cardMode.canvasLabel" }, texts.get("cardMode.addCard"));
        let canvas = div()
            .id("cards")
            .key_context("Canvas")
            .track_focus(&self.canvas_focus)
            .role(Role::Region)
            .aria_label(texts.get(label))
            .size_full()
            .overflow_y_scroll()
            .flex();
        let around = div().relative().flex_1().min_w_0().h_full().bg(color(colors.muted));
        let all = 0..self.items.len();
        if self.is_panorama {
            let this = cx.weak_entity();
            let measure = gpui::canvas(
                move |at, window, cx| {
                    window.defer(cx, move |window, cx| {
                        this.update(cx, |this, cx| this.fill(at.size.width, window, cx)).ok();
                    });
                },
                |_, (), _, _| {},
            );
            let cards: Vec<_> = all.map(|ix| self.thumbnail(ix, colors, cx)).collect();
            return around
                .child(measure.absolute().top_0().left_0().size_full())
                .child(canvas.flex_wrap().content_start().gap(px(GAP as f32)).p(px(AROUND as f32)).children(cards).scrolled_by("bar", &self.scroll));
        }
        let (scale, strong, primary) = (self.scale(cx) as f32, color(colors.foreground), color(colors.primary));
        let add = bare("card-add", add.clone(), colors)
            .debug_selector(|| "card-add".into())
            .group(ACTION)
            .tab_index(0)
            .flex_none()
            .flex_col()
            .gap_2()
            .w(px(WIDTH as f32 * scale))
            .h(px(WIDTH as f32 * scale * 4. / 3.))
            .mb(px(48.))
            .rounded_sm()
            .border_2()
            .border_dashed()
            .border_color(color(colors.border))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(colors.muted_foreground))
            .hover(move |s| s.text_color(strong).border_color(primary.opacity(0.5)))
            .child(sized("plus", 24., color(colors.muted_foreground)).group_hover(ACTION, move |s| s.text_color(strong)))
            .child(add)
            .on_click(cx.listener(|this, _, window, cx| this.add(this.items.len(), window, cx)));
        let cards: Vec<_> = all
            .map(|ix| {
                let (key, card) = (self.items[ix].key, self.editing(ix, colors, window, cx));
                if key > self.first_keys { div().flex_none().child(card).enters(("card-comes", key), 20., Pace::Time(200)) } else { card }
            })
            .collect();
        around.child(canvas.flex_col().items_center().gap_6().py(px(48.)).children(cards).child(add).scrolled_by("bar", &self.scroll))
    }
}

/// What the editor of a card takes from the settings of the app.
fn equip(view: &mut EditorView, cx: &mut Context<EditorView>) {
    view.set_typing(window::typing(&cx.global::<Environment>().settings));
    view.set_abbreviations(cx.global::<Environment>().abbreviations.clone());
    view.set_snippets(snippets::for_the_editor(cx));
    view.set_spelling(spelling::for_the_editor(cx), cx);
    view.set_hints(window::hints(cx));
}

impl Render for CardsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        div()
            .key_context("Cards")
            .on_action(cx.listener(|this, _: &AddCard, window, cx| this.add(this.active() + 1, window, cx)))
            .on_action(cx.listener(|this, _: &MoveCardUp, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &MoveCardDown, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &DeleteCard, window, cx| this.delete(this.items[this.active()].key, window, cx)))
            .on_action(cx.listener(|_, _: &CopyCard, _, cx| cx.emit(CardsEvent::Copy)))
            .on_action(cx.listener(|this, _: &UndoCards, window, cx| this.undo(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .text_color(color(colors.foreground))
            .child(self.top_bar(&colors, cx))
            .child(div().flex().flex_1().min_h_0().child(self.canvas(&colors, window, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, _| {})
    }
}

impl LetteraWindow {
    /// Selects a part of the document of a tab, whatever shows it.
    pub(crate) fn select_in(&mut self, id: TabId, anchor: usize, head: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cards) = self.cards(id, window, cx) {
            cards.update(cx, |cards, cx| cards.select(anchor, head, window, cx));
        } else if let Some(view) = self.view(id, window, cx) {
            view.update(cx, |view, cx| view.select(Selection::Text { anchor, head }, window, cx));
        }
    }

    /// The deck of a tab, made now if it is the first time that it is shown.
    pub(crate) fn cards(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<CardsView>> {
        let tab = self.panes.tab(id)?;
        let deck = tab.content.deck.clone()?;
        if let Some((cards, _)) = self.decks.get(&id) {
            return Some(cards.clone());
        }
        let folder = home(tab).map(str::to_owned);
        let cards = cx.new(|cx| CardsView::new(deck, folder, window, cx));
        let events = cx.subscribe_in(&cards, window, move |this, cards, event, window, cx| match event {
            CardsEvent::Changed => {
                let deck = cards.read(cx).deck.clone();
                this.cards_changed(id, &deck, window, cx);
            }
            CardsEvent::Selected => {
                this.look_at_the_card(id, window, cx);
                this.place(cx);
            }
            CardsEvent::Editor(view, event) => this.editor_asks(id, view, event, window, cx),
            CardsEvent::Say(what) => {
                this.said = what.clone();
                cx.notify();
            }
            CardsEvent::Export => this.export_cards(id, window, cx),
            CardsEvent::Settings => {
                if this.sidebar_open && this.panel == Panel::Cards {
                    this.toggle_sidebar(cx);
                } else {
                    this.open_panel(Panel::Cards, cx);
                }
            }
            CardsEvent::Copy => this.copy_card(id, window, cx),
            CardsEvent::Leave => this.toggle_cards(window, cx),
        });
        self.decks.insert(id, (cards.clone(), events));
        Some(cards)
    }

    /// The panels that work on an editor go to the card with the cursor.
    fn look_at_the_card(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.active_view(window, cx).filter(|_| self.panes.active().map(Tab::id) == Some(id));
        if let (Some((find, _)), Some(view)) = (&self.find, view)
            && !find.read(cx).looks_in(&view)
        {
            find.update(cx, |find, cx| find.look_in(Some(view), window, cx));
        }
    }

    fn cards_changed(&mut self, id: TabId, deck: &Arc<Deck>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.panes.tab(id).map(|tab| tab.content.with_deck(deck.clone())) else { return };
        self.replaced(id, |tab| (tab.content.doc, tab.content.deck) = (document.doc.clone(), document.deck.clone()), &document.doc, window, cx);
    }

    /// Makes cards of the active document, or a document of its cards.
    pub(crate) fn toggle_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.active().filter(|tab| matches!(tab.kind, Kind::Rich | Kind::Cards)) else { return };
        let (id, content, unsaved) = (tab.id(), &tab.content, tab.unsaved);
        let (document, unsaved) = match tab.kind {
            Kind::Cards => {
                let (document, changed) = content.without_deck();
                (document, unsaved || changed)
            }
            _ => {
                let settings = Settings::default();
                let deck = Deck::of(&content.doc, settings.clone(), fits(&settings, window, cx));
                let Some(deck) = deck.with_frontmatter(content.frontmatter.as_deref().unwrap_or_default()) else {
                    let text = self.texts(cx).get("cardMode.brokenFrontmatter");
                    return self.notify(Mood::Bad, "cards", text, None, None, cx);
                };
                // Who only looks at the cards leaves the file as it is.
                (content.become_deck(deck, unsaved), unsaved)
            }
        };
        self.become_document(id, &document, unsaved, window, cx);
    }

    /// A tab has another document, that can be of another kind. It is to be saved if it is `unsaved`.
    pub(crate) fn become_document(&mut self, id: TabId, document: &Document, unsaved: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown.remove(&id);
        let change = |tab: &mut Tab<Document>| {
            (tab.kind, tab.unsaved) = (document.kind(), unsaved);
            tab.content = tab.content.with_text_of(document);
        };
        self.panes.update(id, true, change);
        self.tabs_changed(window, cx);
        if unsaved {
            self.save_later(id, window, cx);
        }
    }
}
