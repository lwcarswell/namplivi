//! "Audio configuration…": the ASIO driver, its sample rate, the requested period, the
//! channels and the output device. Each choice is a native drop-down list: F4 and Alt+Down open it, as Windows does.
//! Controls are created in reading order, each label just before the list it names.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use namplivi_core::audio::{AudioConfiguration, Say, asio_period_choices, asio_rate_choices};
use namplivi_core::text::{fill, t};
use wxdragon::prelude::*;
use wxdragon::timer::Timer;

use crate::engine::{AsioDriver, DeviceList, Devices, Lister};

const APPLY_ID: i32 = ID_HIGHEST + 500;
const REFRESH_MS: i32 = 50;
/// The answer of a driver's panel, once it is closed.
type PanelClosed = Receiver<Result<(), String>>;

pub fn title() -> String {
    t("Audio configuration")
}

/// The labels with a mnemonic, each named after the control it names.
struct Labels {
    asio: String,
    panel: String,
    rate: String,
    period: String,
    input_channel: String,
    output: String,
    left: String,
    right: String,
    refresh: String,
    apply: String,
}

impl Labels {
    fn new() -> Labels {
        Labels {
            asio: t("ASIO dri&ver"),
            panel: t("Driver control pa&nel…"),
            rate: t("Sample &rate in hertz"),
            period: t("Requested &period in samples"),
            input_channel: t("Input &channel"),
            output: t("&Output device"),
            left: t("&Left output channel"),
            right: t("Ri&ght output channel"),
            refresh: t("Re&fresh devices"),
            apply: t("&Apply"),
        }
    }

    /// Every label with a mnemonic, in reading order.
    #[cfg(test)]
    fn all(&self) -> [&str; 10] {
        [
            &self.asio,
            &self.panel,
            &self.rate,
            &self.period,
            &self.input_channel,
            &self.output,
            &self.left,
            &self.right,
            &self.refresh,
            &self.apply,
        ]
    }
}

/// What F1 says in the window, on a control without a help of its own.
fn help() -> String {
    t(
        "The ASIO driver, then its sample rate, the requested period, the input channel, the output device and the output channels; F4 or Alt+Down opens a list. The driver's control panel sets the driver itself. Apply uses these choices; Cancel closes the window.",
    )
}

fn asio_help() -> String {
    t(
        "The ASIO driver of the audio interface Namplivi plays through: its input, and its outputs unless the output device is a Windows one. The lists after it show what this driver offers; F4 or Alt+Down opens the list.",
    )
}

fn driver_panel_help() -> String {
    t(
        "Opens the driver's own control panel, which sets the driver itself. The lists are read again once it closes.",
    )
}

fn rate_help() -> String {
    t(
        "The sample rate the driver runs at. The chain always runs at 48 kHz: another rate is converted on the way in and out.",
    )
}

fn period_help() -> String {
    t(
        "How many samples the driver passes at a time: fewer give less latency, but more risk of dropouts. The driver may not take the size asked for.",
    )
}

fn input_channel_help() -> String {
    t("The driver's channel the guitar comes in on.")
}

fn output_help() -> String {
    t(
        "Where the sound goes: the ASIO driver's outputs, chosen in the two lists after this one, or a Windows output device such as a headset. A Windows output device adds latency; Namplivi keeps the two devices in step.",
    )
}

fn left_help() -> String {
    t("The driver's channel that plays the left side of the sound.")
}

fn right_help() -> String {
    t("The driver's channel that plays the right side of the sound.")
}

fn refresh_help() -> String {
    t(
        "Lists the ASIO drivers again, for an interface plugged in or a driver installed since the window opened.",
    )
}

fn apply_help() -> String {
    t("Uses these choices and closes the window.")
}

/// The output list's first item: the sound goes to the ASIO driver's own outputs.
fn asio_outputs() -> String {
    t("ASIO driver outputs")
}

/// A Windows output device as the output list shows it.
fn windows_output(name: &str) -> String {
    fill(&t("{0} (WASAPI)"), &[name])
}

/// What the note above the lists says for the ASIO driver chosen.
fn note(asio: Option<&AsioDriver>) -> String {
    let note = t(
        "The ASIO driver is the input and names its channels; the sound goes to its outputs or to a Windows output device. Capabilities are checked again when starting.",
    );
    match asio.filter(|d| !d.loaded()) {
        Some(driver) => format!(
            "{note} {}",
            fill(&t("This driver did not load: {0}"), &[&driver.error])
        ),
        None => note,
    }
}

