//! "Tuner settings…": whether the tuner says the notes and bypasses the chain, its tone's
//! waveform and levels, its reference pitch and its detection, in one dialog. OK keeps them,
//! Cancel changes nothing.

use std::cell::Cell;
use std::rc::Rc;

use namplivi_core::text::{fill, t};
use namplivi_core::tuner::{
    BASE_DB, HYSTERESIS_MS, OCTAVE_ONE_DB, OCTAVE_TWO_DB, REFERENCE_HZ, Range, THRESHOLD_CENTS,
    TONE_DB, TunerSettings, Wave,
};
use wxdragon::prelude::*;

pub fn title() -> String {
    t("Tuner settings")
}

fn help() -> String {
    t(
        "The tuner's settings. OK keeps them and applies them at once, even while the tuner plays; Cancel changes nothing.",
    )
}

/// The dialog's labels, in order: the two check boxes, the waveform, the seven numbers.
fn label(i: usize) -> String {
    match i {
        0 => t("&Say the notes"),
        1 => t("&Bypass the chain while tuning"),
        2 => t("Tone &waveform"),
        3 => t("&Reference pitch of A4, in hertz"),
        4 => t("In-tune thr&eshold, in cents"),
        5 => t("Note &hold, in milliseconds"),
        6 => t("&Tone volume, in decibels"),
        7 => t("Base &note volume, in decibels"),
        8 => t("&First octave volume, in decibels"),
        _ => t("Second octave vo&lume, in decibels"),
    }
}

/// A control and its help, for F1.
type Helped<'a> = (&'a dyn WxWidget, fn() -> String);

/// A number field and what it sets.
struct Field {
    control: SpinCtrlDouble,
    range: Range,
    help: fn() -> String,
}

fn range_text(range: Range) -> String {
    fill(
        &t("From {0} to {1}."),
        &[&range.min.to_string(), &range.max.to_string()],
    )
}

