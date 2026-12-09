//! The interface's language changes while the application runs. Each part of a window that shows
//! translated text implements [`Relabel`], and the main window's `relabel` reaches every part it
//! holds: a part added later joins by implementing it and being listed there.

use wxdragon::prelude::*;

/// A part of a window that shows translated text.
pub trait Relabel {
    /// Reads every translated text the part shows again, in the language now in use, on the
    /// controls already there: none is recreated, so the focus, the selection and what is open
    /// stay as they were. What the user typed or named stays as it is.
    fn relabel(&self);
}

/// Gives `list` the items `labels`, its selection kept. Nothing changes when they are the same:
/// a list with the focus would make the screen reader read its value again.
pub fn relabel_choice(list: &Choice, labels: &[String]) {
    let same = list.get_count() as usize == labels.len()
        && labels
            .iter()
            .enumerate()
            .all(|(at, label)| list.get_string(at as u32).as_deref() == Some(label.as_str()));
    if same {
        return;
    }
    let selection = list.get_selection();
    list.clear();
    for label in labels {
        list.append(label);
    }
    if let Some(at) = selection {
        list.set_selection(at);
    }
}

/// Sets `label` on `control` only when it differs: an unchanged name is not announced again.
pub fn relabel_control(control: &dyn WxWidget, label: &str) {
    if control.get_label().as_deref() != Some(label) {
        control.set_label(label);
    }
}
