//! What is asked about a picture before it is there: its address on the web, the size of the one that will come, or the
//! part of it to keep, that is chosen over the picture itself.

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DragMoveEvent, Empty, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Image, ImageFormat, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Role, SharedString, Subscription, Task, Window, anchored, black, div, img, prelude::*, px, white,
};
use image::ImageDecoder;
use lettera_doc::commands;
use lettera_editor::{EditorEvent, EditorView, Place};
use lettera_model::{Attrs, Value};

use crate::ui::Disabled as _;
use crate::ui::Spoken as _;
use crate::Environment;
use crate::compile::field;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::palette::{Dismiss, field_style};
use crate::pictures::{self, New};
use crate::controls::{Size, Tone, action, wheel};
use crate::settings_controls::radio;
use crate::ui::{Keys, bare, dialog_title, hung_sheet, plain, ring, step_inside, toggled};
use crate::settings_panel::put;
use crate::{export, recent, web};

/// The sizes to choose from, with their names.
const SIZES: [(&str, f64, f64); 5] =
    [("16:9", 1600., 900.), ("4:3", 1200., 900.), ("1:1", 1000., 1000.), ("3:2", 1200., 800.), ("9:16", 900., 1600.)];

/// The least and the most that a side of the picture that will come can be.
const SIDES: (f64, f64) = (50., 4000.);

/// The room for the picture to cut, until it is known where it is.
const ROOM: (f32, f32) = (600., 400.);

/// The side of what can be dragged, and of what is seen of it.
const HANDLE: (f32, f32) = (12., 8.);

/// The side of the least part that can be kept.
const LEAST: f32 = 20.;

/// The picture that is there now, to cut.
pub struct Cut {
    /// As it is stored, turned as it has to be seen.
    whole: Arc<image::DynamicImage>,
    /// What the window shows.
    shown: Arc<Image>,
    /// The size that it has there.
    size: (f32, f32),
    name: String,
    is_photo: bool,
}

impl Cut {
    /// The picture that an address leads to, and the `size` that it has in the window. It takes time: not where the windows are drawn.
    pub fn open(src: &str, size: Option<(f32, f32)>, folder: Option<&std::path::Path>, web: &web::Web) -> Result<Self, String> {
        let data = if export::is_data(src) {
            export::from_address(src).ok_or("the address cannot be read")?
        } else if web::is_address(src) {
            web.picture(src)?
        } else {
            let path: PathBuf = export::picture_path(folder, src).ok_or("the picture has no file")?;
            std::fs::read(path).map_err(|error| error.to_string())?
        };
        let name = if export::is_data(src) {
            "image".into()
        } else if web::is_address(src) {
            web::name_of(src)
        } else {
            let name = src.rsplit(['/', '\\']).next().unwrap_or("image");
            name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned()
        };
        Self::read(&data, &name, size)
    }

    fn read(data: &[u8], name: &str, size: Option<(f32, f32)>) -> Result<Self, String> {
        let error = |error: image::ImageError| error.to_string();
        let reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|error| error.to_string())?;
        let is_photo = reader.format() == Some(image::ImageFormat::Jpeg);
        let mut decoder = reader.into_decoder().map_err(error)?;
        // A photo says which side is up: the one that is written has no such note.
        let up = decoder.orientation().map_err(error)?;
        let mut whole = image::DynamicImage::from_decoder(decoder).map_err(error)?;
        whole.apply_orientation(up);
        let (wide, high) = (whole.width() as f32, whole.height() as f32);
        let share = (ROOM.0 / wide).min(ROOM.1 / high).min(1.);
        let size = size.unwrap_or((wide * share, high * share));
        // For a screen with small points; not larger than it is.
        let small = whole.thumbnail(whole.width().min((size.0 * 2.).ceil() as u32), whole.height().min((size.1 * 2.).ceil() as u32));
        let mut png = Vec::new();
        small.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(error)?;
        Ok(Self {
            whole: Arc::new(whole),
            shown: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
            size,
            name: format!("cropped-{name}"),
            is_photo,
        })
    }

    /// The part of the picture that `area` has, as a file.
    fn cut(whole: &image::DynamicImage, size: (f32, f32), area: Area, is_photo: bool) -> Result<(ImageFormat, Vec<u8>), String> {
        let scale = (whole.width() as f32 / size.0, whole.height() as f32 / size.1);
        let side = |length: f32, scale: f32| ((length * scale).round() as u32).max(1);
        let part = whole.crop_imm((area.x * scale.0).round() as u32, (area.y * scale.1).round() as u32, side(area.w, scale.0), side(area.h, scale.1));
        let mut bytes = Vec::new();
        if is_photo {
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
            part.to_rgb8().write_with_encoder(encoder).map_err(|error| error.to_string())?;
            return Ok((ImageFormat::Jpeg, bytes));
        }
        part.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).map_err(|error| error.to_string())?;
        Ok((ImageFormat::Png, bytes))
    }
}