/// What the lists offer for one driver, and the rate and period they show chosen.
#[derive(Debug, Default, PartialEq)]
struct Offer {
    rates: Vec<u32>,
    rate: u32,
    periods: Vec<u32>,
    period: u32,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

/// What `driver` offers once loaded: the rates and periods both it and the engine accept, and the
/// channels it names. `rate` and `period`, the user's choices, show when it takes them; otherwise
/// its own current rate and preferred size do. Nothing is known of a driver that did not load: it
/// offers nothing.
fn offer(driver: Option<&AsioDriver>, rate: Option<u32>, period: Option<u32>) -> Offer {
    let Some(driver) = driver.filter(|d| d.loaded()) else {
        return Offer::default();
    };
    let rates = asio_rate_choices(&driver.sample_rates);
    let periods = asio_period_choices(&driver.buffer_sizes);
    Offer {
        rate: rate
            .filter(|r| rates.contains(r))
            .unwrap_or(driver.current_rate),
        period: period
            .filter(|f| periods.contains(f))
            .unwrap_or(driver.preferred_frames),
        rates,
        periods,
        inputs: driver.inputs.clone(),
        outputs: driver.outputs.clone(),
    }
}

/// The dialog's lists, and what fills them.
struct Lists {
    note: StaticText,
    panel: Panel,
    asio: Choice,
    /// The ASIO driver's own panel.
    driver_panel: Button,
    rate: Choice,
    period: Choice,
    input_channel: Choice,
    /// The ASIO driver's outputs first, then the WASAPI endpoints.
    output: Choice,
    left: Choice,
    right: Choice,
    devices: RefCell<Devices>,
    /// The endpoints the output list shows after its first item, in its order.
    outputs: RefCell<Vec<String>>,
    /// The values the rate and period lists show, in their order.
    rates: RefCell<Vec<u32>>,
    periods: RefCell<Vec<u32>>,
    /// What the user chose, or the configuration held, list by list: a rate or a period `None`
    /// is the driver's own. Kept across drivers that do not offer it.
    choice: RefCell<AudioConfiguration>,
}

impl Lists {
    fn asio_driver(&self) -> Option<AsioDriver> {
        let at = self.asio.get_selection()? as usize;
        self.devices.borrow().drivers.get(at).cloned()
    }

    /// Fills the list of drivers, keeping the chosen one when it is still there, the first
    /// otherwise.
    fn fill_devices(&self, devices: Devices, asio: &str) {
        self.asio.clear();
        for driver in &devices.drivers {
            self.asio.append(&driver.name);
        }
        if !devices.drivers.is_empty() {
            let at = devices.drivers.iter().position(|d| d.name == asio);
            self.asio.set_selection(at.unwrap_or(0) as u32);
        }
        *self.devices.borrow_mut() = devices;
        self.fill_outputs();
    }

    /// Fills the output list: the driver's outputs, then each endpoint. A configured endpoint
    /// that is not listed now stays offered, under its name, so that applying keeps it and its
    /// opening says it is absent.
    fn fill_outputs(&self) {
        let mut outputs = self.devices.borrow().wasapi_outputs.clone();
        let chosen = self.choice.borrow().wasapi_output.clone();
        if let Some(name) = chosen.as_ref().filter(|name| !outputs.contains(name)) {
            outputs.push(name.clone());
        }
        self.output.clear();
        self.output.append(&asio_outputs());
        for name in &outputs {
            self.output.append(&windows_output(name));
        }
        let at = outputs
            .iter()
            .position(|n| Some(n) == chosen.as_ref())
            .map_or(0, |i| i + 1);
        self.output.set_selection(at as u32);
        *self.outputs.borrow_mut() = outputs;
        self.follow_output();
    }

    /// The driver's output channels count only for the driver's outputs.
    fn follow_output(&self) {
        let separate = self.choice.borrow().wasapi_output.is_some();
        self.left.enable(!separate);
        self.right.enable(!separate);
    }

    /// The endpoint the output list shows chosen, `None` for the driver's outputs.
    fn output_chosen(&self) -> Option<String> {
        let at = self.output.get_selection()?.checked_sub(1)?;
        self.outputs.borrow().get(at as usize).cloned()
    }

