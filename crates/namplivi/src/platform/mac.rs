//! What the application asks of macOS: CoreFoundation, Core Audio and AppKit, the last reached
//! through the Objective-C runtime's C functions.

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

mod keys;
mod menus;
pub use keys::{KeyWatch, chord_held};
pub use menus::{MenuWatch, answer_system_chords_in_menus, select_menu_item};

type Id = *mut c_void;
type Sel = *const c_void;

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
}

// The classes `class` looks up live in AppKit; wxWidgets links it already, this says so here.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFLocaleCopyPreferredLanguages() -> *const c_void;
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
    fn CFStringGetLength(string: *const c_void) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFStringGetCString(string: *const c_void, buffer: *mut u8, size: isize, encoding: u32)
    -> u8;
    fn CFRelease(object: *const c_void);
}

const UTF8: u32 = 0x0800_0100;

fn class(name: &CStr) -> Id {
    // SAFETY: a NUL-terminated name; null when no such class is loaded.
    unsafe { objc_getClass(name.as_ptr()) }
}

fn selector(name: &CStr) -> Sel {
    // SAFETY: a NUL-terminated name; the runtime keeps selectors for the life of the process.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// `[receiver name]`, returning `R`. The caller names a method that takes no argument and
/// returns `R`, which `objc_msgSend` must be called as.
unsafe fn send<R>(receiver: Id, name: &CStr) -> R {
    // SAFETY: objc_msgSend is called with the signature of the method, as the runtime requires.
    let function: unsafe extern "C" fn(Id, Sel) -> R =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { function(receiver, selector(name)) }
}

/// `[receiver name:argument]`, returning `R`, under the same contract as `send`.
unsafe fn send1<A, R>(receiver: Id, name: &CStr, argument: A) -> R {
    // SAFETY: as in `send`.
    let function: unsafe extern "C" fn(Id, Sel, A) -> R =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { function(receiver, selector(name), argument) }
}

fn is_kind_of(object: Id, class_name: &CStr) -> bool {
    let wanted = class(class_name);
    // SAFETY: `isKindOfClass:` takes a class and returns a BOOL, on any object.
    !object.is_null()
        && !wanted.is_null()
        && unsafe { send1::<Id, bool>(object, c"isKindOfClass:", wanted) }
}

/// The `NSString` of `text`, autoreleased; null if `text` holds a NUL.
fn ns_string(text: &str) -> Id {
    let Ok(text) = CString::new(text) else {
        return std::ptr::null_mut();
    };
    // SAFETY: a NUL-terminated UTF-8 string, copied by the call.
    unsafe {
        send1::<*const c_char, Id>(class(c"NSString"), c"stringWithUTF8String:", text.as_ptr())
    }
}

fn application() -> Id {
    // SAFETY: creates the shared application on the first call, returns it after.
    unsafe { send(class(c"NSApplication"), c"sharedApplication") }
}

/// The `NSWindow` of the handle wxWidgets gives: its content view, or the window itself.
fn ns_window(handle: *mut c_void) -> Id {
    if handle.is_null() || is_kind_of(handle, c"NSWindow") {
        return handle;
    }
    // SAFETY: wxWidgets' handle of a window on macOS is an NSView, which answers `window`.
    unsafe { send(handle, c"window") }
}

/// A CFString copied out, or `None`.
fn cf_string(string: *const c_void) -> Option<String> {
    if string.is_null() {
        return None;
    }
    // SAFETY: a valid CFString, read into a buffer of the size its encoding may need.
    unsafe {
        let size = CFStringGetMaximumSizeForEncoding(CFStringGetLength(string), UTF8) + 1;
        let mut buffer = vec![0u8; size.max(1) as usize];
        if CFStringGetCString(string, buffer.as_mut_ptr(), size, UTF8) == 0 {
            return None;
        }
        let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
    }
}

/// The user's preferred languages, in the order of the system's settings, as BCP 47 tags such
/// as `"fr-FR"`. Not filtered by what the bundle offers: the application has its own catalogues.
pub fn system_languages() -> Vec<String> {
    // SAFETY: a CFArray of CFStrings the call copies, released once read.
    unsafe {
        let array = CFLocaleCopyPreferredLanguages();
        if array.is_null() {
            return Vec::new();
        }
        let languages = (0..CFArrayGetCount(array))
            .filter_map(|i| cf_string(CFArrayGetValueAtIndex(array, i)))
            .collect();
        CFRelease(array);
        languages
    }
}

/// Shows `text` in a critical alert and returns once its user has closed it, before wxWidgets
/// starts: the process becomes a regular application, in front, for the time of the alert.
pub fn show_refusal(text: &str) {
    const REGULAR: isize = 0;
    const CRITICAL: usize = 2;
    let app = application();
    // SAFETY: AppKit's documented methods, with their argument and return types, on the main
    // thread, which runs `main`.
    unsafe {
        send1::<isize, bool>(app, c"setActivationPolicy:", REGULAR);
        send::<()>(app, c"finishLaunching");
        send1::<bool, ()>(app, c"activateIgnoringOtherApps:", true);
        let alert: Id = send(send(class(c"NSAlert"), c"alloc"), c"init");
        send1::<usize, ()>(alert, c"setAlertStyle:", CRITICAL);
        send1::<Id, ()>(alert, c"setMessageText:", ns_string(text));
        send::<isize>(alert, c"runModal");
        send::<()>(alert, c"release");
    }
}

/// How many times Core Audio's list of devices has gained one since the first call, which
/// starts listening.
pub fn device_arrivals() -> u64 {
    static ARRIVALS: AtomicU64 = AtomicU64::new(0);
    static KNOWN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static LISTEN: Once = Once::new();
    unsafe extern "C" fn changed(_: u32, _: u32, _: *const Address, _: *mut c_void) -> i32 {
        let now = audio_devices();
        let mut known = KNOWN.lock().unwrap_or_else(|p| p.into_inner());
        if now.iter().any(|device| !known.contains(device)) {
            ARRIVALS.fetch_add(1, Ordering::AcqRel);
        }
        *known = now;
        0
    }
    LISTEN.call_once(|| {
        *KNOWN.lock().unwrap_or_else(|p| p.into_inner()) = audio_devices();
        let address = Address {
            selector: DEVICES,
            scope: SCOPE_GLOBAL,
            element: 0,
        };
        // SAFETY: a static function and no context; the listener lives as long as the process.
        unsafe {
            AudioObjectAddPropertyListener(SYSTEM_OBJECT, &address, changed, std::ptr::null_mut())
        };
    });
    ARRIVALS.load(Ordering::Acquire)
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}
const SYSTEM_OBJECT: u32 = 1;
const DEVICES: u32 = four(b"dev#");
const SCOPE_GLOBAL: u32 = four(b"glob");

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

type Listener = unsafe extern "C" fn(u32, u32, *const Address, *mut c_void) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectAddPropertyListener(
        object: u32,
        address: *const Address,
        listener: Listener,
        context: *mut c_void,
    ) -> i32;
}