/// The part to keep, in the points of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// What the mouse took: which sides go with it, -1 for the left or the top one, 1 for the other. Without any, it is all the area.
type Sides = (i8, i8);

impl Area {
    /// The same part, when the picture is drawn larger or smaller.
    fn scaled(self, (x, y): (f32, f32)) -> Self {
        Self { x: self.x * x, y: self.y * y, w: self.w * x, h: self.h * y }
    }

    fn moved(self, (dx, dy): (f32, f32), (wide, high): (f32, f32)) -> Self {
        let place = |at: f32, room: f32| at.min(room).max(0.);
        Self { x: place(self.x + dx, wide - self.w), y: place(self.y + dy, high - self.h), ..self }
    }

    fn resized(self, sides: Sides, (dx, dy): (f32, f32), (wide, high): (f32, f32)) -> Self {
        let one = |at: f32, length: f32, side: i8, by: f32, room: f32| {
            // A picture can be smaller than the least.
            let least = LEAST.min(room);
            match side {
                -1 => {
                    let new = (at + by).min(at + length - least).max(0.);
                    (new, at + length - new)
                }
                1 => (at, (length + by).max(least).min(room - at)),
                _ => (at, length),
            }
        };
        let (x, w) = one(self.x, self.w, sides.0, dx, wide);
        let (y, h) = one(self.y, self.h, sides.1, dy, high);
        Self { x, y, w, h }
    }
}

/// What the mouse is taking, and where from.
struct Taken {
    sides: Sides,
}

impl Render for Taken {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

enum Ask {
    /// `keeps` is if the picture is to be beside the document, and not only its address in it.
    Web { address: Entity<EditorView>, keeps: bool, _events: Subscription },
    Size { sides: [Entity<EditorView>; 2], _events: [Subscription; 2] },
    Cut { cut: Cut, area: Area, from: Option<(Point<Pixels>, Area)> },
}

/// What a dialog is for.
pub enum For {
    Web,
    Size,
    Cut(Cut),
}

/// The attributes of the picture, or nothing if the user thought better of it.
pub struct Answer(pub Option<Attrs>);

pub struct PictureDialog {
    ask: Ask,
    /// The document that the picture is for: without a file it has no folder to keep one in.
    document: Option<String>,
    /// Where the picture goes, and if there is one to change.
    pub place: (gpui::WeakEntity<EditorView>, Place, bool),
    working: Option<Task<()>>,
    error: Option<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<Answer> for PictureDialog {}

impl Focusable for PictureDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.ask {
            Ask::Web { address, .. } => address.focus_handle(cx),
            Ask::Size { sides, .. } => sides[0].focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

/// A field with a larger text.
fn large_field(label: &str, text: &str, window: &mut Window, cx: &mut App) -> Option<Entity<EditorView>> {
    let field = field(cx.global::<Environment>().texts.get(label), text, window, cx)?;
    let style = field_style(&look::palette(window, cx), px(14.), cx);
    field.update(cx, |field, cx| field.set_style(style, cx));
    Some(field)
}

/// The number that is written in a field.
fn side(field: &Entity<EditorView>, cx: &App) -> f64 {
    field.read(cx).text().trim().parse().unwrap_or(0.)
}

fn sized(wide: f64, high: f64) -> Attrs {
    let mut attrs = commands::picture("");
    attrs.insert("placeholder", Value::Bool(true));
    attrs.insert("phWidth", Value::Number(wide));
    attrs.insert("phHeight", Value::Number(high));
    attrs
}

impl PictureDialog {
    pub fn new(what: For, document: Option<String>, place: (gpui::WeakEntity<EditorView>, Place, bool), window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let address = large_field("imageInsert.urlPlaceholder", "", window, cx)?;
        let sides = [large_field("imageInsert.widthPx", "1600", window, cx)?, large_field("imageInsert.heightPx", "900", window, cx)?];
        Some(cx.new(|cx| Self::with(what, address, sides, document, place, window, cx)))
    }

