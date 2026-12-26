//! What macOS asks to a view of text, and GPUI does not answer: the services (the menu Services, the
//! panel of the Writing Tools), the texts with a format on the clipboard and which element has the
//! focus.
//!
//! The view of GPUI is an Objective-C class: the methods are added to it, and those of
//! `NSServicesMenuRequestor` speak with the editor that had the focus last.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::ops::Range;

use gpui::{App, AsyncWindowContext, Context, WeakEntity, Window};
use objc2::ffi::{class_addMethod, class_replaceMethod};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSArray, NSRange, NSString, ns_string};

use crate::EditorView;
use crate::clipboard::Rich;

const PLAIN: &str = "public.utf8-plain-text";
const RTF: &str = "public.rtf";
const HTML: &str = "public.html";
/// The names of before, that some services still use.
const OLD_PLAIN: &str = "NSStringPboardType";
const OLD_RTF: &str = "NeXT Rich Text Format v1.0 pasteboard type";

thread_local! {
    static EDITOR: RefCell<Option<(WeakEntity<EditorView>, AsyncWindowContext)>> = const { RefCell::new(None) };
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
    static VISIBLE: RefCell<HashMap<String, Range<usize>>> = RefCell::default();
    /// What AccessKit answered to `isAccessibilitySelectorAllowed:`.
    static ALLOWED: Cell<Option<Imp>> = const { Cell::new(None) };
    /// What AccessKit answered to `accessibilityRole`.
    static ROLE: Cell<Option<Imp>> = const { Cell::new(None) };
}

/// The services ask the editor that has the focus.
pub(crate) fn set_editor(editor: WeakEntity<EditorView>, window: &Window, cx: &App) {
    EDITOR.set(Some((editor, window.to_async(cx))));
}

/// Nothing if there is no editor, or if it is busy.
fn with_editor<R>(
    f: impl FnOnce(&mut EditorView, &mut Window, &mut Context<EditorView>) -> R,
) -> Option<R> {
    let (editor, mut cx) = EDITOR.with_borrow(|editor| editor.clone())?;
    let done = cx.update(|window, cx| editor.update(cx, |editor, cx| f(editor, window, cx)));
    done.ok()?.ok()
}

fn is_text(kind: Option<&NSString>) -> bool {
    kind.is_none_or(|kind| [PLAIN, RTF, OLD_PLAIN, OLD_RTF].contains(&kind.to_string().as_str()))
}

extern "C-unwind" fn valid_requestor(
    this: &AnyObject,
    _: Sel,
    send: Option<&NSString>,
    back: Option<&NSString>,
) -> *const AnyObject {
    let something = send.is_some() || back.is_some();
    let selected =
        send.is_none() || with_editor(|editor, _, _| editor.has_selection()).unwrap_or(false);
    if something && is_text(send) && is_text(back) && selected {
        return this;
    }
    // SAFETY: the superclass NSView answers to this method, with the same types.
    unsafe {
        let next: *mut AnyObject = msg_send![this, nextResponder];
        if next.is_null() {
            return std::ptr::null();
        }
        msg_send![next, validRequestorForSendType: send, returnType: back]
    }
}

extern "C-unwind" fn write_selection(
    _: &AnyObject,
    _: Sel,
    board: &AnyObject,
    _: *const AnyObject,
) -> Bool {
    let Some(Some(rich)) = with_editor(|editor, _, _| editor.selected_rich()) else {
        return Bool::NO;
    };
    write(board, &rich, true);
    Bool::YES
}

extern "C-unwind" fn read_selection(_: &AnyObject, _: Sel, board: &AnyObject) -> Bool {
    let Some(rich) = read(board) else {
        return Bool::NO;
    };
    let done = with_editor(|editor, window, cx| {
        editor.paste_rich(&rich, crate::view::Origin::Service, window, cx)
    });
    Bool::new(done.unwrap_or(false))
}

/// What has the keyboard, for a screen reader. macOS asks the view that takes the keys, but AccessKit
/// answers from the one around it: without this VoiceOver knows only the window, and reads its first
/// button instead of the text.
extern "C-unwind" fn focused_element(this: &AnyObject, _: Sel) -> *mut AnyObject {
    // SAFETY: methods of NSView and NSWindow, on the main thread, with the types that they declare.
    unsafe {
        let window: *mut AnyObject = msg_send![this, window];
        if window.is_null() {
            return window;
        }
        let around: *mut AnyObject = msg_send![window, contentView];
        if around.is_null() || std::ptr::eq(around, this) {
            return window;
        }
        let focused: *mut AnyObject = msg_send![around, accessibilityFocusedUIElement];
        teach_the_nodes();
        if focused.is_null() { window } else { focused }
    }
}