    /// Fills the lists that depend on the driver chosen with what it offers, the user's choices
    /// shown where it takes them.
    fn follow(&self) {
        let asio = self.asio_driver();
        self.note.set_label(&note(asio.as_ref()));
        let choice = self.choice.borrow().clone();
        let offer = offer(asio.as_ref(), choice.sample_rate, choice.requested_frames);
        fill_numbers(&self.rate, &offer.rates, offer.rate);
        fill_numbers(&self.period, &offer.periods, offer.period);
        fill_texts(&self.input_channel, &offer.inputs, choice.input_channel);
        fill_texts(&self.left, &offer.outputs, choice.output_left);
        fill_texts(&self.right, &offer.outputs, choice.output_right);
        *self.rates.borrow_mut() = offer.rates;
        *self.periods.borrow_mut() = offer.periods;
        self.panel.layout();
    }

    /// The configuration to apply, or why there is none: no driver listed. A rate or a period the
    /// driver does not offer is its own; a channel list it does not fill keeps the channel chosen.
    fn chosen(&self) -> Result<AudioConfiguration, String> {
        let driver = self.asio_driver().ok_or_else(|| Say::NoDriver.text())?;
        let choice = self.choice.borrow();
        let channel = |list: &Choice, kept: u8| list.get_selection().map_or(kept, |at| at as u8);
        Ok(AudioConfiguration {
            driver: driver.name,
            sample_rate: choice
                .sample_rate
                .filter(|r| self.rates.borrow().contains(r)),
            requested_frames: choice
                .requested_frames
                .filter(|f| self.periods.borrow().contains(f)),
            input_channel: channel(&self.input_channel, choice.input_channel),
            output_left: channel(&self.left, choice.output_left),
            output_right: channel(&self.right, choice.output_right),
            wasapi_output: self.output_chosen(),
        })
    }