/// Asks for the tuner's settings, `current` shown. `None` when the user cancels.
pub fn ask(parent: &Frame, current: &TunerSettings) -> Option<TunerSettings> {
    let dialog = Dialog::builder(parent, &title()).build();
    crate::window::answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let stretched = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right;

    let speech = CheckBox::builder(&panel).with_label(&label(0)).build();
    speech.set_value(current.speech);
    sizer.add(&speech, 0, SizerFlag::All, 8);
    let bypass = CheckBox::builder(&panel).with_label(&label(1)).build();
    bypass.set_value(current.bypass_chain);
    sizer.add(&bypass, 0, SizerFlag::All, 8);

    let wave_caption = StaticText::builder(&panel).with_label(&label(2)).build();
    let wave = Choice::builder(&panel).build();
    crate::platform::keep_drop_down_from_a_still_pointer(wave.get_handle());
    for kind in Wave::ALL {
        wave.append(&kind.name());
    }
    let at = Wave::ALL
        .iter()
        .position(|w| *w == current.wave)
        .unwrap_or(1);
    wave.set_selection(at as u32);
    sizer.add(&wave_caption, 0, SizerFlag::All, 8);
    sizer.add(&wave, 0, stretched, 8);

    let mut fields = Vec::new();
    let mut number = |label: String, range: Range, value: f64, help: fn() -> String| {
        let caption = StaticText::builder(&panel).with_label(&label).build();
        let control = SpinCtrlDouble::builder(&panel)
            .with_range(range.min, range.max)
            .build();
        control.set_increment(range.step);
        control.set_digits(if range.step < 1.0 { 1 } else { 0 });
        control.set_value(range.clamp(value));
        sizer.add(&caption, 0, SizerFlag::All, 8);
        sizer.add(&control, 0, stretched, 8);
        fields.push(Field {
            control,
            range,
            help,
        });
    };
    number(label(3), REFERENCE_HZ, current.reference_hz, || {
        fill(
            &t("The frequency of A4 the notes are counted from. {0}"),
            &[&range_text(REFERENCE_HZ)],
        )
    });
    number(label(4), THRESHOLD_CENTS, current.threshold_cents, || {
        fill(
            &t(
                "How close the note must be to count as in tune: there the tone two octaves up is heard whole, the one an octave up from eight times as far. {0}",
            ),
            &[&range_text(THRESHOLD_CENTS)],
        )
    });
    number(label(5), HYSTERESIS_MS, current.hysteresis_ms, || {
        fill(
            &t("How long a new note must hold before the tuner takes it. {0}"),
            &[&range_text(HYSTERESIS_MS)],
        )
    });
    number(label(6), TONE_DB, current.tone_db, || {
        fill(
            &t("The level of the whole tone. {0}"),
            &[&range_text(TONE_DB)],
        )
    });
    number(label(7), BASE_DB, current.base_db, || {
        fill(
            &t("The level of the tone at the note itself. {0}"),
            &[&range_text(BASE_DB)],
        )
    });
    number(label(8), OCTAVE_ONE_DB, current.octave_one_db, || {
        fill(
            &t("The level of the octave above, which grows as the note comes closer. {0}"),
            &[&range_text(OCTAVE_ONE_DB)],
        )
    });
    number(label(9), OCTAVE_TWO_DB, current.octave_two_db, || {
        fill(
            &t("The level of two octaves above, heard once the note is nearly in tune. {0}"),
            &[&range_text(OCTAVE_TWO_DB)],
        )
    });

    let ok = Button::builder(&panel)
        .with_id(ID_OK)
        .with_label(&t("&OK"))
        .build();
    let cancel = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("&Cancel"))
        .build();
    ok.set_default();
    dialog.set_escape_id(ID_CANCEL);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add(&ok, 0, SizerFlag::All, 8);
    buttons.add(&cancel, 0, SizerFlag::All, 8);
    sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight, 0);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer_and_fit(dialog_sizer, true);
    dialog.centre();

    let fields = Rc::new(fields);
    let speech_help = || t("Each note the tuner takes is said. Off, the tuner is heard only.");
    let bypass_help = || {
        t("While the tuner is on, you hear your guitar dry under the tone instead of the chain.")
    };
    let wave_help = || t("The waveform of the tuner's tone: Up and Down choose it.");
    let _help = {
        let fields = fields.clone();
        crate::help_keys::register(dialog, move || {
            let mut pairs: Vec<Helped> = vec![
                (&speech, speech_help),
                (&bypass, bypass_help),
                (&wave, wave_help),
            ];
            for field in fields.iter() {
                pairs.push((&field.control, field.help));
            }
            crate::help_keys::of_focused(&pairs, help)
        })
    };
    let accepted = Rc::new(Cell::new(false));
    {
        let accepted = accepted.clone();
        ok.on_click(move |event| {
            accepted.set(true);
            event.event.skip(true);
        });
    }
    speech.set_focus();
    let answer = dialog.show_modal();
    let wave_chosen = wave
        .get_selection()
        .and_then(|i| Wave::ALL.get(i as usize).copied())
        .unwrap_or(current.wave);
    let value = |i: usize| fields[i].range.clamp(fields[i].control.get_value());
    let chosen = TunerSettings {
        speech: speech.get_value(),
        bypass_chain: bypass.get_value(),
        wave: wave_chosen,
        reference_hz: value(0),
        threshold_cents: value(1),
        hysteresis_ms: value(2),
        tone_db: value(3),
        base_db: value(4),
        octave_one_db: value(5),
        octave_two_db: value(6),
    };
    dialog.destroy();
    (answer == ID_OK && accepted.get()).then_some(chosen)
}

#[cfg(test)]
mod tests {
    use crate::mnemonics::assert_unique_in_every_language;
    use namplivi_core::text::t;

    #[test]
    fn the_tuner_dialogs_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(|| {
            let mut labels: Vec<String> = (0..10).map(super::label).collect();
            labels.push(t("&OK"));
            labels.push(t("&Cancel"));
            labels
        });
    }
}
