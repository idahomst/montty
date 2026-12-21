//! macOS: a three-finger tap on the trackpad is a middle click, as it is on Linux (libinput), so
//! it pastes the primary selection. AppKit has no such gesture: montty asks each window's view
//! for the trackpad's touches, adds the touch methods to winit's view class and recognizes the
//! tap itself (`input::tap`). A tap posts `UserEvent::ThreeFingerTap`; the window under it then
//! acts as on a middle click at the pointer (a program using the mouse gets the button).

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::event_loop::EventLoopProxy;

use crate::events::UserEvent;
use crate::input::tap::TapTracker;
use crate::objc::{add_method, class, msg_send, sel};

type Id = *mut c_void;
type Sel = *const c_void;

/// `NSTouchPhaseBegan | NSTouchPhaseMoved | NSTouchPhaseStationary`: the fingers on the pad.
const PHASE_TOUCHING: usize = 1 | 2 | 4;
/// `NSTouchTypeMaskIndirect`: trackpad touches (not a touch screen's).
const TOUCH_TYPE_INDIRECT: usize = 1 << 1;

static PROXY: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

thread_local! {
    /// AppKit sends touch events on the main thread only.
    static TRACKER: RefCell<TapTracker> = RefCell::default();
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NSPoint {
    x: f64,
    y: f64,
}

/// Where the fingers touching the trackpad are (0..1 across it), from touch `event` sent to `view`.
///
/// # Safety
/// `view` must be an NSView and `event` an NSEvent of a touch type.
unsafe fn fingers(view: Id, event: Id) -> Vec<(f64, f64)> {
    // SAFETY: each pointer's signature is that of the method sent through it.
    unsafe {
        let matching: unsafe extern "C" fn(Id, Sel, usize, Id) -> Id = msg_send();
        let object: unsafe extern "C" fn(Id, Sel) -> Id = msg_send();
        let count: unsafe extern "C" fn(Id, Sel) -> usize = msg_send();
        let at: unsafe extern "C" fn(Id, Sel, usize) -> Id = msg_send();
        let point: unsafe extern "C" fn(Id, Sel) -> NSPoint = msg_send();
        let set = matching(
            event,
            sel(c"touchesMatchingPhase:inView:"),
            PHASE_TOUCHING,
            view,
        );
        if set.is_null() {
            return Vec::new();
        }
        let all = object(set, sel(c"allObjects"));
        (0..count(all, sel(c"count")))
            .map(|i| {
                let touch = at(all, sel(c"objectAtIndex:"), i);
                let p = point(touch, sel(c"normalizedPosition"));
                (p.x, p.y)
            })
            .collect()
    }
}

/// Whether a mouse button is down (a physical click on the pad).
fn button_down() -> bool {
    let ns_event = class(c"NSEvent");
    // SAFETY: `+[NSEvent pressedMouseButtons]` returns an NSUInteger.
    !ns_event.is_null()
        && unsafe {
            let pressed: unsafe extern "C" fn(Id, Sel) -> usize = msg_send();
            pressed(ns_event, sel(c"pressedMouseButtons"))
        } != 0
}

/// `-[WinitView touchesBeganWithEvent:]`, and the same for moved and ended.
extern "C" fn touches_changed(this: Id, _cmd: Sel, event: Id) {
    // SAFETY: AppKit sends these to the view with a touch event.
    let fingers = unsafe { fingers(this, event) };
    let pressed = button_down();
    let tap = TRACKER.with_borrow_mut(|t| t.update(&fingers, pressed, Instant::now()));
    if tap
        && let Some(p) = PROXY.get()
        && let Ok(p) = p.lock()
    {
        let _ = p.send_event(UserEvent::ThreeFingerTap(this as usize));
    }
}

/// `-[WinitView touchesCancelledWithEvent:]`.
extern "C" fn touches_cancelled(_this: Id, _cmd: Sel, _event: Id) {
    TRACKER.with_borrow_mut(TapTracker::cancel);
}

/// Where taps are posted. Call once, after the event loop is built.
pub fn install(proxy: EventLoopProxy<UserEvent>) {
    let _ = PROXY.set(Mutex::new(proxy));
}

/// Let `window`'s view receive trackpad touches. Call for each new window: the first call also
/// adds the touch methods to winit's view class (registered with the first window); later calls
/// find them there and only enable the view.
pub fn enable(window: &winit::window::Window) {
    let changed = touches_changed as extern "C" fn(Id, Sel, Id) as *const c_void;
    let cancelled = touches_cancelled as extern "C" fn(Id, Sel, Id) as *const c_void;
    for (name, imp) in [
        (c"touchesBeganWithEvent:", changed),
        (c"touchesMovedWithEvent:", changed),
        (c"touchesEndedWithEvent:", changed),
        (c"touchesCancelledWithEvent:", cancelled),
    ] {
        // SAFETY: both functions match "v@:@" (void; self, _cmd, the event). False after the
        // first window (the class has them by then), so it is not checked.
        let _ = unsafe { add_method(c"WinitView", name, imp, c"v@:@") };
    }
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else {
        return;
    };
    // SAFETY: `ns_view` is the window's live NSView; `-[NSView setAllowedTouchTypes:]` takes an
    // NSTouchTypeMask (NSUInteger).
    unsafe {
        let set: unsafe extern "C" fn(Id, Sel, usize) = msg_send();
        set(
            h.ns_view.as_ptr(),
            sel(c"setAllowedTouchTypes:"),
            TOUCH_TYPE_INDIRECT,
        );
    }
}
