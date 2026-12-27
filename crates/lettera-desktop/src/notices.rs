//! The messages at the bottom of a window, which go away by themselves.

use std::time::Duration;

use gpui::{Hsla, Role, SharedString, Task, black, div, hsla, prelude::*, px, white, Context, Window};
use lettera_theme::Palette;

use crate::motion::{Enters as _, Pace};
use crate::icons::sized;
use crate::shade::{Shade, Shaded};
use crate::ui::{Spoken, bare};
use crate::window::LetteraWindow;

/// What a notice is about: its colours, and its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Plain,
    /// A number that is changing: it goes away at once.
    Brief,
    Good,
    News,
    Careful,
    Bad,
}

impl Mood {
    pub fn of(is_good: bool) -> Self {
        if is_good { Self::Good } else { Self::Bad }
    }

    fn icon(self) -> Option<&'static str> {
        match self {
            Self::Plain | Self::Brief => None,
            Self::Good => Some("notice-good"),
            Self::News => Some("notice-news"),
            Self::Careful => Some("notice-careful"),
            Self::Bad => Some("notice-bad"),
        }
    }

    /// What is behind, the edge and the ink: those of Sonner, that the app of today has.
    fn colors(self, is_dark: bool) -> [Hsla; 3] {
        let all = match (self, is_dark) {
            (Self::Plain | Self::Brief, false) => [(0., 0., 100.), (0., 0., 93.), (0., 0., 9.)],
            (Self::Plain | Self::Brief, true) => [(0., 0., 0.), (0., 0., 20.), (0., 0., 99.)],
            (Self::Good, false) => [(143., 85., 96.), (145., 92., 91.), (140., 100., 27.)],
            (Self::Good, true) => [(150., 100., 6.), (147., 100., 12.), (150., 86., 65.)],
            (Self::News, false) => [(208., 100., 97.), (221., 91., 91.), (210., 92., 45.)],
            (Self::News, true) => [(215., 100., 6.), (223., 100., 12.), (216., 87., 65.)],
            (Self::Careful, false) => [(49., 100., 97.), (49., 91., 91.), (31., 92., 45.)],
            (Self::Careful, true) => [(64., 100., 6.), (60., 100., 12.), (46., 87., 65.)],
            (Self::Bad, false) => [(359., 100., 97.), (359., 100., 94.), (360., 100., 45.)],
            (Self::Bad, true) => [(358., 76., 10.), (357., 89., 16.), (358., 100., 81.)],
        };
        all.map(|(h, s, l)| hsla(h / 360., s / 100., l / 100., 1.))
    }
}

/// What the button of a notice does to its document.
#[derive(Debug, Clone, PartialEq)]
pub enum Remedy {
    /// Takes the file as it is on the disk.
    Reload(String),
    /// Goes on with the text that is here: what is on the disk stays among the versions.
    Keep(String),
    /// Puts a file back where it was.
    Move { from: String, to: String },
    /// Makes a project of the open folder.
    CreateProject,
    /// Writes a copy of a file without its unwanted escapes.
    Repair(String),
}

pub struct Notice {
    pub mood: Mood,
    /// A new notice with the same key takes the place of the old one.
    pub key: String,
    pub text: SharedString,
    pub detail: Option<SharedString>,
    pub button: Option<(SharedString, Remedy)>,
    /// The other choice, before it.
    pub other: Option<(SharedString, Remedy)>,
    /// What takes it away in time.
    pub end: Task<()>,
}

/// How long a notice stays; more, if there is something to decide.
pub fn duration(mood: Mood, has_button: bool) -> Duration {
    Duration::from_millis(match mood {
        _ if has_button => 20_000,
        Mood::Brief => 1500,
        _ => 6000,
    })
}

/// How wide they are, and how far from each other and from the bottom of the window.
const WIDTH: f32 = 356.;
const APART: f32 = 14.;
const BELOW: f32 = 32.;
/// How many are in sight when they are one behind the other.
const IN_SIGHT: usize = 3;

