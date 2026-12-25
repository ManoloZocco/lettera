//! Opens some files and runs some commands, to look at what the app does without a hand on the keys:
//! `LETTERA_CONFIG=/a/folder cargo run --example show -- lettera::CommandPalette file.md`. What is
//! the name of an action, a text to type after a `=`, a key after a `~`, a click at `^x,y`,
//! or a picture of the window to write after a `@`, is done in order; the rest are files. With pictures
//! the app stays behind the others, and ends after the last one.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use lettera_desktop::{Environment, Start, open_window, prepare};

fn main() {
    let (steps, files): (Vec<_>, Vec<_>) =
        std::env::args().skip(1).partition(|arg| arg.contains("::") || arg.starts_with(['=', '~', '^', '@']));
    gpui_platform::application().with_assets(lettera_desktop::pictures::Addresses(Some(lettera_desktop::the_web()))).run(move |cx| {
        let config = std::env::var_os("LETTERA_CONFIG").expect("LETTERA_CONFIG is a folder to spoil");
        prepare(Environment::load(config.into()), cx);
        open_window(Start::Files(files), cx);
        let pictures = steps.iter().any(|step| step.starts_with('@'));
        if !pictures {
            cx.activate(true);
        }
        cx.spawn(async move |cx| {
            for step in steps {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                // The system does not ask to draw what nobody sees.
                if pictures {
                    cx.update(|cx| {
                        let window = *cx.windows().first().unwrap();
                        window.update(cx, |_, window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                        })
                        .unwrap();
                    });
                }
                cx.update(move |cx| {
                    let window = *cx.windows().first().unwrap();
                    if let Some(file) = step.strip_prefix('@') {
                        let picture = window.update(cx, |_, window, _| window.render_to_image().unwrap());
                        picture.unwrap().save(file).unwrap();
                        return;
                    }
                    if step.starts_with('~') {
                        let key = gpui::Keystroke::parse(String::leak(step)[1..].as_ref()).unwrap();
                        window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx)).unwrap();
                        return;
                    }
                    if let Some((x, y)) = step.strip_prefix('^').and_then(|at| at.split_once(',')) {
                        let position = gpui::point(gpui::px(x.parse().unwrap()), gpui::px(y.parse().unwrap()));
                        let (button, click_count) = (gpui::MouseButton::Left, 1);
                        let down = gpui::MouseDownEvent { position, button, click_count, ..Default::default() };
                        let up = gpui::MouseUpEvent { position, button, click_count, ..Default::default() };
                        window.update(cx, |_, window, cx| window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx)).unwrap();
                        window.update(cx, |_, window, cx| window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx)).unwrap();
                        return;
                    }
                    window.update(cx, |_, window, cx| match step.strip_prefix('=') {
                        Some(text) => for c in text.chars() {
                            window.dispatch_keystroke(gpui::Keystroke { key_char: Some(c.into()), key: c.into(), ..Default::default() }, cx);
                        },
                        None => window.dispatch_action(cx.build_action(&step, None).unwrap(), cx),
                    })
                    .unwrap();
                });
            }
            if pictures {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
