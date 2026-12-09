//! The NAM numeric meter's window (Ctrl+L): modeless, so the main window stays usable while it is
//! open.
//!
//! The window only shows and asks: what it says, and what each button does, belong to the main
//! window (`window::MainWindow::meter_action`), through [`Action`]. Its text is read in a
//! read-only multi-line field, line by line, and changes only when the report does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use namplivi_core::chord::Chord;
use namplivi_core::text::t;
use wxdragon::prelude::*;

/// What the user asked the meter window for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Cancel,
    Close,
    /// The meter's own command pressed in the meter: the main window, the meter left open.
    MainWindow,
}

pub fn title() -> String {
    t("NAM numeric meter")
}

/// The labels with a mnemonic.
struct Labels {
    details: String,
    start: String,
    cancel: String,
    close: String,
}

fn labels() -> Labels {
    Labels {
        details: t("NAM numeric meter &details"),
        start: t("&Measure two seconds"),
        cancel: t("Ca&ncel measurement"),
        close: t("&Close"),
    }
}

impl Labels {
    /// In reading order.
    #[cfg(test)]
    fn all(self) -> Vec<String> {
        vec![self.details, self.start, self.cancel, self.close]
    }
}

/// The window's controls, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Details,
    Start,
    Cancel,
    Close,
}

pub struct MeterWindow {
    pub dialog: Dialog,
    caption: StaticText,
    details: TextCtrl,
    start: Button,
    cancel: Button,
    close: Button,
    /// The control that had the focus last.
    left_on: Rc<Cell<Place>>,
    shown: RefCell<String>,
    _help: crate::help_keys::Registered,
}

/// What F1 says in the meter's window: what it measures, where, and what it reports.
fn help() -> String {
    use namplivi_core::meter::{self, Tap};
    [
        meter::window_help(),
        [Tap::EngineInput, Tap::NamInput, Tap::BlockOutput]
            .map(meter::tap_text)
            .join(" "),
        meter::progress_help(),
        meter::result_help(),
    ]
    .join(" ")
}

/// What F1 says on the meter's text: what it reports, point by point.
fn details_help() -> String {
    use namplivi_core::meter::{self, Tap};
    [
        t("The report of the last measurement, line by line, at three points."),
        [Tap::EngineInput, Tap::NamInput, Tap::BlockOutput]
            .map(|tap| format!("{}.", meter::tap_text(tap)))
            .join(" "),
        meter::result_help(),
    ]
    .join(" ")
}

fn cancel_help() -> String {
    t("Stops the measurement under way and leaves its state available for review.")
}

