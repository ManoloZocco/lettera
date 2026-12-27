//! The pages of a manuscript, as they will be on the paper. They follow what the user changes, after a pause.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, FocusHandle, Hsla, KeyDownEvent, Pixels, RenderImage, Role, ScrollStrategy, SharedString, Transformation, UniformListScrollHandle, Window,
    div, hsla, img, percentage, prelude::*, px, uniform_list,
};
use lettera_pdf::{A4, Pages};

use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::Environment;
use crate::icons::sized;
use crate::look::{self, color};

/// How long the pages wait for another change.
const PAUSE: Duration = Duration::from_millis(750);
/// The most and the least that a page is wide on the screen.
const WIDTHS: (Pixels, Pixels) = (px(640.), px(200.));
/// What is between two pages.
const GAP: Pixels = px(12.);
/// The pages that are ready above and below those on the screen.
const NEAR: usize = 2;

/// The text over them: they are white in every theme.
const QUIET: Hsla = hsla(0., 0., 0.32, 1.);

/// What makes the pages, far from the keys: it can take a while.
pub type Make = Box<dyn FnOnce() -> Result<Pages, String> + Send>;
/// Gives what makes the pages of now. `None` if there is nothing to show.
type Source = Rc<dyn Fn(&mut App) -> Option<Make>>;

enum Picture {
    Asked,
    Ready(Arc<RenderImage>),
}

