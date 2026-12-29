//! Printing: the pages go to the system, which asks the user how to print them.

use gpui::AsyncWindowContext;

#[cfg(all(target_os = "macos", not(test)))]
pub(crate) use macos::window;

/// How wide and high the paper of the user is, in points, if the system says it.
pub fn paper() -> Option<(f64, f64)> {
    #[cfg(all(target_os = "macos", not(test)))]
    return macos::paper();
    #[cfg(not(all(target_os = "macos", not(test))))]
    None
}

/// Shows the panel of the system for some pages, on the window.
#[cfg(all(target_os = "macos", not(test)))]
pub fn pages(pdf: Vec<u8>, title: &str, cx: &mut AsyncWindowContext) -> Result<(), String> {
    let window = cx.update(|window, _| macos::window(window)).map_err(|error| error.to_string())?;
    // Out of the update: the panel gives the window other events before it comes back here.
    macos::print(&pdf, title, window.ok_or("no window")?)
}

/// Opens the pages in the app of the user for them, which prints them.
#[cfg(all(not(target_os = "macos"), not(test)))]
pub fn pages(pdf: Vec<u8>, title: &str, cx: &mut AsyncWindowContext) -> Result<(), String> {
    let folder = std::env::temp_dir().join("lettera-print");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let name = title.replace(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c), "-");
    let path = folder.join(format!("{name}.pdf"));
    std::fs::write(&path, pdf).map_err(|error| error.to_string())?;
    cx.update(|_, cx| cx.open_with_system(&path)).map_err(|error| error.to_string())
}

/// What went to the printer in a test.
#[cfg(test)]
#[derive(Default)]
pub struct Printed(pub Vec<(String, Vec<u8>)>);

#[cfg(test)]
impl gpui::Global for Printed {}

#[cfg(test)]
pub fn pages(pdf: Vec<u8>, title: &str, cx: &mut AsyncWindowContext) -> Result<(), String> {
    cx.update(|_, cx| cx.default_global::<Printed>().0.push((title.to_owned(), pdf))).map_err(|error| error.to_string())
}

/// How many pages PDFKit finds, which is what prints them, and the text of the last one.
#[cfg(all(target_os = "macos", test))]
pub fn read(pdf: &[u8]) -> Option<(usize, String)> {
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::msg_send;
    use objc2_foundation::{NSData, NSString};

    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}

    let kind = AnyClass::get(c"PDFDocument")?;
    let data = NSData::with_bytes(pdf);
    // SAFETY: the selectors and their types are those of PDFKit; the last page is there when there is one.
    unsafe {
        let document: Allocated<AnyObject> = msg_send![kind, alloc];
        let document: Option<Retained<AnyObject>> = msg_send![document, initWithData: &*data];
        let document = document?;
        let count: usize = msg_send![&*document, pageCount];
        let page: Option<Retained<AnyObject>> = msg_send![&*document, pageAtIndex: count.checked_sub(1)?];
        let text: Option<Retained<NSString>> = msg_send![&*page?, string];
        Some((count, text?.to_string()))
    }
}