    fn with(what: For, address: Entity<EditorView>, sides: [Entity<EditorView>; 2], document: Option<String>, place: (gpui::WeakEntity<EditorView>, Place, bool), window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let ask = match what {
            For::Web => {
                let events = cx.subscribe_in(&address, window, |this, _, event, _, cx| match event {
                    EditorEvent::Submitted => this.confirm(cx),
                    EditorEvent::Changed => {
                        this.error = None;
                        cx.notify();
                    }
                    _ => {}
                });
                Ask::Web { address, keeps: document.is_some(), _events: events }
            }
            For::Size => {
                let events = [0, 1].map(|ix| {
                    cx.subscribe(&sides[ix], |this, _, event, cx| match event {
                        EditorEvent::Submitted => this.confirm(cx),
                        EditorEvent::Changed => cx.notify(),
                        _ => {}
                    })
                });
                Ask::Size { sides, _events: events }
            }
            For::Cut(cut) => {
                let area = Area { x: 0., y: 0., w: cut.size.0, h: cut.size.1 };
                Ask::Cut { cut, area, from: None }
            }
        };
        Self { ask, document, place, working: None, error: None, focus }
    }

    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.working.is_some() {
            return;
        }
        let now = recent::now();
        match &self.ask {
            Ask::Web { address, keeps, .. } => {
                let address = address.read(cx).text().trim().to_owned();
                if !web::is_address(&address) {
                    self.error = Some(cx.global::<Environment>().texts.get("imageInsert.invalidUrl"));
                    return cx.notify();
                }
                if !keeps {
                    return cx.emit(Answer(Some(commands::picture(address))));
                }
                let web = cx.global::<web::Web>().clone();
                let taken = cx.background_spawn(async move {
                    let bytes = web.picture(&address)?;
                    let end = export::picture_kind(&bytes).ok_or("this is not a picture")?;
                    Ok(New::Named(format!("{}.{end}", web::name_of(&address)), bytes))
                });
                self.keep(taken, now, cx);
            }
            Ask::Size { sides: [wide, high], .. } => {
                let within = |field| side(field, cx).round().clamp(SIDES.0, SIDES.1);
                cx.emit(Answer(Some(sized(within(wide), within(high)))));
            }
            Ask::Cut { cut, area, .. } => {
                let (whole, size, area, is_photo, name) = (cut.whole.clone(), cut.size, *area, cut.is_photo, cut.name.clone());
                let taken = cx.background_spawn(async move {
                    let (format, bytes) = Cut::cut(&whole, size, area, is_photo)?;
                    Ok(New::Named(format!("{name}.{}", format.extension()), bytes))
                });
                self.keep(taken, now, cx);
            }
        }
    }

