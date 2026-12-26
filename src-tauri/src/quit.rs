//! Quitting from the Dock or by logging out. macOS asks the program about it, but the window library does not pass
//! the question on, so BakuEdit adds the answer itself.
#![allow(unsafe_code)]

use objc2::{
    class, ffi, msg_send,
    runtime::{AnyObject, Imp, Sel},
    sel,
};
use std::sync::{OnceLock, atomic::Ordering};
use tauri::{AppHandle, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();
const CANCEL: usize = 0;
const NOW: usize = 1;

extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
    let window = APP.get().and_then(|a| a.get_webview_window("main"));
    match window {
        Some(w) if crate::UNSAVED.load(Ordering::Acquire) => {
            // The window asks what should happen, and closing it ends the program.
            let _ = w.unminimize();
            let _ = w.set_focus();
            if w.close().is_ok() { CANCEL } else { NOW }
        }
        _ => NOW,
    }
}

/// Has to run on the main thread, after the window library has set up its part.
pub fn watch(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    // SAFETY: These are documented calls on the main thread. The function has the signature of
    // `applicationShouldTerminate:`, and a method that exists already would be left alone.
    let added = unsafe {
        let ns: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![ns, delegate];
        !delegate.is_null() && {
            type Answer = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize;
            let class = ffi::object_getClass(delegate).cast_mut();
            ffi::class_addMethod(
                class,
                sel!(applicationShouldTerminate:),
                std::mem::transmute::<Answer, Imp>(should_terminate),
                c"Q@:@".as_ptr(),
            )
            .as_bool()
        }
    };
    if !added {
        log::warn!("quitting from the Dock will not ask about unsaved changes");
    }
}