/// The part of the text of an editor that is on the screen, in units of UTF-16.
pub(crate) fn set_visible(id: &str, text: Range<usize>) {
    VISIBLE.with_borrow_mut(|visible| match visible.get_mut(id) {
        Some(known) => *known = text,
        None => {
            visible.insert(id.to_owned(), text);
        }
    });
}

/// VoiceOver goes into a text only at the cursor if it is in the part that is on the screen, and
/// AccessKit does not say which it is: without it, it reads from the top of the document.
extern "C-unwind" fn visible_range(this: &AnyObject, _: Sel) -> NSRange {
    // SAFETY: methods of NSAccessibilityElement, with the types that they declare.
    let (id, all): (Option<Retained<NSString>>, isize) = unsafe {
        (
            msg_send![this, accessibilityIdentifier],
            msg_send![this, accessibilityNumberOfCharacters],
        )
    };
    let all = usize::try_from(all).unwrap_or(0);
    let known = id.and_then(|id| VISIBLE.with_borrow(|v| v.get(&id.to_string()).cloned()));
    let range = known.unwrap_or(0..all);
    let (start, end) = (range.start.min(all), range.end.min(all));
    NSRange::new(start, end - start)
}

extern "C-unwind" fn is_allowed(this: &AnyObject, name: Sel, selector: Sel) -> Bool {
    // What has a text has also a part of it on the screen.
    let selector = if selector == sel!(accessibilityVisibleCharacterRange) {
        sel!(accessibilityNumberOfCharacters)
    } else {
        selector
    };
    let Some(before) = ALLOWED.get() else {
        return Bool::NO;
    };
    // SAFETY: it is the method that this one took the place of, with the same types.
    unsafe {
        let before: extern "C-unwind" fn(&AnyObject, Sel, Sel) -> Bool =
            std::mem::transmute(before);
        before(this, name, selector)
    }
}

/// AccessKit calls a title "Heading", that macOS does not know: VoiceOver reads the word as it is, and
/// does not count it among the titles.
extern "C-unwind" fn role(this: &AnyObject, name: Sel) -> *const NSString {
    let Some(before) = ROLE.get() else {
        return std::ptr::null();
    };
    // SAFETY: it is the method that this one took the place of, with the same types.
    unsafe {
        let before: extern "C-unwind" fn(&AnyObject, Sel) -> *const NSString =
            std::mem::transmute(before);
        let role = before(this, name);
        let is_title = role
            .as_ref()
            .is_some_and(|role| role == ns_string!("Heading"));
        if is_title {
            ns_string!("AXHeading")
        } else {
            role
        }
    }
}

/// Adds to the elements of AccessKit what they do not answer. Their class is there only after the
/// first of them.
fn teach_the_nodes() {
    if ALLOWED.get().is_some() {
        return;
    }
    let Some(node) = AnyClass::get(c"AccessKitNode") else {
        return;
    };
    let node = std::ptr::from_ref(node).cast_mut();
    // SAFETY: the signatures are those of `NSAccessibility`, and the types say the same to the runtime.
    unsafe {
        let visible: Imp = std::mem::transmute::<
            extern "C-unwind" fn(&'static AnyObject, Sel) -> NSRange,
            Imp,
        >(visible_range);
        class_addMethod(
            node,
            sel!(accessibilityVisibleCharacterRange),
            visible,
            c"{_NSRange=QQ}@:".as_ptr(),
        );
        let allowed: Imp = std::mem::transmute::<
            extern "C-unwind" fn(&'static AnyObject, Sel, Sel) -> Bool,
            Imp,
        >(is_allowed);
        let title: Imp = std::mem::transmute::<
            extern "C-unwind" fn(&'static AnyObject, Sel) -> *const NSString,
            Imp,
        >(role);
        ROLE.set(class_replaceMethod(
            node,
            sel!(accessibilityRole),
            title,
            c"@@:".as_ptr(),
        ));
        let name = sel!(isAccessibilitySelectorAllowed:);
        ALLOWED.set(class_replaceMethod(node, name, allowed, c"B@::".as_ptr()));
    }
}

/// After a frame for a screen reader: before it asks what the elements can answer.
pub(crate) fn teach(window: &Window) {
    if ALLOWED.get().is_none() {
        ask_focus(window);
    }
}

/// Asking for the focus makes the elements.
fn ask_focus(window: &Window) {
    if let Some(view) = view_of(window) {
        // SAFETY: a method of the view, on the main thread.
        let _: *mut AnyObject = unsafe { msg_send![&view, accessibilityFocusedUIElement] };
    }
}

fn view_of(window: &Window) -> Option<Retained<AnyObject>> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        // SAFETY: the view of the window, that is there as long as the window.
        raw_window_handle::RawWindowHandle::AppKit(handle) => unsafe {
            Retained::retain(handle.ns_view.cast::<AnyObject>().as_ptr())
        },
        _ => None,
    }
}

/// To be called when a window opens. The window gets the keys before GPUI is ready to tell it to a
/// screen reader, that then finds no focus: VoiceOver goes to the first button, and gives it the keys.
/// So it is told again.
pub fn tell_focus(window: &Window, cx: &App) {
    // SAFETY: a class method and a property that is a BOOL, on the main thread.
    let is_on: Bool = unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![workspace, isVoiceOverEnabled]
    };
    if is_on.as_bool() {
        // GPUI makes the elements only after somebody asked: they are there from the first frame.
        ask_focus(window);
    }
    let Some(view) = view_of(window) else {
        return;
    };
    // GPUI can draw when it is told, so not while it is opening the window.
    cx.spawn(async move |_| {
        // SAFETY: methods of NSView, NSWindow and its delegate, on the main thread.
        unsafe {
            let window: *mut AnyObject = msg_send![&view, window];
            if window.is_null() {
                return;
            }
            let is_key: Bool = msg_send![window, isKeyWindow];
            let delegate: *mut AnyObject = msg_send![window, delegate];
            if is_key.as_bool() && !delegate.is_null() {
                let nothing = std::ptr::null::<AnyObject>();
                let _: () = msg_send![delegate, windowDidBecomeKey: nothing];
            }
        }
    })
    .detach();
}