    /// Waits for a picture and writes it beside the document. Who closes the dialog before does not find it there.
    fn keep(&mut self, taken: Task<Result<New, String>>, now: i64, cx: &mut Context<Self>) {
        self.error = None;
        let document = self.document.clone();
        self.working = Some(cx.spawn(async move |this, cx| {
            let kept = match taken.await {
                Ok(new) => cx.background_spawn(async move { pictures::keep(new, document.as_deref(), now) }).await,
                Err(error) => Err(error),
            };
            this.update(cx, |this, cx| {
                this.working = None;
                match kept {
                    Ok(src) => cx.emit(Answer(Some(commands::picture(src)))),
                    Err(error) => this.error = Some(error.into()),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The arrows move the area; with Shift they move its last corner.
    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Ask::Cut { cut, area, .. } = &mut self.ask else { return };
        let keys = &event.keystroke;
        let by = if keys.modifiers.alt { 1. } else { 10. };
        let by = match keys.key.as_str() {
            "left" => (-by, 0.),
            "right" => (by, 0.),
            "up" => (0., -by),
            "down" => (0., by),
            "enter" => {
                cx.stop_propagation();
                return self.confirm(cx);
            }
            _ => return,
        };
        *area = if keys.modifiers.shift { area.resized((1, 1), by, cut.size) } else { area.moved(by, cut.size) };
        cx.stop_propagation();
        cx.notify();
    }

    #[cfg(test)]
    pub fn area(&self) -> (f32, f32, f32, f32) {
        let Ask::Cut { area, .. } = &self.ask else { panic!("nothing to cut") };
        (area.x, area.y, area.w, area.h)
    }

    fn step(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        step_inside(&self.focus, next, window, cx);
    }

    /// The edge of a field, that stands out when it has the keys.
    fn boxed(field: &Entity<EditorView>, colors: &lettera_theme::Palette, window: &Window, cx: &App) -> gpui::Div {
        let has_keys = field.focus_handle(cx).is_focused(window);
        let boxed = div().px_3().rounded_lg().border_1().border_color(color(colors.control_border)).bg(color(colors.background));
        boxed.when(has_keys, |boxed| boxed.shadow(ring(colors))).overflow_hidden().child(field.clone())
    }

    fn web(&self, address: &Entity<EditorView>, keeps: bool, colors: &lettera_theme::Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        // Without a folder there is only one way.
        let hint = self.document.is_none().then(|| texts.get("imageInsert.saveFirstHint"));
        let names = [texts.get("imageInsert.downloadCopy"), texts.get("imageInsert.linkRemote")];
        let is_new = self.document.is_none();
        let ways = names.into_iter().enumerate().map(|(ix, name)| {
            let way = radio(("picture-keeps", ix), name, keeps == (ix == 0), colors).text_size(px(12.)).line_height(px(16.));
            if is_new && ix == 0 {
                return way.tab_stop(false).disabled().cursor_not_allowed();
            }
            way.on_click(cx.listener(move |this, _, _, cx| {
                if let Ask::Web { keeps, .. } = &mut this.ask {
                    *keeps = ix == 0;
                }
                cx.notify();
            }))
        });
        let ways: Vec<_> = ways.collect();
        let hint = hint.map(|hint| plain(hint).pl_5().text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Self::boxed(address, colors, window, cx).h(px(38.)).py(px(7.5)))
            .child(div().flex().flex_col().gap_1p5().children(ways).children(hint))
            .into_any_element()
    }

    fn size(&self, sides: &[Entity<EditorView>; 2], colors: &lettera_theme::Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let now = (side(&sides[0], cx), side(&sides[1], cx));
        let (primary, quiet, lit) = (color(colors.primary), color(colors.muted_foreground), color(colors.foreground).opacity(0.05));
        let sizes = SIZES.into_iter().enumerate().map(|(ix, (name, w, h))| {
            let is_now = (w, h) == now;
            let size = bare(("picture-size", ix), name.into(), colors)
                .debug_selector(|| format!("picture-size-{ix}"))
                .tab_index(0)
                .aria_toggled(toggled(is_now))
                .px(px(10.))
                .py_1()
                .rounded_lg()
                .border_1()
                .text_size(px(12.))
                .line_height(px(16.))
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Ask::Size { sides, .. } = &this.ask {
                        put(&sides[0], w.to_string().into(), window, cx);
                        put(&sides[1], h.to_string().into(), window, cx);
                    }
                }));
            match is_now {
                true => size.border_color(primary).bg(primary.opacity(0.1)).text_color(primary),
                false => size.border_color(color(colors.border)).text_color(quiet).hover(move |s| s.bg(lit)),
            }
        });
        let sizes: Vec<_> = sizes.collect();
        let texts = &cx.global::<Environment>().texts;
        let one = |id: &'static str, field| {
            let name = div().h_6().pt(px(5.5)).text_size(px(11.)).line_height(px(16.5)).text_color(quiet).child(texts.get(id));
            div().flex_1().min_w_0().flex().flex_col().child(name).child(Self::boxed(field, colors, window, cx).debug_selector(|| id.to_owned()).h(px(34.)).py(px(5.5)))
        };
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(one("imageInsert.widthPx", &sides[0]))
            .child(div().mt_4().text_size(px(16.)).text_color(quiet).child("×"))
            .child(one("imageInsert.heightPx", &sides[1]));
        div().flex().flex_col().gap_3().child(div().flex().flex_wrap().gap_1p5().children(sizes)).child(row).into_any_element()
    }

    /// The part to keep, over the picture that is in the text.
    fn over_picture(&mut self, colors: &lettera_theme::Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, seen) = self.place.0.upgrade()?.read(cx).selected_picture_place()?;
        let Ask::Cut { cut, area, .. } = &mut self.ask else { return None };
        let now = (at.size.width.as_f32(), at.size.height.as_f32());
        if now != cut.size && now.0 > 0. && now.1 > 0. {
            *area = area.scaled((now.0 / cut.size.0, now.1 / cut.size.1));
            cut.size = now;
        }
        let ((wide, high), area, shown) = (cut.size, *area, cut.shown.clone());
        let shade = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).bg(black().opacity(0.5));
        let below = area.y + area.h;
        let shades = [
            shade(0., 0., wide, area.y),
            shade(0., area.y, area.x, area.h),
            shade(area.x + area.w, area.y, wide - area.x - area.w, area.h),
            shade(0., below, wide, high - below),
        ];
        let start = |this: &mut Self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>| {
            if let Ask::Cut { area, from, .. } = &mut this.ask {
                *from = Some((event.position, *area));
            }
        };
        let inside = div()
            .id("crop")
            .debug_selector(|| "crop".into())
            .absolute()
            .left(px(area.x))
            .top(px(area.y))
            .w(px(area.w))
            .h(px(area.h))
            .border_2()
            .border_color(white().opacity(0.8))
            .cursor_move()
            .on_mouse_down(MouseButton::Left, cx.listener(start))
            .on_drag(Taken { sides: (0, 0) }, |taken, _, _, cx| cx.new(|_| Taken { sides: taken.sides }));
        let handles = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)].into_iter().enumerate().map(|(ix, sides): (_, Sides)| {
            let at = |start: f32, length: f32, side: i8| start + length * f32::from(side + 1) / 2. - HANDLE.0 / 2.;
            let dot = div().size(px(HANDLE.1)).rounded_sm().bg(color(colors.background)).border_1().border_color(color(colors.border));
            let handle = div()
                .id(("crop-handle", ix))
                .debug_selector(|| format!("crop-handle-{ix}"))
                .absolute()
                .left(px(at(area.x, area.w, sides.0)))
                .top(px(at(area.y, area.h, sides.1)))
                .size(px(HANDLE.0))
                .flex()
                .items_center()
                .justify_center()
                .child(dot);
            let handle = match sides {
                (0, _) => handle.cursor_ns_resize(),
                (_, 0) => handle.cursor_ew_resize(),
                (x, y) if x == y => handle.cursor_nwse_resize(),
                _ => handle.cursor_nesw_resize(),
            };
            handle
                .on_mouse_down(MouseButton::Left, cx.listener(start))
                .on_drag(Taken { sides }, |taken, _, _, cx| cx.new(|_| Taken { sides: taken.sides }))
        });
        let handles: Vec<_> = handles.collect();
        let texts = &cx.global::<Environment>().texts;
        let [name, help, yes, no] = ["image.crop.area", "image.crop.help", "image.crop.apply", "image.crop.cancel"].map(|key| texts.get(key));
        let large = |button: gpui::Stateful<gpui::Div>| button.h(px(28.)).px_4().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM);
        let ok = large(action("picture-yes", yes.clone(), Tone::Primary, Size::Medium, colors)).debug_selector(|| "picture-yes".into()).child(yes);
        let ok = match self.working.is_some() {
            true => ok.tab_stop(false).disabled().opacity(0.5).cursor_not_allowed(),
            false => ok.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
        };
        // Over a picture it needs a full background.
        let back = color(colors.secondary);
        let cancel = large(action("picture-no", no.clone(), Tone::Secondary, Size::Medium, colors))
            .debug_selector(|| "picture-no".into())
            .bg(back)
            .text_color(color(colors.secondary_foreground))
            .child(no)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Answer(None))));
        let error = self.error(colors).map(|error| error.px_2().py_1().rounded_lg().bg(color(colors.background)));
        // They can be wider than a small picture.
        let foot = div()
            .absolute()
            .bottom_3()
            .left(px(-ROOM.0))
            .right(px(-ROOM.0))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .children(error)
            .child(div().flex().gap_2().child(ok).child(div().rounded_lg().bg(back).child(cancel)));
        let picture = div()
            .id("picture-cut")
            .debug_selector(|| "picture-cut".into())
            .role(Role::Group)
            .aria_label(name)
            .aria_description(help)
            .track_focus(&self.focus)
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Answer(None))))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            // The text can still go up and down. Who goes elsewhere has changed idea.
            .block_mouse_except_scroll()
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(Answer(None))))
            .absolute()
            .left(at.left() - seen.left())
            .top(at.top() - seen.top())
            .w(px(wide))
            .h(px(high))
            .child(img(shown).w(px(wide)).h(px(high)).rounded_lg())
            .children(shades)
            .child(inside)
            .children(handles)
            .child(foot)
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Taken>, _, cx| {
                let sides = event.drag(cx).sides;
                let Ask::Cut { cut, area, from: Some((start, was)) } = &mut this.ask else { return };
                let gone = event.event.position - *start;
                let gone = (gone.x.as_f32(), gone.y.as_f32());
                *area = if sides == (0, 0) { was.moved(gone, cut.size) } else { was.resized(sides, gone, cut.size) };
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event, window, cx| {
                // Only what the picture itself gets: a button has its own Enter.
                if this.focus.is_focused(window) {
                    this.key(event, cx);
                }
            }));
        let seen_part = div().relative().w(seen.size.width).h(seen.size.height).overflow_hidden().child(picture);
        Some(anchored().position(seen.origin).child(seen_part).into_any_element())
    }

    fn error(&self, colors: &lettera_theme::Palette) -> Option<gpui::Stateful<gpui::Div>> {
        let error = self.error.clone()?;
        Some(div().id("picture-error").role(Role::Alert).spoken().aria_label(error.clone()).text_size(px(12.)).text_color(color(colors.destructive)).child(error))
    }
}

