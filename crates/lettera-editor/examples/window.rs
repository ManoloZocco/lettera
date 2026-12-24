//! Opens a Markdown file in a window: `cargo run --release --example window -- file.md`.
//!
//! `LETTERA_FONTS` is a folder of fonts. With `LETTERA_MEASURE=scroll` it scrolls by itself for
//! ten seconds, with `LETTERA_MEASURE=type` it writes in the middle of the document, and then it
//! says how long the frames took.
#![allow(clippy::unwrap_used)]

use std::borrow::Cow;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Entity, Focusable, KeyBinding, Keystroke, Window, WindowBounds,
    WindowOptions, actions, canvas, div, prelude::*, px, size,
};
use lettera_doc::{Bias, Node, Selection, Typing};
use lettera_editor::{EditorView, Style, actions::bind_keys};

actions!(window, [Quit]);

/// The editor, with a clock around each frame.
struct Measured {
    editor: Entity<EditorView>,
    mode: String,
    start: Instant,
    last: Option<Instant>,
    /// From a frame to the next, and the work of each one.
    gaps: Vec<Duration>,
    work: Vec<Duration>,
}

fn report(name: &str, times: &mut [Duration]) {
    times.sort();
    let at = |part: f64| {
        times
            .get(((times.len() as f64 - 1.) * part) as usize)
            .copied()
            .unwrap_or_default()
    };
    let late = times
        .iter()
        .filter(|t| **t > Duration::from_millis(25))
        .count();
    eprintln!(
        "{name}: {} times, half within {:?}, 95% within {:?}, all within {:?}, {late} over 25 ms",
        times.len(),
        at(0.5),
        at(0.95),
        at(1.)
    );
}

impl Measured {
    fn finish(&mut self, cx: &mut Context<Self>) {
        report("between frames", &mut self.gaps);
        report("work in a frame", &mut self.work);
        cx.quit();
    }

    fn type_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.clone();
        cx.spawn_in(window, async move |this, cx| {
            let timer = cx.background_executor().clone();
            let wait = |ms| timer.timer(Duration::from_millis(ms));
            wait(1500).await;
            editor
                .update_in(cx, |editor, window, cx| {
                    let doc = editor.editor().state().doc();
                    let middle = doc.resolve(doc.content().size() / 2).unwrap();
                    editor.select(Selection::near(&middle, Bias::After), window, cx);
                })
                .unwrap();
            wait(500).await;
            this.update(cx, |this, _| this.work.clear()).unwrap();
            for ix in 0..200 {
                let key = ["a", "e", "space", "i", "o"][ix % 5];
                let key = Keystroke::parse(key).unwrap();
                cx.update(|window, cx| window.dispatch_keystroke(key.with_simulated_ime(), cx))
                    .unwrap();
                wait(40).await;
            }
            this.update(cx, |this, cx| this.finish(cx)).unwrap();
        })
        .detach();
    }
}

impl Render for Measured {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.mode == "scroll" && self.start.elapsed() > Duration::from_secs(2) {
            if let Some(last) = self.last.replace(now) {
                let gap = now - last;
                self.gaps.push(gap);
                self.editor
                    .update(cx, |e, cx| e.scroll_by(px(3000. * gap.as_secs_f32()), cx));
            }
            if self.start.elapsed() > Duration::from_secs(12) {
                self.finish(cx);
            }
        }
        if self.mode == "scroll" {
            window.request_animation_frame();
        }
        let this = cx.entity();
        div().size_full().child(self.editor.clone()).child(
            canvas(
                |_, _, _| (),
                move |_, (), _, cx| this.update(cx, |this, _| this.work.push(now.elapsed())),
            )
            .absolute()
            .size_0(),
        )
    }
}

fn main() {
    let start = Instant::now();
    let path = std::env::args()
        .nth(1)
        .expect("the path of a Markdown file");
    let fonts = std::env::var("LETTERA_FONTS").unwrap_or_default();
    let height = std::env::var("LETTERA_HEIGHT").map_or(800., |h| h.parse().unwrap());
    let source = std::fs::read_to_string(&path).unwrap();
    let doc = Node::from_model(&lettera_formats::markdown::read(&source, None).unwrap()).unwrap();
    eprintln!(
        "read in {:?}, {} blocks",
        start.elapsed(),
        doc.child_count()
    );
    gpui_platform::application().run(move |cx: &mut App| {
        let files = std::fs::read_dir(fonts).into_iter().flatten().flatten();
        let fonts = files
            .filter_map(|f| std::fs::read(f.path()).ok())
            .map(Cow::Owned)
            .collect();
        cx.text_system().add_fonts(fonts).unwrap();
        bind_keys(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let bounds = Bounds::centered(None, size(px(1000.), px(height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let editor = cx.new(|cx| {
                let mut view = EditorView::new(doc, Style::default(), window, cx);
                view.set_typing(Typing {
                    typography: true,
                    close_brackets: false,
                });
                view
            });
            window.focus(&editor.read(cx).focus_handle(cx), cx);
            window.on_next_frame(move |_, _| eprintln!("first frame after {:?}", start.elapsed()));
            cx.new(|cx| {
                let mut this = Measured {
                    editor,
                    mode: std::env::var("LETTERA_MEASURE").unwrap_or_default(),
                    start: Instant::now(),
                    last: None,
                    gaps: Vec::new(),
                    work: Vec::new(),
                };
                if this.mode == "type" {
                    this.type_text(window, cx);
                }
                this
            })
        })
        .detach();
        cx.activate(true);
    });
}