impl MeterWindow {
    /// Builds the window over `parent`, hidden until [`MeterWindow::show`]; `act` answers the
    /// user. `back` is the chord of the command that opens the meter, which leads back to the main
    /// window from it.
    pub fn open(
        parent: &dyn WxWidget,
        text: &str,
        back: Option<Chord>,
        act: impl Fn(Action) + 'static,
    ) -> Rc<Self> {
        let dialog = Dialog::builder(parent, &title())
            .with_size(820, 560)
            .build();
        let panel = Panel::builder(&dialog).build();
        panel.set_label("");
        let labels = labels();
        let caption = StaticText::builder(&panel)
            .with_label(&labels.details)
            .build();
        let details = TextCtrl::builder(&panel)
            .with_value(&text.replace('\n', "\r\n"))
            .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
            .build();
        let start = Button::builder(&panel).with_label(&labels.start).build();
        let cancel = Button::builder(&panel).with_label(&labels.cancel).build();
        let close = Button::builder(&panel).with_label(&labels.close).build();

        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&caption, 0, SizerFlag::All, 8);
        sizer.add(
            &details,
            1,
            SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
            8,
        );
        let buttons = BoxSizer::builder(Orientation::Horizontal).build();
        buttons.add(&start, 0, SizerFlag::All, 4);
        buttons.add(&cancel, 0, SizerFlag::All, 4);
        buttons.add(&close, 0, SizerFlag::All, 4);
        sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight | SizerFlag::All, 4);
        panel.set_sizer(sizer, true);
        let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
        dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
        dialog.set_sizer(dialog_sizer, true);

        let act: Rc<dyn Fn(Action)> = Rc::new(act);
        let a = act.clone();
        start.on_click(move |_| a(Action::Start));
        let a = act.clone();
        cancel.on_click(move |_| a(Action::Cancel));
        let a = act.clone();
        close.on_click(move |_| a(Action::Close));
        let a = act.clone();
        // Alt+F4 and the title bar's button: the same as Close, never a bare hide.
        dialog.on_close(move |_| a(Action::Close));
        crate::window::answer_emergency_mute(&dialog);
        // Escape wherever the focus is in the window. On each control, not by a char
        // hook: wxWidgets makes that hook from the physical keyboard only.
        let keys = |act: Rc<dyn Fn(Action)>| {
            move |event: WindowEventData| {
                if let WindowEventData::Keyboard(key) = &event {
                    let raw = &key.event;
                    let plain = !raw.control_down() && !raw.alt_down() && !raw.shift_down();
                    let chord = raw.get_key_code().and_then(|code| {
                        crate::window::chord_of(
                            code,
                            raw.control_down(),
                            raw.alt_down(),
                            raw.shift_down(),
                        )
                    });
                    if chord.is_some() && chord == back {
                        event.skip(false);
                        act(Action::MainWindow);
                        return;
                    }
                    match raw.get_key_code() {
                        Some(WXK_ESCAPE) if plain => {
                            event.skip(false);
                            act(Action::Close);
                            return;
                        }
                        _ => {}
                    }
                }
                event.skip(true);
            }
        };
        details.on_key_down(keys(act.clone()));
        start.on_key_down(keys(act.clone()));
        cancel.on_key_down(keys(act.clone()));
        close.on_key_down(keys(act.clone()));
        let left_on = Rc::new(Cell::new(Place::Details));
        let remember = |place: Place| {
            let left_on = left_on.clone();
            move |event: WindowEventData| {
                left_on.set(place);
                event.skip(true);
            }
        };
        details.on_set_focus(remember(Place::Details));
        start.on_set_focus(remember(Place::Start));
        cancel.on_set_focus(remember(Place::Cancel));
        close.on_set_focus(remember(Place::Close));

        let window = Rc::new(MeterWindow {
            dialog,
            caption,
            details,
            start,
            cancel,
            close,
            left_on,
            shown: RefCell::new(text.to_string()),
            _help: crate::help_keys::register(dialog, move || {
                crate::help_keys::of_focused(
                    &[
                        (&details, details_help),
                        (&start, namplivi_core::meter::progress_help),
                        (&cancel, cancel_help),
                    ],
                    help,
                )
            }),
        });
        window.dialog.centre();
        window
    }

    /// Shows the window, modeless, the focus at the start of its text.
    pub fn show(&self) {
        self.dialog.show(true);
        self.details.set_insertion_point(0);
        self.details.set_focus();
    }

    /// Shows `text` if it changed, the reading position kept, and enables the buttons as they
    /// may act. A button with the focus is never disabled: the focus would fall nowhere.
    pub fn present(&self, text: &str, can_start: bool, can_cancel: bool) {
        if *self.shown.borrow() != text {
            *self.shown.borrow_mut() = text.to_string();
            let at = self.details.get_insertion_point();
            self.details.change_value(&text.replace('\n', "\r\n"));
            self.details
                .set_insertion_point(at.min(self.details.get_last_position()));
        }
        self.start.enable(can_start || self.start.has_focus());
        self.cancel.enable(can_cancel || self.cancel.has_focus());
    }

    /// Brings the window forward, the focus on the control that had it last, or on the details,
    /// where the window opens, when that button has since been disabled.
    pub fn bring_forward(&self) {
        self.dialog.raise();
        match self.left_on.get() {
            Place::Start if self.start.is_enabled() => self.start.set_focus(),
            Place::Cancel if self.cancel.is_enabled() => self.cancel.set_focus(),
            Place::Close => self.close.set_focus(),
            _ => self.details.set_focus(),
        }
    }

    pub fn close(&self) {
        self.dialog.show(false);
        self.dialog.destroy();
    }
}

/// The report itself is written again in the new language at the next pulse, as
/// [`MeterWindow::present`] shows it.
impl crate::relabel::Relabel for MeterWindow {
    fn relabel(&self) {
        use crate::relabel::relabel_control;
        let labels = labels();
        relabel_control(&self.dialog, &title());
        relabel_control(&self.caption, &labels.details);
        relabel_control(&self.start, &labels.start);
        relabel_control(&self.cancel, &labels.cancel);
        relabel_control(&self.close, &labels.close);
        // The buttons take the width of their new words.
        self.dialog.layout();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    #[test]
    fn the_meter_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(|| labels().all());
    }
}
