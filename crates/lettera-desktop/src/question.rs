//! The questions with three answers: do it, the other way, cancel.

use futures::channel::oneshot;
use gpui::{App, PromptButton, PromptLevel, SharedString, Window};

/// Asks, and gives the index of the answer. On a Mac GPUI gives the focus to the second one, for Space to press it: here
/// that one throws something away, so it goes to Cancel, as in today's app.
pub(crate) fn ask([yes, other, cancel]: [SharedString; 3], message: &str, window: &mut Window, cx: &mut App) -> oneshot::Receiver<usize> {
    let buttons = [PromptButton::ok(yes), PromptButton::new(other), PromptButton::cancel(cancel)];
    let answer = window.prompt(PromptLevel::Warning, message, None, &buttons, cx);
    #[cfg(all(target_os = "macos", not(test)))]
    macos::focus_cancel(window, cx);
    answer
}

#[cfg(all(target_os = "macos", not(test)))]
mod macos {
    use std::time::Duration;

    use gpui::{App, Window};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSArray, NSString};

    /// The question is on the window a moment after it is asked: how often it is looked for, and how many times.
    const PAUSE: Duration = Duration::from_millis(10);
    const TIMES: usize = 100;

    pub fn focus_cancel(window: &Window, cx: &App) {
        let Some(window) = crate::print::window(window) else { return };
        cx.spawn(async move |cx| {
            for _ in 0..TIMES {
                if is_moved(&window) {
                    return;
                }
                cx.background_executor().timer(PAUSE).await;
            }
            crate::report::complain!("the focus of a question is not on Cancel");
        })
        .detach();
    }

    /// Moves the focus in the question that a window shows. False if there is none yet.
    fn is_moved(window: &AnyObject) -> bool {
        // SAFETY: methods of NSWindow, with the types that they declare, on the main thread, where the tasks of the
        // windows are.
        unsafe {
            let sheet: Option<Retained<AnyObject>> = msg_send![window, attachedSheet];
            let Some(sheet) = sheet else { return false };
            let content: Option<Retained<AnyObject>> = msg_send![&*sheet, contentView];
            let Some(button) = content.and_then(|content| cancel_in(&content)) else { return false };
            let _: () = msg_send![&*sheet, setInitialFirstResponder: &*button];
            let is_done: Bool = msg_send![&*sheet, makeFirstResponder: &*button];
            is_done.as_bool()
        }
    }

    /// The button that Escape presses.
    fn cancel_in(view: &AnyObject) -> Option<Retained<AnyObject>> {
        // SAFETY: methods of NSView, and one of NSButton only for who has it, with the types that they declare.
        unsafe {
            let views: Retained<NSArray<AnyObject>> = msg_send![view, subviews];
            views.iter().find_map(|view| {
                let has_key: Bool = msg_send![&*view, respondsToSelector: sel!(keyEquivalent)];
                if has_key.as_bool() {
                    let key: Retained<NSString> = msg_send![&*view, keyEquivalent];
                    if key.to_string() == "\u{1b}" {
                        return Some(view);
                    }
                }
                cancel_in(&view)
            })
        }
    }
}
