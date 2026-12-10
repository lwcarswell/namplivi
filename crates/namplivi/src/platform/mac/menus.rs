//! The menus a list opens: AppKit tracks a menu in a run loop mode of its own, where neither
//! wxWidgets' idle work nor the system's hot keys run until the menu closes.

use std::cell::RefCell;
use std::ffi::c_void;

use crate::platform::MenuSeen;

type Seen = Box<dyn FnMut(MenuSeen)>;

thread_local! {
    static WATCHER: RefCell<Option<Seen>> = const { RefCell::new(None) };
}

#[repr(C)]
struct TimerContext {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
}

type TimerCallout = unsafe extern "C" fn(*mut c_void, *mut c_void);

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    /// The mode a menu, among other things AppKit tracks, runs the main loop in.
    static NSEventTrackingRunLoopMode: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFAbsoluteTimeGetCurrent() -> f64;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopTimerCreate(
        allocator: *const c_void,
        fire: f64,
        interval: f64,
        flags: u64,
        order: isize,
        callout: TimerCallout,
        context: *mut TimerContext,
    ) -> *mut c_void;
    fn CFRunLoopAddTimer(run_loop: *mut c_void, timer: *mut c_void, mode: *const c_void);
    fn CFRunLoopTimerInvalidate(timer: *mut c_void);
    fn CFRelease(object: *const c_void);
}

/// How often the watch looks in while a menu is open, in seconds.
const PERIOD: f64 = 0.05;

/// Watches the menu a list opens while it lives: every [`PERIOD`], in every run loop mode, the
/// menu's own included, the system's hot keys reach their handlers and `seen` is called on the
/// interface thread with [`MenuSeen::Message`]. Enter is not seen here: the list shows the value
/// chosen from the menu's event. One at a time.
pub struct MenuWatch {
    timer: *mut c_void,
}

impl MenuWatch {
    pub fn install(seen: impl FnMut(MenuSeen) + 'static) -> Option<MenuWatch> {
        let mut context = TimerContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: std::ptr::null(),
            release: std::ptr::null(),
            copy_description: std::ptr::null(),
        };
        // SAFETY: a repeating timer of the main run loop, its context copied by the call; it is
        // invalidated and released on drop.
        let timer = unsafe {
            CFRunLoopTimerCreate(
                std::ptr::null(),
                CFAbsoluteTimeGetCurrent() + PERIOD,
                PERIOD,
                0,
                0,
                tick,
                &mut context,
            )
        };
        if timer.is_null() {
            return None;
        }
        // SAFETY: the main run loop, in its common modes, which include the menus' tracking.
        unsafe { CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes) };
        WATCHER.with_borrow_mut(|watcher| *watcher = Some(Box::new(seen)));
        Some(MenuWatch { timer })
    }
}

impl Drop for MenuWatch {
    fn drop(&mut self) {
        // SAFETY: the timer this watch created.
        unsafe {
            CFRunLoopTimerInvalidate(self.timer);
            CFRelease(self.timer);
        }
        WATCHER.with_borrow_mut(|watcher| *watcher = None);
    }
}

unsafe extern "C" fn tick(_timer: *mut c_void, _info: *mut c_void) {
    dispatch_hot_keys();
    // Taken out while it runs: what it does may run the loop, which comes back here.
    let watcher = WATCHER.with_borrow_mut(Option::take);
    if let Some(mut watcher) = watcher {
        watcher(MenuSeen::Message);
        WATCHER.with_borrow_mut(|slot| {
            if slot.is_none() {
                *slot = Some(watcher);
            }
        });
    }
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

/// `kEventClassKeyboard`, `kEventHotKeyPressed`.
const HOT_KEY_PRESSED: EventTypeSpec = EventTypeSpec {
    class: u32::from_be_bytes(*b"keyb"),
    kind: 5,
};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn ReceiveNextEvent(
        count: u32,
        types: *const EventTypeSpec,
        timeout: f64,
        pull: bool,
        event: *mut *mut c_void,
    ) -> i32;
    fn SendEventToEventTarget(event: *mut c_void, target: *mut c_void) -> i32;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn ReleaseEvent(event: *mut c_void);
}

/// Sends the system's hot keys waiting in the queue to their handlers now: a menu's tracking
/// leaves them there until it closes, so the emergency mute would wait for the menu.
fn dispatch_hot_keys() {
    let types = [HOT_KEY_PRESSED];
    loop {
        let mut event = std::ptr::null_mut();
        // SAFETY: one event type, no wait; a pulled event is ours to release.
        let status = unsafe { ReceiveNextEvent(1, types.as_ptr(), 0.0, true, &mut event) };
        if status != 0 || event.is_null() {
            break;
        }
        // SAFETY: the event just pulled, sent where the application's loop would send it.
        unsafe {
            SendEventToEventTarget(event, GetEventDispatcherTarget());
            ReleaseEvent(event);
        }
    }
}

/// Answers the system's chords while any menu of the application is open, a menu of the menu bar
/// and a context menu included, for the life of the application: every [`PERIOD`] of a menu's
/// tracking, the waiting hot keys reach their handlers and `run` runs the chords they posted.
pub fn answer_system_chords_in_menus(run: fn()) {
    let mut context = TimerContext {
        version: 0,
        info: run as *mut c_void,
        retain: std::ptr::null(),
        release: std::ptr::null(),
        copy_description: std::ptr::null(),
    };
    // SAFETY: a repeating timer of the main run loop, its context copied by the call. It is
    // never removed: it fires only in the tracking mode, while a menu is open.
    unsafe {
        let timer = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + PERIOD,
            PERIOD,
            0,
            0,
            tracking_tick,
            &mut context,
        );
        if !timer.is_null() {
            CFRunLoopAddTimer(CFRunLoopGetMain(), timer, NSEventTrackingRunLoopMode);
        }
    }
}

unsafe extern "C" fn tracking_tick(_timer: *mut c_void, info: *mut c_void) {
    dispatch_hot_keys();
    // SAFETY: `info` is the `fn()` given to `answer_system_chords_in_menus`.
    let run: fn() = unsafe { std::mem::transmute::<*mut c_void, fn()>(info) };
    run();
}

/// No way to put the keys on an item of an open menu is known here: Down arrows posted to the
/// application's queue left an open menu's highlighted item where it was.
pub fn select_menu_item(_position: usize) -> bool {
    false
}