fn write(board: &AnyObject, rich: &Rich, clear: bool) {
    let mut texts = Vec::new();
    if clear {
        texts.push((PLAIN, rich.text.clone()));
    }
    // The RTF that we write is ASCII. The HTML is not, and who reads it has to be told.
    texts.extend(rich.rtf.clone().map(|rtf| (RTF, rtf)));
    let html = rich.html.as_deref();
    texts.extend(html.map(|html| (HTML, format!("<meta charset=\"utf-8\">{html}"))));
    let types: Vec<_> = texts
        .iter()
        .map(|(kind, _)| NSString::from_str(kind))
        .collect();
    let types = NSArray::from_retained_slice(&types);
    // SAFETY: methods of NSPasteboard, with the types that they declare.
    unsafe {
        let nobody = std::ptr::null::<AnyObject>();
        let _: isize = if clear {
            msg_send![board, declareTypes: &*types, owner: nobody]
        } else {
            msg_send![board, addTypes: &*types, owner: nobody]
        };
        for (kind, text) in &texts {
            let (kind, text) = (NSString::from_str(kind), NSString::from_str(text));
            let _: Bool = msg_send![board, setString: &*text, forType: &*kind];
        }
    }
}

fn read(board: &AnyObject) -> Option<Rich> {
    let get = |kind: &str| -> Option<String> {
        // SAFETY: a method of NSPasteboard, with the types that it declares.
        let text: Option<Retained<NSString>> =
            unsafe { msg_send![board, stringForType: &*NSString::from_str(kind)] };
        text.map(|text| text.to_string())
    };
    let (text, rtf, html) = (
        get(PLAIN).or(get(OLD_PLAIN)),
        get(RTF).or(get(OLD_RTF)),
        get(HTML),
    );
    (text.is_some() || rtf.is_some() || html.is_some()).then(|| Rich {
        text: text.unwrap_or_default(),
        rtf,
        html,
    })
}

fn general() -> Retained<AnyObject> {
    // SAFETY: a class method that takes nothing and always answers.
    unsafe { msg_send![class!(NSPasteboard), generalPasteboard] }
}

/// Adds the format to the text that was just copied. Only in a real application: the tests have a
/// clipboard of their own.
pub(crate) fn add_to_clipboard(rich: &Rich) {
    if INSTALLED.get() {
        write(&general(), rich, false);
    }
}

/// What is on the clipboard with its format, if it is not only text.
pub(crate) fn clipboard() -> Option<Rich> {
    let rich = INSTALLED.get().then(|| read(&general()))??;
    (rich.rtf.is_some() || rich.html.is_some()).then_some(rich)
}