    /// The rate and period become the driver's own: after its panel, which may have changed them.
    fn take_the_drivers_own(&self) {
        let mut choice = self.choice.borrow_mut();
        choice.sample_rate = None;
        choice.requested_frames = None;
    }
}

/// Shows the dialog over `parent`, with `devices` listed. Returns the configuration applied, or
/// `None` when the user cancels.
pub fn show(
    parent: &Frame,
    lister: &Lister,
    configuration: &AudioConfiguration,
    devices: &Devices,
) -> Option<AudioConfiguration> {
    let dialog = Dialog::builder(parent, &title())
        .with_size(560, 560)
        .build();
    crate::window::answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let labels = Labels::new();
    let note = StaticText::builder(&panel).with_label("").build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&note, 0, SizerFlag::All | SizerFlag::Expand, 8);
    // A list and its label, the label just before it.
    let labelled = |label: &str| {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let caption = StaticText::builder(&panel).with_label(label).build();
        let choice = Choice::builder(&panel).build();
        crate::platform::keep_drop_down_from_a_still_pointer(choice.get_handle());
        row.add(
            &caption,
            1,
            SizerFlag::AlignCenterVertical | SizerFlag::Right,
            8,
        );
        row.add(&choice, 2, SizerFlag::Expand, 0);
        sizer.add_sizer(
            &row,
            0,
            SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
            8,
        );
        choice
    };
    let asio = labelled(&labels.asio);
    let driver_panel = Button::builder(&panel).with_label(&labels.panel).build();
    sizer.add(
        &driver_panel,
        0,
        SizerFlag::AlignRight | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
        8,
    );
    let rate = labelled(&labels.rate);
    let period = labelled(&labels.period);
    let input_channel = labelled(&labels.input_channel);
    let output = labelled(&labels.output);
    let left = labelled(&labels.left);
    let right = labelled(&labels.right);

    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    let refresh = Button::builder(&panel).with_label(&labels.refresh).build();
    let apply = Button::builder(&panel)
        .with_id(APPLY_ID)
        .with_label(&labels.apply)
        .build();
    let cancel = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("Cancel"))
        .build();
    apply.set_default();
    dialog.set_escape_id(ID_CANCEL);
    buttons.add(&refresh, 0, SizerFlag::All, 4);
    buttons.add(&apply, 0, SizerFlag::All, 4);
    buttons.add(&cancel, 0, SizerFlag::All, 4);
    sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight | SizerFlag::All, 4);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer(dialog_sizer, true);

    let lists = Rc::new(Lists {
        note,
        panel,
        asio,
        driver_panel,
        rate,
        period,
        input_channel,
        output,
        left,
        right,
        devices: RefCell::new(Devices::default()),
        outputs: RefCell::new(Vec::new()),
        rates: RefCell::new(Vec::new()),
        periods: RefCell::new(Vec::new()),
        choice: RefCell::new(configuration.clone()),
    });
    lists.fill_devices(devices.clone(), &configuration.driver);
    lists.follow();

    // Another driver keeps the channels chosen; its rate and period are the configuration's when
    // it is the configuration's driver, otherwise its own.
    {
        let shown_lists = lists.clone();
        let original = configuration.clone();
        lists.asio.on_selection_changed(move |_| {
            let lists = &shown_lists;
            let asio = lists.asio_driver().map(|d| d.name).unwrap_or_default();
            {
                let mut choice = lists.choice.borrow_mut();
                let configured = asio == original.driver;
                choice.sample_rate = original.sample_rate.filter(|_| configured);
                choice.requested_frames = original.requested_frames.filter(|_| configured);
            }
            lists.follow();
        });
    }
    // Each list keeps what the user chose in it.
    {
        let shown_lists = lists.clone();
        lists.rate.on_selection_changed(move |_| {
            let lists = &shown_lists;
            let rate = at(&lists.rate, &lists.rates.borrow());
            lists.choice.borrow_mut().sample_rate = rate;
        });
        let shown_lists = lists.clone();
        lists.period.on_selection_changed(move |_| {
            let lists = &shown_lists;
            let period = at(&lists.period, &lists.periods.borrow());
            lists.choice.borrow_mut().requested_frames = period;
        });
        for (list, keep) in [
            (
                lists.input_channel,
                (|c, n| c.input_channel = n) as fn(&mut AudioConfiguration, u8),
            ),
            (lists.left, |c, n| c.output_left = n),
            (lists.right, |c, n| c.output_right = n),
        ] {
            let shown_lists = lists.clone();
            list.on_selection_changed(move |_| {
                if let Some(at) = list.get_selection() {
                    keep(&mut shown_lists.choice.borrow_mut(), at as u8);
                }
            });
        }
        let shown_lists = lists.clone();
        lists.output.on_selection_changed(move |_| {
            let lists = &shown_lists;
            lists.choice.borrow_mut().wasapi_output = lists.output_chosen();
            lists.follow_output();
        });
    }

    let result: Rc<RefCell<Option<AudioConfiguration>>> = Rc::new(RefCell::new(None));
    // The refreshed device list, until it arrives.
    let pending: Rc<RefCell<Option<DeviceList>>> = Rc::new(RefCell::new(None));
    // The driver's panel, open on the engine's thread until it answers.
    let shown_panel: Rc<RefCell<Option<PanelClosed>>> = Rc::new(RefCell::new(None));
    // The list read again after the panel: it shows the driver's settings as they are now, and
    // the focus goes back to the panel's button.
    let after_panel = Rc::new(Cell::new(false));
    let timer = Timer::new(&dialog);

    {
        let pending = pending.clone();
        let lister = lister.clone();
        refresh.on_click(move |_| {
            if pending.borrow().is_some() {
                return;
            }
            refresh.enable(false);
            apply.enable(false);
            *pending.borrow_mut() = Some(lister.list());
        });
    }
    {
        let pending = pending.clone();
        let shown_panel = shown_panel.clone();
        let lists = lists.clone();
        let lister = lister.clone();
        let button = lists.driver_panel;
        button.on_click(move |_| {
            let Some(driver) = lists.asio_driver() else {
                return;
            };
            if pending.borrow().is_some() || shown_panel.borrow().is_some() {
                return;
            }
            refresh.enable(false);
            apply.enable(false);
            *shown_panel.borrow_mut() = Some(lister.panel(&driver.name));
        });
    }
    {
        let pending = pending.clone();
        let shown_panel = shown_panel.clone();
        let after_panel = after_panel.clone();
        let lists = lists.clone();
        let lister = lister.clone();
        timer.on_tick(move |_| {
            let closed = shown_panel
                .borrow()
                .as_ref()
                .and_then(|r| r.try_recv().ok());
            if let Some(closed) = closed {
                shown_panel.borrow_mut().take();
                if let Err(error) = closed {
                    message(&dialog, &error);
                }
                after_panel.set(true);
                *pending.borrow_mut() = Some(lister.list());
            }
            let arrived = pending.borrow().as_ref().and_then(|r| r.try_recv().ok());
            let Some(arrived) = arrived else { return };
            pending.borrow_mut().take();
            let panel_closed = after_panel.replace(false);
            match arrived {
                Ok(devices) => {
                    if panel_closed {
                        lists.take_the_drivers_own();
                    }
                    let asio = lists.asio.get_string_selection().unwrap_or_default();
                    lists.fill_devices(devices, &asio);
                    lists.follow();
                }
                Err(error) => message(&dialog, &error),
            }
            refresh.enable(true);
            apply.enable(true);
            // On the button that opened the panel, or on the list of drivers read again.
            if panel_closed {
                lists.driver_panel.set_focus();
            } else {
                lists.asio.set_focus();
            }
        });
    }
    {
        let result = result.clone();
        let lists = lists.clone();
        apply.on_click(move |_| match lists.chosen() {
            Ok(applied) => {
                if applied.validate().is_ok() {
                    *result.borrow_mut() = Some(applied);
                    dialog.end_modal(ID_OK);
                }
            }
            Err(why) => message(&dialog, &why),
        });
    }

    dialog.centre();
    lists.asio.set_focus();
    // Watches for a refreshed device list while the dialog is open.
    timer.start(REFRESH_MS, false);
    let (asio, driver_panel, rate, period) =
        (lists.asio, lists.driver_panel, lists.rate, lists.period);
    let (input_channel, left, right) = (lists.input_channel, lists.left, lists.right);
    let output = lists.output;
    let _help = crate::help_keys::register(dialog, move || {
        crate::help_keys::of_focused(
            &[
                (&asio, asio_help),
                (&driver_panel, driver_panel_help),
                (&rate, rate_help),
                (&period, period_help),
                (&input_channel, input_channel_help),
                (&output, output_help),
                (&left, left_help),
                (&right, right_help),
                (&refresh, refresh_help),
                (&apply, apply_help),
            ],
            help,
        )
    });
    dialog.show_modal();
    timer.stop();
    dialog.destroy();
    result.take()
}