#[cfg(all(target_os = "macos", not(test)))]
mod macos {
    use gpui::Window;
    use objc2::encode::{Encode, Encoding};
    use objc2::ffi::{OBJC_ASSOCIATION_RETAIN_NONATOMIC, objc_setAssociatedObject};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{ClassType, class, msg_send};
    use objc2_foundation::{NSData, NSString};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}

    /// `kPDFPrintPageScaleNone`. The other ways make a page that is as large as the paper smaller, to
    /// have it all where the printer can reach.
    const SCALE_NONE: isize = 0;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        width: f64,
        height: f64,
    }

    // SAFETY: it is the CGSize of Core Graphics.
    unsafe impl Encode for Size {
        const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }

    // SAFETY: it is the CGPoint of Core Graphics.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        origin: Point,
        size: Size,
    }

    // SAFETY: it is the CGRect of Core Graphics.
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
    }

    fn print_info() -> Option<Retained<AnyObject>> {
        // SAFETY: a copy of the settings of the app, which is ours to change.
        unsafe {
            let shared: Option<Retained<AnyObject>> = msg_send![class!(NSPrintInfo), sharedPrintInfo];
            msg_send![&*shared?, copy]
        }
    }

    pub fn paper() -> Option<(f64, f64)> {
        let info = print_info()?;
        // SAFETY: `paperSize` gives an NSSize.
        let size: Size = unsafe { msg_send![&*info, paperSize] };
        (size.width > 0. && size.height > 0.).then_some((size.width, size.height))
    }

    /// The window of AppKit.
    pub fn window(window: &Window) -> Option<Retained<AnyObject>> {
        let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
        // SAFETY: the view is alive as long as the window, which is there now.
        unsafe { msg_send![handle.ns_view.cast::<AnyObject>().as_ref(), window] }
    }

    pub fn print(pdf: &[u8], title: &str, window: Retained<AnyObject>) -> Result<(), String> {
        let info = print_info().ok_or("no printer settings")?;
        let kind: &AnyClass = AnyClass::get(c"PDFDocument").ok_or("no PDFKit")?;
        let data = NSData::with_bytes(pdf);
        // SAFETY: the selectors and their types are those of AppKit and PDFKit; this runs on the main
        // thread, where the tasks of the windows are.
        unsafe {
            let document: objc2::rc::Allocated<AnyObject> = msg_send![kind, alloc];
            let document: Option<Retained<AnyObject>> = msg_send![document, initWithData: &*data];
            let document = document.ok_or("the pages cannot be read")?;
            // The page goes in the middle of what the printer can reach, which often has more room on
            // one side: with the same margins on both, it is the middle of the paper.
            let (paper, reach): (Size, Rect) = (msg_send![&*info, paperSize], msg_send![&*info, imageablePageBounds]);
            let high = reach.origin.y.max(paper.height - reach.origin.y - reach.size.height).max(0.);
            let wide = reach.origin.x.max(paper.width - reach.origin.x - reach.size.width).max(0.);
            let _: () = msg_send![&*info, setTopMargin: high];
            let _: () = msg_send![&*info, setRightMargin: wide];
            let _: () = msg_send![&*info, setBottomMargin: high];
            let _: () = msg_send![&*info, setLeftMargin: wide];
            let _: () = msg_send![&*info, setHorizontallyCentered: true];
            let _: () = msg_send![&*info, setVerticallyCentered: true];
            // To check the pages with nobody at the keyboard.
            let to_file = std::env::var("LETTERA_PRINT_TO_FILE").ok().filter(|_| cfg!(debug_assertions));
            if let Some(file) = &to_file {
                let url: Retained<AnyObject> = msg_send![class!(NSURL), fileURLWithPath: &*NSString::from_str(file)];
                let _: () = msg_send![&*info, setJobDisposition: &*NSString::from_str("NSPrintSaveJob")];
                let settings: Retained<AnyObject> = msg_send![&*info, dictionary];
                let _: () = msg_send![&*settings, setObject: &*url, forKey: &*NSString::from_str("NSJobSavingURL")];
            }
            let operation: Option<Retained<AnyObject>> = msg_send![
                &*document,
                printOperationForPrintInfo: &*info,
                scalingMode: SCALE_NONE,
                autoRotate: true
            ];
            let operation = operation.ok_or("the pages cannot be printed")?;
            // The pages stay as long as the operation, which AppKit keeps until the user has done.
            let key = NSString::class() as *const AnyClass;
            objc_setAssociatedObject(
                Retained::as_ptr(&operation).cast_mut(),
                key.cast(),
                Retained::as_ptr(&document).cast_mut(),
                OBJC_ASSOCIATION_RETAIN_NONATOMIC,
            );
            let _: () = msg_send![&*operation, setJobTitle: &*NSString::from_str(title)];
            let _: () = msg_send![&*operation, setShowsPrintPanel: to_file.is_none()];
            let _: () = msg_send![&*operation, setShowsProgressPanel: to_file.is_none()];
            let _: () = msg_send![
                &*operation,
                runOperationModalForWindow: &*window,
                delegate: None::<&AnyObject>,
                didRunSelector: None::<objc2::runtime::Sel>,
                contextInfo: std::ptr::null_mut::<std::ffi::c_void>()
            ];
        }
        Ok(())
    }
}