/// The AudioObjectIDs of every Core Audio device.
fn audio_devices() -> Vec<u32> {
    let address = Address {
        selector: DEVICES,
        scope: SCOPE_GLOBAL,
        element: 0,
    };
    let mut size = 0u32;
    // SAFETY: an address and an out-size.
    if unsafe {
        AudioObjectGetPropertyDataSize(SYSTEM_OBJECT, &address, 0, std::ptr::null(), &mut size)
    } != 0
    {
        return Vec::new();
    }
    let mut ids = vec![0u32; size as usize / 4];
    // SAFETY: a buffer of `size` bytes; the call says how many it wrote.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / 4);
    ids
}

/// Waits up to `limit` for the process `process` to end: whether it has, or was not there. It
/// need not be a child of this one, which `kill` with no signal asks about.
pub fn wait_for_process_end(process: u32, limit: Duration) -> bool {
    unsafe extern "C" {
        fn kill(process: i32, signal: i32) -> i32;
    }
    let Ok(process) = i32::try_from(process) else {
        return true;
    };
    let start = Instant::now();
    loop {
        // SAFETY: signal 0 only checks that the process exists.
        let alive = unsafe { kill(process, 0) } == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(EPERM);
        if !alive {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `kill`'s error when the process exists but belongs to another user.
const EPERM: i32 = 1;

/// Brings the window to the front, restored if it was minimized, and the application with it;
/// over a modal dialog, that dialog takes the front, the window staying under it.
pub fn bring_to_front(handle: *mut c_void) {
    let window = ns_window(handle);
    if window.is_null() {
        return;
    }
    let app = application();
    // SAFETY: AppKit's documented methods on the application and a window of this process, on
    // the UI thread.
    unsafe {
        if send::<bool>(window, c"isMiniaturized") {
            send1::<Id, ()>(window, c"deminiaturize:", std::ptr::null_mut());
        }
        send1::<bool, ()>(app, c"activateIgnoringOtherApps:", true);
        let modal: Id = send(app, c"modalWindow");
        let front = if modal.is_null() { window } else { modal };
        send1::<Id, ()>(front, c"makeKeyAndOrderFront:", std::ptr::null_mut());
    }
}

/// Makes the window the key window of this application, as a click on it would: wxWidgets gives
/// the focus back to the control it had.
pub fn activate(handle: *mut c_void) {
    let window = ns_window(handle);
    if window.is_null() {
        return;
    }
    // SAFETY: a window of this process, on the UI thread.
    unsafe { send1::<Id, ()>(window, c"makeKeyAndOrderFront:", std::ptr::null_mut()) };
}

/// Whether the window is the key window and its first responder is a view inside it: a
/// control, or the editor of a text field being typed in.
pub fn focus_within(handle: *mut c_void) -> bool {
    let window = ns_window(handle);
    if window.is_null() {
        return false;
    }
    // SAFETY: AppKit's documented methods on a window of this process, on the UI thread.
    unsafe {
        if !send::<bool>(window, c"isKeyWindow") {
            return false;
        }
        let responder: Id = send(window, c"firstResponder");
        let content: Id = send(window, c"contentView");
        is_kind_of(responder, c"NSView")
            && !content.is_null()
            && send1::<Id, bool>(responder, c"isDescendantOf:", content)
    }
}

/// The longest time between the two clicks of a double click, which the user sets in macOS.
pub fn double_click_time() -> Duration {
    // SAFETY: a class method returning an NSTimeInterval, a double.
    let seconds: f64 = unsafe { send(class(c"NSEvent"), c"doubleClickInterval") };
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::from_millis(500))
}

/// Whether a menu of the bar is open: its title is highlighted. Measured when a menu opens, its
/// update comes while the run loop is still in its default mode, its title already highlighted.
pub fn in_menu_mode() -> bool {
    // SAFETY: AppKit's documented methods, on the UI thread.
    unsafe {
        let bar: Id = send(application(), c"mainMenu");
        !bar.is_null() && !send::<Id>(bar, c"highlightedItem").is_null()
    }
}

/// Opens the Finder on the folder of `file`, `file` selected: whether the Finder accepted it.
pub fn show_in_finder(file: &std::path::Path) -> bool {
    open(&["-R".as_ref(), file.as_os_str()])
}

/// Opens the Finder on `folder`: whether the Finder accepted it.
pub fn open_folder(folder: &std::path::Path) -> bool {
    open(&[folder.as_os_str()])
}

/// `open` with `arguments`, waited for: it returns once Launch Services has the request, and
/// fails on a path that does not exist.
fn open(arguments: &[&std::ffi::OsStr]) -> bool {
    std::process::Command::new("open")
        .args(arguments)
        .status()
        .is_ok_and(|status| status.success())
}

/// Hot keys registered with the system through Carbon's `RegisterEventHotKey`, which needs no
/// accessibility or input monitoring permission. Dropping it gives every chord back.
pub struct SystemChords {
    hot_keys: Vec<*mut c_void>,
    handler: *mut c_void,
    // Read by `hot_key_pressed` through the handler's user data, until the handler is removed.
    _state: Box<HotKeyState>,
}

struct HotKeyState {
    commands: Vec<namplivi_core::commands::CommandId>,
    post: Box<dyn Fn(namplivi_core::commands::CommandId) + Send>,
}

#[repr(C)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

type EventHandler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: EventHandler,
        count: u32,
        types: *const EventTypeSpec,
        user_data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RemoveEventHandler(handler: *mut c_void) -> i32;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hot_key: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        wanted: u32,
        actual: *mut u32,
        size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
}

const fn four_chars(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

/// Tells this application's hot keys from any other's.
const HOT_KEY_SIGNATURE: u32 = four_chars(b"Nmpl");
const EVENT_CLASS_KEYBOARD: u32 = four_chars(b"keyb");
const EVENT_HOT_KEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = four_chars(b"----");
const TYPE_HOT_KEY_ID: u32 = four_chars(b"hkid");
/// `kEventHotKeyExclusive`: another application holding the chord makes the registration fail,
/// as on Windows, instead of both answering it.
const HOT_KEY_EXCLUSIVE: u32 = 1;
const CMD_KEY: u32 = 1 << 8;
const SHIFT_KEY: u32 = 1 << 9;
const OPTION_KEY: u32 = 1 << 11;
const CONTROL_KEY: u32 = 1 << 12;
/// `kVK_Space`, the same key on every layout.
const VK_SPACE: u32 = 0x31;

/// The modifiers and key code of `chord` for Carbon: the registry's Ctrl is the Command key, its
/// raw Control the Control key. `None` for a key with no code here.
fn hot_key(chord: namplivi_core::chord::Chord) -> Option<(u32, u32)> {
    use namplivi_core::chord::Key;
    let key = match chord.key {
        Key::Space => VK_SPACE,
        _ => return None,
    };
    let modifiers = [
        (chord.ctrl, CMD_KEY),
        (chord.mac_control, CONTROL_KEY),
        (chord.alt, OPTION_KEY),
        (chord.shift, SHIFT_KEY),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(0, |all, (_, bit)| all | bit);
    Some((modifiers, key))
}

unsafe extern "C" fn hot_key_pressed(
    _next: *mut c_void,
    event: *mut c_void,
    user_data: *mut c_void,
) -> i32 {
    let mut id = EventHotKeyId {
        signature: 0,
        id: 0,
    };
    // SAFETY: a hot key event carries its id as `typeEventHotKeyID` in its direct object.
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_HOT_KEY_ID,
            std::ptr::null_mut(),
            size_of::<EventHotKeyId>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    // `eventNotHandledErr`: another handler may own the chord.
    const NOT_HANDLED: i32 = -9874;
    if status != 0 || id.signature != HOT_KEY_SIGNATURE {
        return NOT_HANDLED;
    }
    // SAFETY: the user data is the `HotKeyState` the `SystemChords` owning this handler keeps.
    let state = unsafe { &*user_data.cast::<HotKeyState>() };
    let Some(&command) = usize::try_from(id.id)
        .ok()
        .and_then(|id| id.checked_sub(1))
        .and_then(|index| state.commands.get(index))
    else {
        return NOT_HANDLED;
    };
    (state.post)(command);
    0
}

/// Registers each chord of `bindings` system-wide; `post` gets its command when it is pressed,
/// on the UI thread, from the application's event dispatch. Returns the handle, `None` when
/// nothing was registered, and the chords that could not be. Called on the UI thread.
pub fn register_system_chords(
    bindings: Vec<(
        namplivi_core::chord::Chord,
        namplivi_core::commands::CommandId,
    )>,
    post: impl Fn(namplivi_core::commands::CommandId) + Send + 'static,
) -> (Option<SystemChords>, Vec<namplivi_core::chord::Chord>) {
    let mut state = Box::new(HotKeyState {
        commands: bindings.iter().map(|&(_, id)| id).collect(),
        post: Box::new(post),
    });
    // SAFETY: no argument; the target of this process's application.
    let target = unsafe { GetApplicationEventTarget() };
    let pressed = EventTypeSpec {
        class: EVENT_CLASS_KEYBOARD,
        kind: EVENT_HOT_KEY_PRESSED,
    };
    let mut handler = std::ptr::null_mut();
    // SAFETY: the state's heap address is kept by `SystemChords`, which removes the handler
    // before it drops the state.
    let installed = unsafe {
        InstallEventHandler(
            target,
            hot_key_pressed,
            1,
            &raw const pressed,
            (&raw mut *state).cast(),
            &raw mut handler,
        )
    };
    if installed != 0 {
        return (None, bindings.iter().map(|&(chord, _)| chord).collect());
    }
    let mut chords = SystemChords {
        hot_keys: Vec::new(),
        handler,
        _state: state,
    };
    let mut failed = Vec::new();
    for (index, &(chord, _)) in bindings.iter().enumerate() {
        let registered = hot_key(chord).and_then(|(modifiers, key)| {
            let id = EventHotKeyId {
                signature: HOT_KEY_SIGNATURE,
                id: u32::try_from(index + 1).ok()?,
            };
            let mut hot_key = std::ptr::null_mut();
            // SAFETY: the application's target, an out pointer for the hot key's reference.
            let status = unsafe {
                RegisterEventHotKey(
                    key,
                    modifiers,
                    id,
                    target,
                    HOT_KEY_EXCLUSIVE,
                    &raw mut hot_key,
                )
            };
            (status == 0).then_some(hot_key)
        });
        match registered {
            Some(hot_key) => chords.hot_keys.push(hot_key),
            None => failed.push(chord),
        }
    }
    if chords.hot_keys.is_empty() {
        return (None, failed);
    }
    (Some(chords), failed)
}

impl Drop for SystemChords {
    fn drop(&mut self) {
        // SAFETY: references this value registered and installed, given back once.
        unsafe {
            for &hot_key in &self.hot_keys {
                UnregisterEventHotKey(hot_key);
            }
            if !self.handler.is_null() {
                RemoveEventHandler(self.handler);
            }
        }
    }
}

/// The copy and the exchange of the plugins the application installs (`super::plugins`).
pub struct BundleFiles;

impl super::plugins::BundleCopy for BundleFiles {
    /// `ditto`, which keeps a bundle's symbolic links, permissions and the extended attributes
    /// its signature covers; `--noqtn` leaves out the quarantine attribute, which a bundle copied
    /// from a downloaded disk image carries.
    fn copy(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        let output = std::process::Command::new("/usr/bin/ditto")
            .arg("--noqtn")
            .arg(from)
            .arg(to)
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(std::io::Error::other(if said.is_empty() {
            format!("ditto: {}", output.status)
        } else {
            said
        }))
    }

    /// `renamex_np` with `RENAME_SWAP`: both names stay taken throughout.
    fn exchange(&self, a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> i32;
        }
        const RENAME_SWAP: u32 = 0x2;
        let path = |path: &std::path::Path| {
            CString::new(path.as_os_str().as_bytes())
                .map_err(|_| std::io::Error::other("a path holds a NUL"))
        };
        let (a, b) = (path(a)?, path(b)?);
        // SAFETY: two NUL-terminated paths, read by the call alone.
        if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_SWAP) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}

/// Ends the user's AudioComponentRegistrar, which starts again on the next demand and reads the
/// Components folder afresh: without it, hosts list a new Audio Unit only at the next session.
/// None running is no failure.
pub fn restart_audio_component_registrar() {
    let _ = std::process::Command::new("/usr/bin/killall")
        .args(["-9", "AudioComponentRegistrar"])
        .output();
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        external: u8,
    ) -> *const c_void;
    fn CFGetTypeID(object: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFPreferencesCopyAppValue(key: *const c_void, application: *const c_void) -> *const c_void;
    fn CFPreferencesSetAppValue(
        key: *const c_void,
        value: *const c_void,
        application: *const c_void,
    );
    fn CFPreferencesAppSynchronize(application: *const c_void) -> u8;
}

/// The preference domain and key where the plugin looks for the application first.
const PREFERENCES: &str = "com.namplivi.app";
const APPLICATION_PATH: &str = "ApplicationPath";

/// A CFString of `text`, owned by the caller; null on failure.
fn new_cf_string(text: &str) -> *const c_void {
    // SAFETY: `text`'s bytes, valid UTF-8, copied by the call.
    unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            text.as_ptr(),
            text.len() as isize,
            UTF8,
            0,
        )
    }
}