impl Render for PictureDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        if matches!(self.ask, Ask::Cut { .. }) {
            return div().children(self.over_picture(&colors, cx));
        }
        let texts = &cx.global::<Environment>().texts;
        let title = if matches!(self.ask, Ask::Web { .. }) { "imageInsert.urlTitle" } else { "imageInsert.placeholderTitle" };
        let yes = if self.working.is_some() { "imageInsert.downloading" } else { "imageInsert.insert" };
        let (title, yes, no) = (texts.get(title), texts.get(yes), texts.get("common.cancel"));
        let body = match &self.ask {
            Ask::Web { address, keeps, .. } => self.web(address, *keeps, &colors, window, cx),
            Ask::Size { sides, .. } => self.size(sides, &colors, window, cx),
            Ask::Cut { .. } => return div(),
        };
        let error = self.error(&colors);
        // There is nothing to insert yet, or it is coming.
        let is_off = self.working.is_some() || matches!(&self.ask, Ask::Web { address, .. } if address.read(cx).text().trim().is_empty());
        let sized_as = |button: gpui::Stateful<gpui::Div>| button.px_3().text_size(px(12.));
        let wheel = self.working.is_some().then(|| wheel("picture-wheel", 12., color(colors.primary_foreground)));
        let ok = sized_as(action("picture-yes", yes.clone(), Tone::Primary, Size::Medium, &colors)).debug_selector(|| "picture-yes".into()).children(wheel).child(yes);
        let ok = match is_off {
            true => ok.tab_stop(false).disabled().opacity(0.5).cursor_not_allowed(),
            false => ok.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
        };
        let cancel = sized_as(action("picture-no", no.clone(), Tone::Ghost, Size::Medium, &colors)).debug_selector(|| "picture-no".into()).child(no);
        let foot = div().flex().justify_end().gap_2().pt_1().child(cancel.on_click(cx.listener(|_, _, _, cx| cx.emit(Answer(None))))).child(ok);
        let body = div().p_4().flex().flex_col().gap_3().child(body).children(error).child(foot).into_any_element();
        let content = vec![dialog_title(title.clone(), &colors), body];
        let keys: Keys<Self> = (|cx| cx.emit(Answer(None)), Self::step);
        div().absolute().inset_0().child(hung_sheet(("picture-dialog", title, px(440.)), Some(&self.focus), keys, &colors, content, cx))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ALL: Area = Area { x: 0., y: 0., w: 100., h: 80. };
    const ROOM: (f32, f32) = (100., 80.);

    #[test]
    fn the_part_to_keep_stays_in_the_picture() {
        let small = ALL.resized((1, 1), (-40., -30.), ROOM);
        assert_eq!(small, Area { x: 0., y: 0., w: 60., h: 50. });
        assert_eq!(small.moved((500., 10.), ROOM), Area { x: 40., y: 10., w: 60., h: 50. });
        assert_eq!(small.moved((-5., -5.), ROOM), small);
        // Each side goes alone, and not over the other.
        assert_eq!(small.resized((-1, 0), (1000., 1000.), ROOM), Area { x: 40., y: 0., w: 20., h: 50. });
        assert_eq!(small.resized((0, 1), (0., 1000.), ROOM), Area { x: 0., y: 0., w: 60., h: 80. });
        assert_eq!(ALL.resized((1, 1), (-1000., -1000.), ROOM), Area { x: 0., y: 0., w: 20., h: 20. });
        // One that is smaller than that is kept whole.
        let tiny = Area { x: 0., y: 0., w: 5., h: 5. };
        assert_eq!(tiny.resized((1, 1), (-3., 3.), (5., 5.)), tiny);
    }

    #[test]
    fn a_part_is_cut_in_the_points_of_the_picture() {
        let whole = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(1200, 800, |x, _| image::Rgba(if x < 600 { [255, 0, 0, 255] } else { [0, 0, 255, 128] })));
        let mut png = Vec::new();
        whole.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let cut = Cut::read(&png, "foto.di casa", None).unwrap();
        assert_eq!((cut.size, cut.name.as_str(), cut.is_photo), ((600., 400.), "cropped-foto.di casa", false));
        // The right half.
        let area = Area { x: 300., y: 100., w: 300., h: 50. };
        let (format, bytes) = Cut::cut(&cut.whole, cut.size, area, cut.is_photo).unwrap();
        let part = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!((format, part.dimensions(), part.get_pixel(0, 0).0), (ImageFormat::Png, (600, 100), [0, 0, 255, 128]));
        assert!(Cut::read(b"<svg/>", "a", None).is_err());
    }
}
