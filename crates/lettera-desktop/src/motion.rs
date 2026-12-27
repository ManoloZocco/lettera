//! How things come and go, with the times of the app of today (`motion.*` in `src/components`). Nothing here
//! moves for who asks the system for less motion: GPUI shows an animation at its end then.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, ElementId, IntoElement, ParentElement as _, SpringAnimation, SpringConfig, Styled, Window, div, ease_in_out, px, relative,
    prelude::FluentBuilder as _,
};

/// How long something takes to come.
#[derive(Clone, Copy)]
pub(crate) enum Pace {
    /// A spring, with its stiffness and its damping.
    Spring(f32, f32),
    /// Some milliseconds.
    Time(u64),
}

/// The spring of what is large: the sidebar, the bars of the statistics.
const CALM: (f32, f32) = (300., 30.);

/// That of a switch.
const QUICK: (f32, f32) = (500., 30.);

/// How long what is gone is still seen.
const GOING: Duration = Duration::from_millis(120);

/// More than what the spring of the sidebar needs to be still.
const SLIDING: Duration = Duration::from_millis(700);

/// A spring that goes to a value, from another one the first time.
fn spring((stiffness, damping): (f32, f32), from: f32, to: f32) -> SpringAnimation<f32> {
    SpringAnimation::new(SpringConfig::new(stiffness, damping, 1.)).to(to).from(from)
}

pub(crate) trait Enters: Styled + IntoElement + Sized + 'static {
    /// Comes out of nothing, from so many points below its place, or above it if they are negative.
    /// It must have no vertical margins of its own.
    fn enters(self, id: impl Into<ElementId>, from: f32, pace: Pace) -> AnyElement {
        let draw = move |part: Self, share: f32| {
            let away = px(from * (1. - share));
            part.opacity(share.clamp(0., 1.)).mt(away).mb(-away)
        };
        match pace {
            Pace::Spring(stiffness, damping) => self.with_spring(id, spring((stiffness, damping), 0., 1.), draw).into_any_element(),
            Pace::Time(time) => self.with_animation(id, Animation::new(Duration::from_millis(time)).with_easing(ease_in_out), draw).into_any_element(),
        }
    }

    /// Grows from nothing to a share of the width of what holds it, and follows it when it changes.
    fn widens(self, id: impl Into<ElementId>, to: f32) -> AnyElement {
        self.with_spring(id, spring(CALM, 0., to), |part, share| part.w(relative(share.max(0.)))).into_any_element()
    }

    /// The same, for the height.
    fn rises(self, id: impl Into<ElementId>, to: f32) -> AnyElement {
        self.with_spring(id, spring(CALM, 0., to), |part, share| part.h(relative(share.max(0.)))).into_any_element()
    }

    /// Is so far from the left when it is on, and goes there from where it was.
    fn slides(self, on: bool, way: f32) -> AnyElement {
        let to = if on { way } else { 0. };
        self.with_spring("knob", spring(QUICK, to, to), |part, at| part.ml(px(at))).into_any_element()
    }
}

impl<E: Styled + IntoElement + 'static> Enters for E {}

/// The panels of a place, and those that are gone from it and are still seen while they fade.
#[derive(Default)]
pub(crate) struct Fading {
    here: Vec<AnyView>,
    gone: Vec<(AnyView, Instant)>,
}

impl Fading {
    /// Takes which panels are there now, and gives all those to show.
    pub fn show(&mut self, here: Vec<AnyView>, window: &Window, cx: &App) -> Vec<AnyElement> {
        let now = cx.background_executor().now();
        let before = std::mem::replace(&mut self.here, here);
        let is_here = |view: &AnyView| self.here.iter().any(|other| other.entity_id() == view.entity_id());
        self.gone.extend(before.into_iter().filter(|view| !is_here(view)).map(|view| (view, now)));
        // A screen reader must not find what is closed.
        if cx.reduce_motion() || window.is_a11y_active() {
            self.gone.clear();
        }
        self.gone.retain(|(_, since)| now.duration_since(*since) < GOING);
        if !self.gone.is_empty() {
            window.request_animation_frame();
        }
        // The same boxes for both: what the elements of a panel know of themselves goes with their place.
        let place = |view: &AnyView| div().absolute().inset_0().child(view.clone());
        let gone = self.gone.iter().map(|(view, since)| {
            let share = now.duration_since(*since).as_secs_f32() / GOING.as_secs_f32();
            place(view).opacity(1. - ease_in_out(share)).into_any_element()
        });
        gone.chain(self.here.iter().map(|view| place(view).into_any_element())).collect()
    }
}

/// The sidebar, that opens and closes.
#[derive(Default)]
pub(crate) struct Slide {
    is_open: Option<bool>,
    since: Option<Instant>,
}

impl Slide {
    /// If it is seen, now that it is open or not: it is for a while also after it was closed.
    pub fn is_seen(&mut self, is_open: bool, window: &Window, cx: &App) -> bool {
        let now = cx.background_executor().now();
        // As the window opens it is already in its place.
        if self.is_open.replace(is_open).is_some_and(|was| was != is_open) && !cx.reduce_motion() {
            self.since = Some(now);
        }
        self.since = self.since.filter(|since| now.duration_since(*since) < SLIDING);
        if self.since.is_some() {
            window.request_animation_frame();
        }
        is_open || self.since.is_some()
    }

    /// Shows as much of it as there is now.
    pub fn show(&self, part: AnyElement, width: f32) -> AnyElement {
        let is_open = self.is_open == Some(true);
        let from = if is_open && self.since.is_some() { 0. } else { 1. };
        let slide = spring(CALM, from, if is_open { 1. } else { 0. });
        let holder = div().flex().flex_none().h_full().child(part);
        // What is on its edge goes out of it, when all of it is there.
        let draw = move |holder: gpui::Div, share: f32| holder.when(share < 0.999, |holder| holder.w(px(width * share.max(0.))).overflow_hidden());
        holder.with_spring("slide", slide, draw).into_any_element()
    }
}
