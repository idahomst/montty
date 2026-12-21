//! The few Objective-C runtime calls montty needs on macOS to change how winit's classes answer
//! AppKit (see `window/titlebar.rs`, `macos_quit.rs`, `macos_tap.rs`), declared against libobjc
//! instead of pulling in a binding crate.

use std::ffi::{CStr, c_char, c_void};

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *const c_void;
    fn class_addMethod(
        class: *mut c_void,
        sel: *const c_void,
        imp: *const c_void,
        types: *const c_char,
    ) -> bool;
    /// Called through a pointer cast to each message's own signature (see `msg_send`).
    fn objc_msgSend();
}

/// The selector named `name`.
pub(crate) fn sel(name: &CStr) -> *const c_void {
    // SAFETY: a NUL-terminated name; selectors are registered once and live forever.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// The class named `name`; null when it doesn't exist.
pub(crate) fn class(name: &CStr) -> *mut c_void {
    // SAFETY: a NUL-terminated name.
    unsafe { objc_getClass(name.as_ptr()) }
}

/// `objc_msgSend` as a function of type `F`, which must be an `unsafe extern "C" fn` taking the
/// receiver and the selector first, then the message's arguments. (Struct returns of up to two
/// doubles, such as NSPoint, come back in registers on arm64 and x86_64, so they need no
/// `_stret` variant.)
///
/// # Safety
/// Each call through the result must match the receiving method's real signature.
pub(crate) unsafe fn msg_send<F: Copy>() -> F {
    assert_eq!(size_of::<F>(), size_of::<*const c_void>());
    let f: unsafe extern "C" fn() = objc_msgSend;
    // SAFETY: F is a function pointer type (same size, checked above); the caller vouches for
    // its signature.
    unsafe { std::mem::transmute_copy(&f) }
}

/// Add method `sel` (implemented by `imp`, with type encoding `types`) to class `class`. False
/// when the class doesn't exist (yet), or already has its own `sel`.
///
/// # Safety
/// `imp` must be an `extern "C"` function whose signature matches `types`.
pub(crate) unsafe fn add_method(
    class: &CStr,
    sel: &CStr,
    imp: *const c_void,
    types: &CStr,
) -> bool {
    // SAFETY: NUL-terminated names; the caller vouches for `imp` and `types`.
    unsafe {
        let class = objc_getClass(class.as_ptr());
        if class.is_null() {
            return false;
        }
        class_addMethod(class, sel_registerName(sel.as_ptr()), imp, types.as_ptr())
    }
}
