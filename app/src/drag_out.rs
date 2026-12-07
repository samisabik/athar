//! A sound dragged out of the window arrives in other apps as its file. The page's drags are
//! the web view's own and carry only text, and the web view refuses file addresses from a
//! page. So the page says which file a press may drag, and when a drag begins the file's
//! address is added to what the drag carries. Drops inside the window work as before.

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use std::ffi::{c_void, CString};
use std::sync::{Mutex, OnceLock};

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

/// The file the next drag from the page carries.
static CARRIED: Mutex<Option<String>> = Mutex::new(None);
static WILL_BEGIN: OnceLock<Option<Imp>> = OnceLock::new();

/// Names the file a drag starting now would carry; None when the press ends without one.
pub fn carry(path: Option<String>) {
    *CARRIED.lock().unwrap() = path;
}

fn take() -> Option<String> {
    CARRIED.lock().unwrap().take()
}

type BeginFn = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, Point);

unsafe fn ns_string(s: &str) -> *mut AnyObject {
    let Ok(c) = CString::new(s) else { return std::ptr::null_mut() };
    unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
}

/// Adds the address of the file at `path` to what `board` (an NSPasteboard) holds, beside what
/// is already there.
unsafe fn add_file(board: *mut AnyObject, path: &str) {
    unsafe {
        let path = ns_string(path);
        let kind = ns_string("public.file-url");
        if path.is_null() || kind.is_null() || board.is_null() {
            return;
        }
        let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: path];
        let address: *mut AnyObject = msg_send![url, absoluteString];
        let kinds: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: kind];
        let _: isize = msg_send![board, addTypes: kinds, owner: std::ptr::null_mut::<AnyObject>()];
        let _: bool = msg_send![board, setString: address, forType: kind];
    }
}

unsafe extern "C-unwind" fn will_begin(this: *mut AnyObject, sel: Sel, session: *mut AnyObject, at: Point) {
    unsafe {
        if let Some(Some(original)) = WILL_BEGIN.get() {
            let f: BeginFn = std::mem::transmute(*original);
            f(this, sel, session, at);
        }
        if let Some(path) = take().filter(|_| !session.is_null()) {
            add_file(msg_send![session, draggingPasteboard], &path);
        }
    }
}

/// Adds the carried file to every drag that begins from `webview` (a WKWebView).
pub fn install(webview: *mut c_void) {
    unsafe {
        let obj = &*(webview as *mut AnyObject);
        let cls: &AnyClass = obj.class();
        let name = sel!(draggingSession:willBeginAtPoint:);
        let imp = std::mem::transmute::<BeginFn, Imp>(will_begin);
        match cls.instance_method(name) {
            Some(m) => {
                if WILL_BEGIN.set(Some(m.implementation())).is_ok() {
                    m.set_implementation(imp);
                }
            }
            None => {
                if WILL_BEGIN.set(None).is_ok() {
                    objc2::ffi::class_addMethod(cls as *const AnyClass as *mut AnyClass, name, imp, c"v@:@{CGPoint=dd}".as_ptr());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_takes_the_carried_file_once() {
        carry(Some("/sounds/kick.wav".into()));
        assert_eq!(take().as_deref(), Some("/sounds/kick.wav"));
        assert_eq!(take(), None);
        carry(Some("/sounds/kick.wav".into()));
        carry(None);
        assert_eq!(take(), None);
    }

    /// A file URL read back from `board`, as an app taking the drop reads it.
    unsafe fn file_on(board: *mut AnyObject) -> Option<String> {
        unsafe {
            let classes: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: class!(NSURL)];
            let urls: *mut AnyObject = msg_send![board, readObjectsForClasses: classes, options: std::ptr::null_mut::<AnyObject>()];
            let n: usize = if urls.is_null() { 0 } else { msg_send![urls, count] };
            if n == 0 {
                return None;
            }
            let url: *mut AnyObject = msg_send![urls, objectAtIndex: 0usize];
            let is_file: bool = msg_send![url, isFileURL];
            let path: *mut AnyObject = msg_send![url, path];
            let s: *const std::ffi::c_char = msg_send![path, UTF8String];
            is_file.then(|| std::ffi::CStr::from_ptr(s).to_string_lossy().into_owned())
        }
    }

    #[test]
    fn the_file_joins_the_text_a_drag_already_carries() {
        unsafe {
            let board: *mut AnyObject = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let text = ns_string("public.utf8-plain-text");
            let _: isize = msg_send![board, clearContents];
            let _: bool = msg_send![board, setString: ns_string("tape kick #1.wav"), forType: text];
            assert_eq!(file_on(board), None);
            add_file(board, "/Sounds/Drums & Co/tape kick #1.wav");
            assert_eq!(file_on(board).as_deref(), Some("/Sounds/Drums & Co/tape kick #1.wav"));
            let kept: *mut AnyObject = msg_send![board, stringForType: text];
            assert!(!kept.is_null(), "the text the drag carried is gone");
            let _: () = msg_send![board, releaseGlobally];
        }
    }
}
