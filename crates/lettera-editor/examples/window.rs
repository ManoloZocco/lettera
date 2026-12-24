//! Opens a Markdown file in a window: `cargo run --release --example window -- file.md`.
//!
//! `LETTERA_FONTS` is a folder of fonts. With `LETTERA_MEASURE=scroll` it scrolls by itself for
//! ten seconds, with `LETTERA_MEASURE=type` it writes in the middle of the document, and then it
//! says how long the frames took. With `LETTERA_MEASURE=read` it asks what a screen reader asks,
//! and then scrolls with the accessibility on.
#![allow(clippy::unwrap_used)]

use std::borrow::Cow;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Entity, Focusable, KeyBinding, Keystroke, Resource, Window, WindowBounds,
    WindowOptions, actions, canvas, div, prelude::*, px, size,
};
use lettera_doc::{Bias, Node, Selection, Typing};
use lettera_editor::{EditorView, Style, actions::bind_keys};
use lettera_model::Value;

actions!(window, [Quit]);

/// Asks what a screen reader asks, from inside the program: it needs no permission.
#[cfg(target_os = "macos")]
mod reader {
    use std::time::Instant;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRange, NSRect, NSString};

    fn timed<T>(name: &str, ask: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let answer = ask();
        eprintln!("{name}: {:?}", start.elapsed());
        answer
    }

    /// The first question only turns the accessibility on.
    pub fn focused() -> Option<Retained<AnyObject>> {
        // SAFETY: standard methods of NSApplication, called on the main thread.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let window: *mut AnyObject = msg_send![app, keyWindow];
            let view: *mut AnyObject = msg_send![window, contentView];
            let _: Option<Retained<AnyObject>> =
                msg_send![view, accessibilityHitTest: NSPoint::new(0., 0.)];
            msg_send![view, accessibilityFocusedUIElement]
        }
    }

    pub fn ask() {
        let Some(text) = focused() else {
            eprintln!("nothing has the focus");
            return;
        };
        // SAFETY: the methods of NSAccessibility, with the types that they declare.
        unsafe {
            let role: Option<Retained<NSString>> = msg_send![&*text, accessibilityRole];
            let size: isize = timed("size", || {
                msg_send![&*text, accessibilityNumberOfCharacters]
            });
            eprintln!("{role:?}, {size} characters");
            for part in [0, size / 2, size - 2] {
                let line: isize = timed(
                    "line",
                    || msg_send![&*text, accessibilityLineForIndex: part],
                );
                let range: NSRange = timed(
                    "range",
                    || msg_send![&*text, accessibilityRangeForLine: line],
                );
                let read: Option<Retained<NSString>> = timed(
                    "text",
                    || msg_send![&*text, accessibilityStringForRange: range],
                );
                let read = read.map(|r| r.to_string()).unwrap_or_default();
                let frame: NSRect = msg_send![&*text, accessibilityFrameForRange: range];
                eprintln!(
                    "  {part}: line {line}, {range:?}, {:?}, {frame:?}",
                    read.chars().take(70).collect::<String>()
                );
            }
            let middle = NSRange::new(size as usize / 2, 4);
            let _: () = msg_send![&*text, setAccessibilitySelectedTextRange: middle];
        }
    }

    pub fn selection() {
        let Some(text) = focused() else { return };
        // SAFETY: as above.
        unsafe {
            let range: NSRange = msg_send![&*text, accessibilitySelectedTextRange];
            let read: Option<Retained<NSString>> = msg_send![&*text, accessibilitySelectedText];
            eprintln!("selected {range:?} {read:?}");
        }
    }

    /// What a service does with what is selected: it takes the RTF, and gives it back changed.
    pub fn service() {
        // SAFETY: methods of NSView, NSPasteboard and NSServicesMenuRequestor.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let window: *mut AnyObject = msg_send![app, keyWindow];
            let view: *mut AnyObject = msg_send![window, firstResponder];
            let rtf = NSString::from_str("public.rtf");
            let valid: *mut AnyObject =
                msg_send![view, validRequestorForSendType: &*rtf, returnType: &*rtf];
            let board: Retained<AnyObject> =
                msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let nothing: *const AnyObject = std::ptr::null();
            let sent: bool = timed(
                "to the service",
                || msg_send![view, writeSelectionToPasteboard: &*board, types: nothing],
            );
            let text: Option<Retained<NSString>> = msg_send![&*board, stringForType: &*rtf];
            let changed = text
                .map(|t| t.to_string())
                .unwrap_or_default()
                .replace("o ba", "O {\\b BA}");
            let changed = NSString::from_str(&changed);
            let _: bool = msg_send![&*board, setString: &*changed, forType: &*rtf];
            let back: bool = timed(
                "from the service",
                || msg_send![view, readSelectionFromPasteboard: &*board],
            );
            eprintln!(
                "service: valid {}, sent {sent}, back {back}",
                std::ptr::eq(valid, view)
            );
            let _: () = msg_send![&*board, releaseGlobally];
        }
    }
}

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

    #[cfg(target_os = "macos")]
    fn ask(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let timer = cx.background_executor().clone();
            let wait = |ms| timer.timer(Duration::from_millis(ms));
            wait(1500).await;
            reader::focused();
            wait(1000).await;
            reader::ask();
            wait(1000).await;
            reader::selection();
            reader::service();
            let text = this.update(cx, |this, cx| {
                let editor = this.editor.read(cx).editor();
                let (_, to) = editor.state().selection().range(editor.state().doc());
                editor
                    .state()
                    .doc()
                    .text_between(to.saturating_sub(12), to + 8, "|")
            });
            eprintln!("after the service: {:?}", text.unwrap());
            this.update(cx, |this, cx| {
                this.work.clear();
                this.mode = "scroll".into();
                this.start = Instant::now();
                cx.notify();
            })
            .unwrap();
        })
        .detach();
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
                let folder = std::path::Path::new(&path).parent().unwrap().to_owned();
                view.set_pictures(
                    Rc::new(move |node| match node.attrs().get("src") {
                        Some(Value::String(src)) => Some(Resource::Path(folder.join(src).into())),
                        _ => None,
                    }),
                    cx,
                );
                view.set_language(Some("it".into()), cx);
                view.set_typing(Typing {
                    typography: true,
                    close_brackets: false,
                });
                view
            });
            window.focus(&editor.read(cx).focus_handle(cx), cx);
            #[cfg(target_os = "macos")]
            lettera_editor::macos::install();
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
                #[cfg(target_os = "macos")]
                if this.mode == "read" {
                    this.ask(cx);
                }
                this
            })
        })
        .detach();
        cx.activate(true);
    });
}