/// Turns on the services, the texts with a format on the clipboard and what a screen reader asks about
/// the focus. To be called once, on the main thread, after the first window is open. False if the view of GPUI is not there.
pub fn install() -> bool {
    let Some(view) = AnyClass::get(c"GPUIView") else {
        return false;
    };
    let view = std::ptr::from_ref(view).cast_mut();
    // SAFETY: the signatures are those of `NSServicesMenuRequestor` and `NSAccessibility`, and `types` says the same to
    // the runtime. Adding a method to a class that has it already does nothing.
    unsafe {
        let add = |name: Sel, method: Imp, types: &CStr| {
            class_addMethod(view, name, method, types.as_ptr());
        };
        add(
            sel!(validRequestorForSendType:returnType:),
            std::mem::transmute::<
                extern "C-unwind" fn(
                    &'static AnyObject,
                    Sel,
                    Option<&'static NSString>,
                    Option<&'static NSString>,
                ) -> *const AnyObject,
                Imp,
            >(valid_requestor),
            c"@@:@@",
        );
        add(
            sel!(writeSelectionToPasteboard:types:),
            std::mem::transmute::<
                extern "C-unwind" fn(
                    &'static AnyObject,
                    Sel,
                    &'static AnyObject,
                    *const AnyObject,
                ) -> Bool,
                Imp,
            >(write_selection),
            c"B@:@@",
        );
        add(
            sel!(readSelectionFromPasteboard:),
            std::mem::transmute::<
                extern "C-unwind" fn(&'static AnyObject, Sel, &'static AnyObject) -> Bool,
                Imp,
            >(read_selection),
            c"B@:@",
        );
        add(
            sel!(accessibilityFocusedUIElement),
            std::mem::transmute::<
                extern "C-unwind" fn(&'static AnyObject, Sel) -> *mut AnyObject,
                Imp,
            >(focused_element),
            c"@@:",
        );
        let types: Vec<_> = [RTF, PLAIN].map(NSString::from_str).into();
        let types = NSArray::from_retained_slice(&types);
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, registerServicesMenuSendTypes: &*types, returnTypes: &*types];
    }
    INSTALLED.set(true);
    true
}

/// If this Mac has the Writing Tools of the system, that came with macOS 15.2.
pub fn has_writing_tools() -> bool {
    let Some(tools) = AnyClass::get(c"NSWritingToolsCoordinator") else {
        return false;
    };
    // SAFETY: a class property that is a BOOL. It is asked first if this system has it.
    unsafe {
        let known: Bool = msg_send![tools, respondsToSelector: sel!(isWritingToolsAvailable)];
        known.as_bool() && msg_send![tools, isWritingToolsAvailable]
    }
}

/// Opens the panel of the Writing Tools on what is selected, as the menu Edit does.
pub fn show_writing_tools() {
    // SAFETY: an action of NSResponder; if nobody answers to it, nothing happens.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let nobody = std::ptr::null::<AnyObject>();
        let _: Bool = msg_send![app, sendAction: sel!(showWritingTools:), to: nobody, from: nobody];
    }
}

/// The place on the keyboard of the key that is being answered, whatever is written on it.
pub fn key_code() -> Option<u16> {
    /// `NSEventTypeKeyDown`, `NSEventTypeKeyUp` and `NSEventTypeFlagsChanged`.
    const KEYS: std::ops::RangeInclusive<usize> = 10..=12;
    // SAFETY: GPUI answers the events in the main thread; the application may have none now, and only
    // an event of the keyboard has a key.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let event: *mut AnyObject = msg_send![app, currentEvent];
        if event.is_null() {
            return None;
        }
        let kind: usize = msg_send![event, type];
        KEYS.contains(&kind).then(|| msg_send![event, keyCode])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The tests open no window, so nothing else loads it.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    /// On a clipboard of its own, not on that of who runs the tests.
    #[test]
    fn a_text_goes_out_with_its_formats() {
        // SAFETY: a class method that takes nothing and always answers.
        let board: Retained<AnyObject> =
            unsafe { msg_send![class!(NSPasteboard), pasteboardWithUniqueName] };
        let rich = Rich {
            text: "è".into(),
            rtf: Some("{\\rtf1 a}".into()),
            html: Some("<b>è 😀</b>".into()),
        };
        write(&board, &rich, true);
        let back = read(&board).map(|back| (back.text, back.rtf, back.html));
        let html = "<meta charset=\"utf-8\"><b>è 😀</b>".to_owned();
        assert_eq!(back, Some((rich.text, rich.rtf, Some(html))));
        // SAFETY: a method of NSPasteboard that takes nothing.
        let _: () = unsafe { msg_send![&board, releaseGlobally] };
    }
}