/// The value `choice` shows, among `values` in its order.
fn at(choice: &Choice, values: &[u32]) -> Option<u32> {
    values.get(choice.get_selection()? as usize).copied()
}

fn fill_numbers(choice: &Choice, values: &[u32], selected: u32) {
    choice.clear();
    for value in values {
        choice.append(&value.to_string());
    }
    if !values.is_empty() {
        let at = values.iter().position(|&v| v == selected).unwrap_or(0);
        choice.set_selection(at as u32);
    }
}

/// Fills `choice` with `names`, the one at `selected` chosen, the first when there is none.
fn fill_texts(choice: &Choice, names: &[String], selected: u8) {
    choice.clear();
    for name in names {
        choice.append(name);
    }
    if !names.is_empty() {
        let at = usize::from(selected).min(names.len() - 1);
        choice.set_selection(at as u32);
    }
}

fn message(parent: &Dialog, text: &str) {
    MessageDialog::builder(parent, text, &title())
        .with_style(MessageDialogStyle::OK)
        .build()
        .show_modal();
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    #[test]
    fn the_dialog_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(|| Labels::new().all().map(String::from).to_vec());
    }

    fn flexasio() -> AsioDriver {
        AsioDriver {
            name: "FlexASIO".into(),
            inputs: vec!["IN 0".into(), "IN 1".into()],
            outputs: vec!["OUT 0".into(), "OUT 1".into()],
            sample_rates: vec![44_100, 48_000, 96_000],
            buffer_sizes: vec![48, 256, 960, 4096],
            current_rate: 48_000,
            preferred_frames: 960,
            error: String::new(),
        }
    }

    #[test]
    fn a_driver_offers_what_it_and_the_engine_accept_its_own_settings_unless_chosen() {
        // The driver's own: its current rate and preferred size.
        assert_eq!(
            offer(Some(&flexasio()), None, None),
            Offer {
                rates: vec![44_100, 48_000, 96_000],
                rate: 48_000,
                periods: vec![48, 256, 960],
                period: 960,
                inputs: vec!["IN 0".into(), "IN 1".into()],
                outputs: vec!["OUT 0".into(), "OUT 1".into()],
            }
        );
        // The user's choices where the driver takes them, its own where it does not.
        let chosen = offer(Some(&flexasio()), Some(96_000), Some(4096));
        assert_eq!((chosen.rate, chosen.period), (96_000, 960));
    }

    #[test]
    fn a_driver_that_did_not_load_offers_nothing_and_no_driver_neither() {
        let failed = AsioDriver {
            name: "SSL ASIO Driver 1".into(),
            error: "No device is connected to the PC.".into(),
            ..AsioDriver::default()
        };
        // Neither the engine's bounds nor a usual list stand for what the driver would take.
        assert_eq!(
            offer(Some(&failed), Some(48_000), Some(128)),
            Offer::default()
        );
        assert_eq!(offer(None, None, None), Offer::default());
        let note = namplivi_core::text::with_locale("fr", || note(Some(&failed)));
        assert!(
            note.ends_with("Ce pilote ne s’est pas chargé : No device is connected to the PC."),
            "{note}"
        );
    }
}