/// Whether `path` lies on a read-only volume, as a mounted disk image does. Only the file
/// system's refusal counts: a folder the user may not write, on a writable disk, is not one.
pub fn on_read_only_volume(path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn access(path: *const c_char, mode: i32) -> i32;
    }
    const W_OK: i32 = 2;
    const EROFS: i32 = 30;
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: a NUL-terminated path, which access only reads.
    if unsafe { access(path.as_ptr(), W_OK) } == 0 {
        return false;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(EROFS)
}

/// The application path recorded for the plugin, if a string is recorded.
pub fn recorded_application_path() -> Option<String> {
    let key = new_cf_string(APPLICATION_PATH);
    let domain = new_cf_string(PREFERENCES);
    // SAFETY: two CFStrings this function owns; the value is copied, checked to be a CFString
    // before it is read, and released.
    unsafe {
        let value = if key.is_null() || domain.is_null() {
            std::ptr::null()
        } else {
            CFPreferencesCopyAppValue(key, domain)
        };
        let read = (!value.is_null() && CFGetTypeID(value) == CFStringGetTypeID())
            .then(|| cf_string(value))
            .flatten();
        for object in [value, key, domain] {
            if !object.is_null() {
                CFRelease(object);
            }
        }
        read
    }
}

/// Records `path` as the application's, where the plugin looks for it first, as
/// `scripts/install_plugin_dev.sh` does: whether it reached the preferences on disk.
pub fn record_application_path(path: &str) -> bool {
    let key = new_cf_string(APPLICATION_PATH);
    let domain = new_cf_string(PREFERENCES);
    let value = new_cf_string(path);
    // SAFETY: three CFStrings this function owns, released after the calls that copy them.
    unsafe {
        let recorded = !key.is_null() && !domain.is_null() && !value.is_null() && {
            CFPreferencesSetAppValue(key, value, domain);
            CFPreferencesAppSynchronize(domain) != 0
        };
        for object in [value, key, domain] {
            if !object.is_null() {
                CFRelease(object);
            }
        }
        recorded
    }
}
