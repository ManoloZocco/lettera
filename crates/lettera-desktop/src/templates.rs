//! The documents that one can start from.

use gpui::{App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, SharedString, Window, div, prelude::*, px, relative};
use lettera_theme::Palette;

use crate::Environment;
use crate::look::{self, color};
use crate::prose::prose;
use crate::texts::Texts;
use crate::ui::{Keys, LIT, bare, lit, sheet, sheet_title, step_inside};

/// Their names in the texts, and their icons.
const ALL: [(&str, &str); 6] = [
    ("blank", "file-text"),
    ("essay", "book-open"),
    ("blog", "newspaper"),
    ("story", "scroll-text"),
    ("meeting", "presentation"),
    ("research", "graduation-cap"),
];

/// What is written in one of them, in Markdown.
fn content(name: &str, today: &str, texts: &Texts) -> SharedString {
    // The first one has nothing in it, and no text.
    if name == "blank" { SharedString::default() } else { texts.with(&format!("templates.{name}Content"), "date", &texts.date_of(today)) }
}

/// The user chose one, or none.
pub struct Chosen(pub Option<SharedString>);

pub struct Templates {
    focus: FocusHandle,
}

impl EventEmitter<Chosen> for Templates {}

impl Focusable for Templates {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Templates {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self { focus: cx.focus_handle() })
    }
}

fn template(ix: usize, (name, picture): (&'static str, &'static str), colors: &Palette, cx: &Context<Templates>) -> impl IntoElement + use<> {
    let texts = &cx.global::<Environment>().texts;
    let (label, about) = (texts.get(&format!("templates.{name}")), texts.get(&format!("templates.{name}Desc")));
    let (edge, back) = (color(colors.primary.with_alpha(0.3)), color(colors.foreground.with_alpha(0.05)));
    let words = div()
        .flex_1()
        .min_w_0()
        .child(div().truncate().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::MEDIUM).child(label.clone()))
        .child(
            div().mt_0p5().text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)).child(prose(about.clone()).at_most(2)),
        );
    bare(("template", ix), label, colors)
        .debug_selector(|| format!("template-{name}"))
        .aria_description(about)
        .group(LIT)
        .tab_index(0)
        .items_start()
        .justify_start()
        .gap_3()
        .p_3()
        .rounded_xl()
        .border_1()
        .border_color(color(colors.border))
        .hover(move |s| s.border_color(edge).bg(back))
        .child(div().mt_0p5().flex_none().child(lit(picture, 18., colors)))
        .child(words)
        .on_click(cx.listener(move |_, _, _, cx| {
            let text = content(name, &crate::time::today().key(), &cx.global::<Environment>().texts);
            cx.emit(Chosen(Some(text)));
        }))
}

impl Render for Templates {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let title = cx.global::<Environment>().texts.get("templates.title");
        let close: fn(&mut Context<Self>) = |cx| cx.emit(Chosen(None));
        let keys: Keys<Self> = (close, |this, forward, window, cx| {
            step_inside(&this.focus, forward, window, cx);
        });
        let all = ALL.into_iter().enumerate().map(|(ix, of)| template(ix, of, &colors, cx)).collect::<Vec<_>>();
        let body = div().p_4().grid().grid_cols(2).gap_2().line_height(relative(1.5)).children(all).into_any_element();
        let head = sheet_title(title.clone(), close, &colors, cx);
        sheet(("templates", title, px(448.)), Some(&self.focus), keys, &colors, vec![head, body], cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_has_its_text_in_the_language_of_the_app() {
        for (language, title) in [("it", "# Note della riunione — 27 dic 2026"), ("en", "# Meeting Notes — Dec 27, 2026")] {
            let texts = Texts::new(language);
            for (name, _) in ALL {
                let text = content(name, "2026-12-27", &texts);
                assert_eq!(text.is_empty(), name == "blank", "{name}: {text}");
                assert!(!text.contains("{{") && !text.starts_with("templates."), "{name}: {text}");
                assert!(name != "meeting" || text.starts_with(title), "{text}");
            }
        }
    }
}
