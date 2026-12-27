//! Opens some files and runs some commands, to look at what the app does without a hand on the keys:
//! `LETTERA_CONFIG=/a/folder cargo run --example show -- lettera::CommandPalette file.md`. What is
//! the name of an action, a text to type after a `=`, a key after a `~`, a click at `^x,y`, one of the right button at `>x,y`, the pointer at `?x,y`,
//! a size of the window as `%900x600`, a picture of it to write after a `@`, a `#` to print how long the frames of half a second take, or a `!` to print what VoiceOver finds, is done
//! in order, in the last window that opened; the rest are files. With pictures the app stays behind the others, and ends after the last one.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use lettera_desktop::{Environment, Start, open_window, prepare};

fn main() {
    let (steps, files): (Vec<_>, Vec<_>) =
        std::env::args().skip(1).partition(|arg| arg.contains("::") || arg.starts_with(['=', '~', '^', '>', '?', '@', '!', '%', '#']));
    gpui_platform::application().with_assets(lettera_desktop::pictures::Addresses(Some(lettera_desktop::the_web()))).run(move |cx| {
        let config = std::env::var_os("LETTERA_CONFIG").expect("LETTERA_CONFIG is a folder to spoil");
        prepare(Environment::load(config.into()), cx);
        open_window(Start::Files(files), cx);
        let pictures = steps.iter().any(|step| step.starts_with('@'));
        if !pictures {
            cx.activate(true);
        }
        // The milliseconds between a step and the next: few of them show what is moving.
        let pace = std::env::var("PASSO").ok().and_then(|pace| pace.parse().ok()).unwrap_or(700);
        cx.spawn(async move |cx| {
            for step in steps {
                cx.background_executor().timer(Duration::from_millis(pace)).await;
                // The system does not ask to draw what nobody sees.
                if pictures {
                    cx.update(|cx| {
                        let window = *cx.windows().last().unwrap();
                        window.update(cx, |_, window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                        })
                        .unwrap();
                    });
                }
                // How long the frames of the next half a second take to be made.
                if step == "#" {
                    let (start, mut times) = (std::time::Instant::now(), Vec::new());
                    while start.elapsed() < Duration::from_millis(500) {
                        let before = std::time::Instant::now();
                        cx.update(|cx| {
                            let window = *cx.windows().last().unwrap();
                            window.update(cx, |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
                        });
                        times.push(before.elapsed().as_secs_f64() * 1000.);
                        cx.background_executor().timer(Duration::from_millis(8)).await;
                    }
                    times.sort_by(f64::total_cmp);
                    println!("{} frames: median {:.1} ms, worst {:.1} ms", times.len(), times[times.len() / 2], times[times.len() - 1]);
                    continue;
                }
                cx.update(move |cx| {
                    let window = *cx.windows().last().unwrap();
                    if let Some(file) = step.strip_prefix('@') {
                        let picture = window.update(cx, |_, window, _| window.render_to_image().unwrap());
                        picture.unwrap().save(file).unwrap();
                        return;
                    }
                    #[cfg(target_os = "macos")]
                    if step == "!" {
                        // Out of here: the system asks the app while it answers.
                        cx.foreground_executor().spawn(async { heard::print() }).detach();
                        return;
                    }
                    if let Some((wide, high)) = step.strip_prefix('%').and_then(|size| size.split_once('x')) {
                        let size = gpui::size(gpui::px(wide.parse().unwrap()), gpui::px(high.parse().unwrap()));
                        window.update(cx, |_, window, _| window.resize(size)).unwrap();
                        return;
                    }
                    if step.starts_with('~') {
                        let key = gpui::Keystroke::parse(String::leak(step)[1..].as_ref()).unwrap();
                        window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx)).unwrap();
                        return;
                    }
                    if let Some((x, y)) = step.strip_prefix(['^', '>', '?']).and_then(|at| at.split_once(',')) {
                        let position = gpui::point(gpui::px(x.parse().unwrap()), gpui::px(y.parse().unwrap()));
                        if step.starts_with('?') {
                            let moved = gpui::MouseMoveEvent { position, ..Default::default() };
                            window.update(cx, |_, window, cx| window.dispatch_event(gpui::PlatformInput::MouseMove(moved), cx)).unwrap();
                            return;
                        }
                        let (button, click_count) = (if step.starts_with('>') { gpui::MouseButton::Right } else { gpui::MouseButton::Left }, 1);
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

/// What macOS gives to VoiceOver, asked from inside: nobody has to allow it.
#[cfg(target_os = "macos")]
mod heard {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, sel};
    use objc2_foundation::{NSArray, NSRange, NSString};

    fn row(node: &AnyObject, depth: usize) {
        // SAFETY: methods of NSAccessibility, that every NSObject here answers to, with their types.
        unsafe {
            let role: Option<Retained<NSString>> = msg_send![node, accessibilityRole];
            let title: Option<Retained<NSString>> = msg_send![node, accessibilityTitle];
            let label: Option<Retained<NSString>> = msg_send![node, accessibilityLabel];
            let value: Option<Retained<AnyObject>> = msg_send![node, accessibilityValue];
            let focused: bool = msg_send![node, isAccessibilityFocused];
            let value = value.map(|value| format!("{value:?}"));
            println!("{:depth$}{role:?} {title:?} {label:?} {value:?}{}", "", if focused { " <- focus" } else { "" });
        }
    }

    fn all(node: &AnyObject, depth: usize) {
        row(node, depth);
        // SAFETY: as above.
        let children: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![node, accessibilityChildren] };
        for child in children.iter().flat_map(|children| children.iter()) {
            all(&child, depth + 2);
        }
    }

    pub fn print() {
        // SAFETY: on the main thread, with a window open.
        unsafe {
            let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
            let windows: Retained<NSArray<AnyObject>> = msg_send![&app, windows];
            for window in windows.iter() {
                let view: Option<Retained<AnyObject>> = msg_send![&window, contentView];
                let Some(view) = view else { continue };
                all(&view, 0);
                // The window asks who has the keyboard, and not the view of the content.
                let first: Option<Retained<AnyObject>> = msg_send![&window, firstResponder];
                let Some(first) = first else { continue };
                let focus: Option<Retained<AnyObject>> = msg_send![&first, accessibilityFocusedUIElement];
                println!("focus:");
                if let Some(focus) = focus {
                    row(&focus, 2);
                    let ask = sel!(accessibilityVisibleCharacterRange);
                    let can: bool = msg_send![&focus, isAccessibilitySelectorAllowed: ask];
                    if can {
                        let seen: NSRange = msg_send![&focus, accessibilityVisibleCharacterRange];
                        let chosen: NSRange = msg_send![&focus, accessibilitySelectedTextRange];
                        println!("  on the screen {seen:?}, selected {chosen:?}");
                    }
                }
            }
        }
    }
}