impl LetteraWindow {
    /// The last one is in front, and of those behind only the edge is seen until the mouse is there.
    pub(crate) fn notices(&self, is_dark: bool, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let last = self.notices.len().checked_sub(1)?;
        // Who does not use the mouse has them all at hand.
        let is_open = self.holds_notices || window.is_a11y_active();
        let whole = if is_open { 0 } else { last };
        let behind = self.notices[..whole].iter().rev().take(IN_SIGHT - 1).enumerate().map(|(ix, notice)| {
            let [back, edge, _] = notice.mood.colors(is_dark);
            let step = ix as f32 + 1.;
            let side = px(WIDTH * 0.025 * step);
            div().absolute().top(px(-APART * step)).bottom(px(APART * step)).left(side).right(side).rounded_lg().bg(back).border_1().border_color(edge).shade(Shade::Medium)
        });
        let behind: Vec<_> = behind.collect();
        let shown: Vec<_> = (whole..=last).map(|ix| self.notice(ix, is_dark, colors, cx)).collect();
        let pile = div()
            .id("notices")
            .debug_selector(|| "notices".into())
            .relative()
            .w(px(WIDTH))
            .max_w(gpui::relative(0.94))
            .flex()
            .flex_col()
            .gap(px(APART))
            .occlude()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hold_notices(*over, cx)))
            .children(behind.into_iter().rev())
            .children(shown);
        Some(div().absolute().bottom(px(BELOW)).left_0().right_0().flex().justify_center().child(pile))
    }

    fn notice(&self, ix: usize, is_dark: bool, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let notice = &self.notices[ix];
        let [back, edge, ink] = notice.mood.colors(is_dark);
        let key = notice.key.clone();
        let button = |id: &'static str, (label, remedy): (SharedString, Remedy), (back, ink): (Hsla, Hsla)| {
            let key = notice.key.clone();
            bare((id, ix), label.clone(), colors)
                .tab_index(0)
                .flex_none()
                .px_2()
                .rounded_sm()
                .bg(back)
                .text_size(px(12.))
                .text_color(ink)
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.remedy(&key, &remedy, window, cx)))
        };
        let (full, faint) = if is_dark {
            ((hsla(0., 0., 0.99, 1.), black()), (white().opacity(0.3), ink))
        } else {
            ((hsla(0., 0., 0.09, 1.), white()), (black().opacity(0.08), ink))
        };
        let other = notice.other.clone().map(|other| button("remedy-other", other, faint));
        let button = notice.button.clone().map(|it| button("remedy", it, full));
        let close = bare(("dismiss", ix), self.texts(cx).get("common.close"), colors)
            .tab_index(0)
            .absolute()
            .top(px(-9.))
            .left(px(-9.))
            .child(div().size(px(20.)).flex().items_center().justify_center().rounded_full().bg(back).border_1().border_color(edge).child(sized("x", 12., ink)))
            .on_click(cx.listener(move |this, _, _, cx| this.dismiss(&key, cx)));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .child(div().font_weight(gpui::FontWeight::MEDIUM).child(notice.text.clone()))
            .children(notice.detail.clone().map(|detail| div().line_height(px(18.2)).child(detail)));
        div()
            .id(("notice", ix))
            .role(Role::Alert)
            .spoken()
            .aria_label(notice.text.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(6.))
            .p_4()
            .rounded_lg()
            .shade(Shade::Medium)
            .bg(back)
            .border_1()
            .border_color(edge)
            .text_size(px(13.))
            .line_height(px(19.5))
            .text_color(ink)
            .children(notice.mood.icon().map(|icon| div().ml(px(-4.)).mr_1().child(sized(icon, 20., ink))))
            .child(words)
            .children(other)
            .children(button)
            .child(close)
            .enters(gpui::ElementId::Name(notice.key.clone().into()), 40., Pace::Time(400))
    }
}

#[cfg(test)]
mod tests {
    use super::Mood;

    #[test]
    fn the_colors_follow_the_theme() {
        for mood in [Mood::Plain, Mood::Brief, Mood::Good, Mood::News, Mood::Careful, Mood::Bad] {
            let ([light, _, dark_ink], [dark, _, light_ink]) = (mood.colors(false), mood.colors(true));
            assert!(light.l > 0.9 && dark_ink.l < 0.5, "{mood:?}");
            assert!(dark.l < 0.15 && light_ink.l > 0.6, "{mood:?}");
            assert_eq!(mood.icon().is_none(), matches!(mood, Mood::Plain | Mood::Brief));
        }
    }
}
