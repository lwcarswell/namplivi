//! What F1 says in each of the application's own windows other than the main one: each window,
//! while it is open, gives the help of what has the focus in it. The key itself is watched for
//! the whole thread (`platform::KeyWatch`), before the focused control sees it, so that one place
//! answers it in every window, a posted key included.

use std::cell::RefCell;
use std::rc::Rc;

use wxdragon::prelude::*;

type Help = Rc<dyn Fn() -> String>;

struct Source {
    root: usize,
    window: Dialog,
    help: Help,
    opens: bool,
}

thread_local! {
    static SOURCES: RefCell<Vec<Source>> = const { RefCell::new(Vec::new()) };
}

/// A window's help while it is open; dropping it takes the help away.
#[must_use = "the help goes as soon as this is dropped"]
pub struct Registered {
    root: usize,
}

impl Drop for Registered {
    fn drop(&mut self) {
        SOURCES.with_borrow_mut(|sources| sources.retain(|s| s.root != self.root));
    }
}

/// F1 in `window` says `help()`, the help of what has the focus in it, and F1 pressed twice opens
/// it followed by the list of commands.
pub fn register(window: Dialog, help: impl Fn() -> String + 'static) -> Registered {
    add(window, Rc::new(help), true)
}

/// F1 in `window` says `help()`, however often it is pressed: the window that F1 pressed twice
/// opens, which opens no second one over it.
pub fn register_said_only(window: Dialog, help: impl Fn() -> String + 'static) -> Registered {
    add(window, Rc::new(help), false)
}

fn add(window: Dialog, help: Help, opens: bool) -> Registered {
    let root = window.get_handle() as usize;
    SOURCES.with_borrow_mut(|sources| {
        sources.retain(|s| s.root != root);
        sources.push(Source {
            root,
            window,
            help,
            opens,
        });
    });
    Registered { root }
}

/// The help of the window `root`, if it has one: the window, the help of its focused element,
/// and whether a second press opens it.
pub fn of(root: usize) -> Option<(Dialog, String, bool)> {
    let found = SOURCES.with_borrow(|sources| {
        sources
            .iter()
            .find(|s| s.root == root)
            .map(|s| (s.window, s.help.clone(), s.opens))
    });
    // Read outside the borrow: a help may read a window that registers in turn.
    found.map(|(window, help, opens)| (window, help(), opens))
}

/// A control of a window, and its own help.
pub type ControlHelp<'a> = (&'a dyn WxWidget, fn() -> String);

/// The help of whichever of `controls` has the focus, each with its own; `window`'s, the help of
/// the window, when none of them has it.
pub fn of_focused(controls: &[ControlHelp], window: fn() -> String) -> String {
    controls
        .iter()
        .find(|(control, _)| control.has_focus())
        .map_or_else(window, |(_, help)| help())
}

/// Whether the window `root` has a help.
pub fn has(root: usize) -> bool {
    SOURCES.with_borrow(|sources| sources.iter().any(|s| s.root == root))
}