pub struct PagesView {
    source: Source,
    pages: Option<Arc<Pages>>,
    pictures: HashMap<usize, Picture>,
    /// How many times something changed, and if someone is making the pages.
    changes: usize,
    working: bool,
    error: Option<SharedString>,
    /// How wide a page is on the screen.
    width: Pixels,
    /// The page that the keys are at.
    at: usize,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl PagesView {
    pub fn new(source: Source, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for picture in this.pictures.values() {
                if let Picture::Ready(image) = picture {
                    cx.drop_image(image.clone(), None);
                }
            }
        })
        .detach();
        let mut this = Self {
            source,
            pages: None,
            pictures: HashMap::new(),
            changes: 0,
            working: false,
            error: None,
            width: WIDTHS.0,
            at: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
        };
        this.refresh(cx);
        this
    }

    /// Makes the pages as wide as the place they are in.
    pub fn fit(&mut self, room: Pixels, cx: &mut Context<Self>) {
        let width = (room - GAP * 2.).clamp(WIDTHS.1, WIDTHS.0);
        if self.width != width {
            self.width = width;
            self.forget(|_| false, cx);
            cx.notify();
        }
    }

    /// Something changed. The pages are made one time after the other, never two together: a book takes a lot
    /// of memory.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.changes += 1;
        if std::mem::replace(&mut self.working, true) {
            return;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(before) = this.read_with(cx, |this, _| this.changes) else { return };
                cx.background_executor().timer(PAUSE).await;
                let Ok(now) = this.read_with(cx, |this, _| this.changes) else { return };
                if now != before {
                    continue;
                }
                let Ok(source) = this.read_with(cx, |this, _| this.source.clone()) else { return };
                let made = match cx.update(|cx| source(cx)) {
                    Some(make) => cx.background_spawn(async move { make().map(Some) }).await,
                    None => Ok(None),
                };
                let is_over = this.update(cx, |this, cx| {
                    match made {
                        Ok(pages) => (this.pages, this.error) = (pages.map(Arc::new), None),
                        Err(error) => this.error = Some(error.into()),
                    }
                    this.forget(|_| false, cx);
                    this.working = this.changes != now;
                    cx.notify();
                    !this.working
                });
                if is_over.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps only some of the pictures: the others would stay in the memory of the screen.
    fn forget(&mut self, keep: impl Fn(usize) -> bool, cx: &mut Context<Self>) {
        self.pictures.retain(|page, picture| {
            let kept = keep(*page);
            if let (Picture::Ready(image), false) = (picture, kept) {
                cx.drop_image(image.clone(), None);
            }
            kept
        });
    }

    fn picture(&mut self, page: usize, scale: f32, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        match self.pictures.get(&page) {
            Some(Picture::Ready(image)) => return Some(image.clone()),
            Some(Picture::Asked) => return None,
            None => {}
        }
        let pages = self.pages.clone()?;
        self.pictures.insert(page, Picture::Asked);
        let shown = self.width;
        let width = (f32::from(shown) * scale) as u32;
        cx.spawn(async move |this, cx| {
            let of = pages.clone();
            let picture = cx.background_spawn(async move {
                let mut picture = of.picture(page, width)?;
                // The screen wants the blue first.
                picture.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
                let image = image::RgbaImage::from_raw(picture.width, picture.height, picture.pixels)?;
                Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
            });
            let Some(image) = picture.await else { return };
            this.update(cx, |this, cx| {
                // Those of before are not of these pages.
                let is_now = this.width == shown && this.pages.as_ref().is_some_and(|now| Arc::ptr_eq(now, &pages));
                if is_now && let Some(picture) = this.pictures.get_mut(&page) {
                    *picture = Picture::Ready(image);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        None
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.pages.as_ref().map_or(0, |pages| pages.count()).saturating_sub(1);
        self.at = match event.keystroke.key.as_str() {
            "down" | "pagedown" | "space" => (self.at + 1).min(last),
            "up" | "pageup" => self.at.min(last).saturating_sub(1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.scroll.scroll_to_item(self.at, ScrollStrategy::Top);
        cx.stop_propagation();
        cx.notify();
    }

    #[cfg(test)]
    pub fn count(&self) -> Option<usize> {
        self.pages.as_ref().filter(|_| !self.working).map(|pages| pages.count())
    }
}

impl Render for PagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let name = texts.get("compile.previewTitle");
        let count = self.pages.as_ref().map_or(0, |pages| pages.count());
        let status = |said: SharedString| div().id("pages-status").role(Role::Status).spoken().aria_label(said.clone()).absolute().inset_0().flex().flex_col_reverse().items_center().justify_center().gap_3().text_size(px(12.)).text_color(QUIET).child(said);
        let said = match &self.error {
            _ if self.working => {
                let said = texts.get("compile.compiling");
                let turning = Animation::new(Duration::from_secs(1)).repeat();
                let wheel = sized("loader-circle", 32., color(colors.primary)).with_animation("pages-wheel", turning, |wheel, share| wheel.with_transformation(Transformation::rotate(percentage(share))));
                Some(status(said).bg(gpui::white().opacity(0.7)).child(wheel))
            }
            Some(error) => Some(status(error.clone()).p_4()),
            None if count == 0 => Some(status(texts.get("compile.noPreview"))),
            None => None,
        };
        let width = self.width;
        let height = width * (A4.1 / A4.0) as f32;
        let ring = color(colors.primary);
        let rows = uniform_list(
            "pages",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                let near = range.start.saturating_sub(NEAR)..range.end + NEAR;
                this.forget(|page| near.contains(&page), cx);
                let scale = window.scale_factor();
                let page = |page: usize| {
                    let picture = this.picture(page, scale, cx);
                    let sheet = div().w(width).h(height).bg(gpui::white()).shade(Shade::Medium).children(picture.map(|picture| img(picture).size_full()));
                    let number = format!("{} / {count}", page + 1);
                    div().id(("page", page)).role(Role::Image).aria_label(number).w_full().h(height + GAP).flex().justify_center().child(sheet).into_any_element()
                };
                range.map(page).collect::<Vec<AnyElement>>()
            }),
        );
        div()
            .id("manuscript-pages")
            .debug_selector(|| "manuscript-pages".to_owned())
            .role(Role::Group)
            .aria_label(name)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .relative()
            .size_full()
            .bg(gpui::white())
            .border_1()
            .border_color(gpui::white())
            .focus_visible(move |s| s.border_color(ring))
            .pt_3()
            .child(rows.track_scroll(&self.scroll).size_full())
            .children(said)
    }
}
