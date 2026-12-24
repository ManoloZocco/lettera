//! What macOS asks to a view of text, and GPUI does not answer: the services (the menu Services, the
//! panel of the Writing Tools) and the texts with a format on the clipboard.
//!
//! The view of GPUI is an Objective-C class: the methods of `NSServicesMenuRequestor` are added to
//! it, and they speak with the editor that had the focus last.

use std::cell::{Cell, RefCell};
use std::ffi::CStr;

use gpui::{App, AsyncWindowContext, Context, WeakEntity, Window};
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSArray, NSString};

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

fn write(board: &AnyObject, rich: &Rich, clear: bool) {
    let types: Vec<_> = [PLAIN, RTF].map(NSString::from_str).into();
    let types = NSArray::from_retained_slice(&types[usize::from(!clear)..]);
    // SAFETY: methods of NSPasteboard, with the types that they declare.
    unsafe {
        let nobody = std::ptr::null::<AnyObject>();
        if clear {
            let _: isize = msg_send![board, declareTypes: &*types, owner: nobody];
            let text = NSString::from_str(&rich.text);
            let _: Bool = msg_send![board, setString: &*text, forType: &*NSString::from_str(PLAIN)];
        } else {
            let _: isize = msg_send![board, addTypes: &*types, owner: nobody];
        }
        if let Some(rtf) = &rich.rtf {
            // The RTF that we write is ASCII.
            let rtf = NSString::from_str(rtf);
            let _: Bool = msg_send![board, setString: &*rtf, forType: &*NSString::from_str(RTF)];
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

/// Turns on the services and the texts with a format on the clipboard. To be called once, on the
/// main thread, after the first window is open. False if the view of GPUI is not there.
pub fn install() -> bool {
    let Some(view) = AnyClass::get(c"GPUIView") else {
        return false;
    };
    let view = std::ptr::from_ref(view).cast_mut();
    // SAFETY: the signatures are those of `NSServicesMenuRequestor`, and `types` says the same to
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
        let types: Vec<_> = [RTF, PLAIN].map(NSString::from_str).into();
        let types = NSArray::from_retained_slice(&types);
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, registerServicesMenuSendTypes: &*types, returnTypes: &*types];
    }
    INSTALLED.set(true);
    true
}
