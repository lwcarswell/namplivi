//! F1: one press says the help of the focused element; a second press on the same help within the
//! system's double-click time opens it, followed by every command, in a read-only text. The main
//! window gives the help of its elements; every other window of the application gives its own
//! through `help_keys`.

use namplivi_core::block_types::type_label;
use namplivi_core::chain::NodeKind;

use namplivi_core::dialog_keys::{self, DialogKey};
use namplivi_core::tabs::NUMBERED_TABS;

use super::*;
use crate::help_keys;

impl MainWindow {
    /// F1, pressed at `at` in the top-level window `root`: the main window, or one that has a help.
    pub(super) fn help_key(&self, root: usize, at: Instant) {
        if root == self.frame.get_handle() as usize {
            let help = self.focused_help();
            self.help_pressed(None, help, true, at);
        } else if let Some((window, help, opens)) = help_keys::of(root) {
            self.help_pressed(Some(window), help, opens, at);
        }
    }

    /// `help` said, or opened in the help window over `over` (the main window when `None`) when
    /// it is the second press of a pair and `opens`.
    fn help_pressed(&self, over: Option<Dialog>, help: String, opens: bool, at: Instant) {
        let press = self
            .help_presses
            .borrow_mut()
            .press(at, platform::double_click_time(), help);
        match press {
            HelpPress::Open(help) if opens => match over {
                None => self.open_help(&help),
                // Closing the help gives the focus back to the dialog's control that had it.
                Some(dialog) => {
                    let body = self.help_with_commands(&help);
                    self.modal(|| show_help_text(&dialog, &body));
                }
            },
            HelpPress::Say(help) | HelpPress::Open(help) => self.say_help(&help),
        }
    }

    /// Says `help` at once, at any announcement level, over a dialog too.
    fn say_help(&self, help: &str) {
        self.take_written();
        app_log::event(help);
        self.policy
            .borrow_mut()
            .help(help, self.now(), app_log::local_now());
        self.write_traces();
    }

    /// The Keyboard help command, from the menu, the button or the palette: the help of where the
    /// user is, opened at once.
    pub(super) fn show_help(&self) {
        let help = self.focused_help();
        self.open_help(&help);
    }

    /// `help` then every command, in the help window over the main window; closing it gives the
    /// focus back where it was.
    fn open_help(&self, help: &str) {
        let body = self.help_with_commands(help);
        let origin = self.origin();
        let setting = self.page().settings().focused_setting();
        let on_tabs = self.notebook.has_focus();
        self.modal(|| show_help_text(&self.frame, &body));
        if on_tabs {
            self.notebook.set_focus();
        } else if let Some(address) = setting {
            self.page().settings().focus_setting(address);
        } else {
            self.restore(origin);
        }
    }

    fn help_with_commands(&self, help: &str) -> String {
        self.with_situation(|situation| {
            help_text(&self.registry, help, |id| situation.available(id))
        })
    }

    /// The help of the main window's focused element: a setting, the help button, the input mode,
    /// the tabs, or the chain's selected block.
    fn focused_help(&self) -> String {
        let page = self.page();
        let setting = page
            .pane
            .focused_address()
            .filter(|_| page.pane.has_focus())
            .and_then(|address| {
                let session = self.session.borrow();
                let node = session.chain().node(address.node)?;
                parameters::find(node, address.id)
            });
        if let Some(descriptor) = setting {
            return parameters::setting_help(descriptor, self.registry.platform());
        }
        if page.compact.has_focus()
            && let Some(descriptor) = page.compact.current_descriptor()
        {
            return if page.compact.typing() {
                parameters::setting_help(descriptor, self.registry.platform())
            } else {
                parameters::compact_help(descriptor, self.registry.platform())
            };
        }
        if self.help_button.has_focus() {
            return command_help(CommandId::Help, crate::platform::current());
        }
        if page.input_mode_has_focus() {
            return t("Input mode of the plugin's instance: what it plays. Up and Down choose it.");
        }
        if self.notebook.has_focus() {
            let written = |id| {
                let chord = self.registry.get(id).chord.expect("a tab chord");
                chord.written(self.registry.platform())
            };
            let last = u8::try_from(NUMBERED_TABS).expect("nine tabs");
            return fill(
                &t(
                    "Tabs: Left and Right go from one tab to the other. {0}, and {1} to {2}, reach them from anywhere in the window.",
                ),
                &[
                    &written(CommandId::NextTab),
                    &written(CommandId::GoToTab(1)),
                    &written(CommandId::GoToTab(last)),
                ],
            );
        }
        let session = self.session.borrow();
        match session.selected() {
            Some(node) => {
                let kind = match node.kind {
                    NodeKind::Block => type_label(node.processor),
                    NodeKind::Section => t("Parallel"),
                    NodeKind::Lane => t("Lane"),
                };
                let name = node.name.clone();
                drop(session);
                self.with_situation(|situation| {
                    block_help(&self.registry, &name, &kind, |id| situation.available(id))
                })
            }
            None => {
                let platform = self.registry.platform();
                let tab = fill(
                    &t("Tab and {0}: the chain, the Keyboard help button, then the tabs."),
                    &[&DialogKey::PreviousControl.written(platform)],
                );
                let keys = match dialog_keys::menu_bar(platform) {
                    Some(menu_bar) => fill(
                        &t(
                            "Arrows: move through the chain; Right and Left open and close a branch. A checked block is active, an unchecked one is bypassed. {0} {1}: the menu bar.",
                        ),
                        &[&tab, &menu_bar],
                    ),
                    None => fill(
                        &t(
                            "Arrows: move through the chain; Right and Left open and close a branch. A checked block is active, an unchecked one is bypassed. {0}",
                        ),
                        &[&tab],
                    ),
                };
                format!("{} {keys}", t("Empty chain."))
            }
        }
    }
}

/// The help window: `body` over `parent`, read-only. F1 there says what it holds, and opens no
/// second help over it.
pub(crate) fn show_help_text(parent: &dyn WxWidget, body: &str) {
    show_text(
        parent,
        &plain(&command_label(CommandId::Help)),
        &t("&Help text"),
        body,
        &t("&Close"),
        TextHelp::SaidOnly,
    );
}

/// What F1 does in a read-only text window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextHelp {
    /// Says what the window holds; pressed twice, opens it in the help window.
    Opens,
    /// Says what the window holds, however often: the help window itself.
    SaidOnly,
}

/// What F1 says in a read-only text window.
pub(crate) fn text_window_help() -> String {
    fill(
        &t(
            "A read-only text: the arrows read it, Shift with the arrows selects, {0} copies. Escape closes the window.",
        ),
        &[&DialogKey::Copy.written(crate::platform::current())],
    )
}
