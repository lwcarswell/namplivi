//! "Audio configuration…": the device, its sample rate, the requested period and the channels,
//! with the fields of the system (`namplivi_core::audio::devices::fields`). Windows: the ASIO
//! driver, its panel, and the output device, its outputs or a WASAPI endpoint. macOS: an input
//! device and an output device. Each choice is a native drop-down list. Controls are created in
//! reading order, each label just before the list it names.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use namplivi_core::audio::devices::{self, Field};
use namplivi_core::audio::{AudioConfiguration, Say, asio_period_choices, asio_rate_choices};
use namplivi_core::platform::Platform;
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

fn refresh_label() -> String {
    t("Re&fresh devices")
}

fn apply_label() -> String {
    t("&Apply")
}

/// Every label with a mnemonic on `platform`, in reading order.
#[cfg(test)]
fn labels(platform: Platform) -> Vec<String> {
    let mut labels: Vec<String> = devices::fields(platform)
        .iter()
        .map(|&field| devices::label(field))
        .collect();
    labels.extend([refresh_label(), apply_label()]);
    labels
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

/// What the lists offer for the devices chosen, and the rate and period they show chosen.
#[derive(Debug, Default, PartialEq)]
struct Offer {
    rates: Vec<u32>,
    rate: u32,
    periods: Vec<u32>,
    period: u32,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

/// What the devices offer once loaded: the rates and periods both the output device and the engine
/// accept, the output device's channels and the input device's. On Windows the two are one ASIO
/// driver. `rate` and `period`, the user's choices, show when the output device takes them;
/// otherwise its own current rate and preferred size do. Nothing is known of a driver that did not
/// load: it offers nothing.
fn offer(
    output: Option<&AsioDriver>,
    input: Option<&AsioDriver>,
    rate: Option<u32>,
    period: Option<u32>,
) -> Offer {
    let inputs = input
        .filter(|d| d.loaded())
        .map(|d| d.inputs.clone())
        .unwrap_or_default();
    let Some(driver) = output.filter(|d| d.loaded()) else {
        return Offer {
            inputs,
            ..Offer::default()
        };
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
        inputs,
        outputs: driver.outputs.clone(),
    }
}

/// The dialog's lists, and what fills them.
struct Lists {
    platform: Platform,
    note: StaticText,
    panel: Panel,
    /// Windows: the ASIO driver. macOS: the input device.
    device: Choice,
    /// macOS: the output device.
    output_device: Option<Choice>,
    /// Windows: the ASIO driver's own panel.
    driver_panel: Option<Button>,
    rate: Choice,
    period: Choice,
    input_channel: Choice,
    /// Windows: the ASIO driver's outputs first, then the WASAPI endpoints.
    output: Option<Choice>,
    left: Choice,
    right: Choice,
    devices: RefCell<Devices>,
    /// The names `device` and `output_device` show, in their order.
    device_names: RefCell<Vec<String>>,
    output_names: RefCell<Vec<String>>,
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
    fn named(&self, list: &Choice, names: &RefCell<Vec<String>>) -> Option<AsioDriver> {
        let name = names.borrow().get(list.get_selection()? as usize)?.clone();
        self.devices
            .borrow()
            .drivers
            .iter()
            .find(|d| d.name == name)
            .cloned()
    }

    /// Windows: the ASIO driver. macOS: the input device.
    fn input_device(&self) -> Option<AsioDriver> {
        self.named(&self.device, &self.device_names)
    }

    /// The device that plays: the ASIO driver itself on Windows.
    fn output_device(&self) -> Option<AsioDriver> {
        match &self.output_device {
            Some(list) => self.named(list, &self.output_names),
            None => self.input_device(),
        }
    }

    /// Fills the device lists, keeping the devices chosen when they are still there, the first
    /// otherwise.
    fn fill_devices(&self, devices: Devices, input: &str, output: &str) {
        let names = |list: Vec<&AsioDriver>| -> Vec<String> {
            list.into_iter().map(|d| d.name.clone()).collect()
        };
        *self.device_names.borrow_mut() =
            names(devices::input_devices(self.platform, &devices.drivers));
        *self.output_names.borrow_mut() =
            names(devices::output_devices(self.platform, &devices.drivers));
        fill_choice(&self.device, &self.device_names.borrow(), input);
        if let Some(list) = &self.output_device {
            fill_choice(list, &self.output_names.borrow(), output);
        }
        *self.devices.borrow_mut() = devices;
        self.fill_outputs();
    }

    /// Windows: fills the output list: the driver's outputs, then each endpoint. A configured
    /// endpoint that is not listed now stays offered, under its name, so that applying keeps it
    /// and its opening says it is absent.
    fn fill_outputs(&self) {
        let Some(output) = &self.output else {
            return;
        };
        let mut outputs = self.devices.borrow().wasapi_outputs.clone();
        let chosen = self.choice.borrow().wasapi_output.clone();
        if let Some(name) = chosen.as_ref().filter(|name| !outputs.contains(name)) {
            outputs.push(name.clone());
        }
        output.clear();
        output.append(&asio_outputs());
        for name in &outputs {
            output.append(&windows_output(name));
        }
        let at = outputs
            .iter()
            .position(|n| Some(n) == chosen.as_ref())
            .map_or(0, |i| i + 1);
        output.set_selection(at as u32);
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
        let at = self.output.as_ref()?.get_selection()?.checked_sub(1)?;
        self.outputs.borrow().get(at as usize).cloned()
    }

    /// Fills the lists that depend on the devices chosen with what they offer, the user's choices
    /// shown where they take them.
    fn follow(&self) {
        let (input, output) = (self.input_device(), self.output_device());
        let failed = [&output, &input]
            .into_iter()
            .flatten()
            .find(|d| !d.loaded());
        self.note.set_label(&devices::note(self.platform, failed));
        let choice = self.choice.borrow().clone();
        let offer = offer(
            output.as_ref(),
            input.as_ref(),
            choice.sample_rate,
            choice.requested_frames,
        );
        fill_numbers(&self.rate, &offer.rates, offer.rate);
        fill_numbers(&self.period, &offer.periods, offer.period);
        fill_texts(&self.input_channel, &offer.inputs, choice.input_channel);
        fill_texts(&self.left, &offer.outputs, choice.output_left);
        fill_texts(&self.right, &offer.outputs, choice.output_right);
        *self.rates.borrow_mut() = offer.rates;
        *self.periods.borrow_mut() = offer.periods;
        self.panel.layout();
    }

    /// Another device that plays keeps the channels chosen; its rate and period are the
    /// configuration's when it is the configuration's device, otherwise its own.
    fn output_changed(&self, original: &AudioConfiguration) {
        let output = self.output_device().map(|d| d.name).unwrap_or_default();
        {
            let mut choice = self.choice.borrow_mut();
            let configured = output == original.driver;
            choice.sample_rate = original.sample_rate.filter(|_| configured);
            choice.requested_frames = original.requested_frames.filter(|_| configured);
        }
        self.follow();
    }

    /// The configuration to apply, or why there is none: no device that plays. A rate or a period
    /// the device does not offer is its own; a channel list it does not fill keeps the channel
    /// chosen.
    fn chosen(&self) -> Result<AudioConfiguration, String> {
        let driver = self
            .output_device()
            .ok_or_else(|| Say::NoDriver.text(self.platform))?;
        let input = self.input_device().map(|d| d.name);
        let choice = self.choice.borrow();
        let channel = |list: &Choice, kept: u8| list.get_selection().map_or(kept, |at| at as u8);
        Ok(AudioConfiguration {
            input_device: input.filter(|name| *name != driver.name),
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

    /// The names the device lists show chosen.
    fn shown(&self) -> (String, String) {
        let at = |list: &Choice| list.get_string_selection().unwrap_or_default();
        let input = at(&self.device);
        let output = self.output_device.as_ref().map(at).unwrap_or_default();
        (input, output)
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
    let platform = crate::platform::current();
    let dialog = Dialog::builder(parent, &title())
        .with_size(560, 560)
        .build();
    crate::window::answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let note = StaticText::builder(&panel).with_label("").build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&note, 0, SizerFlag::All | SizerFlag::Expand, 8);
    // A list and its label, the label just before it.
    let labelled = |field: Field| {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let caption = StaticText::builder(&panel)
            .with_label(&devices::label(field))
            .build();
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
    // Each field of the system, in its order, and whether its control has the focus.
    type Focused = Box<dyn Fn() -> bool>;
    let mut controls: Vec<(Field, Focused)> = Vec::new();
    let (mut device, mut output_device, mut driver_panel, mut output) = (None, None, None, None);
    let (mut rate, mut period, mut input_channel, mut left, mut right) =
        (None, None, None, None, None);
    for &field in devices::fields(platform) {
        if field == Field::DriverPanel {
            let button = Button::builder(&panel)
                .with_label(&devices::label(field))
                .build();
            sizer.add(
                &button,
                0,
                SizerFlag::AlignRight | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
                8,
            );
            controls.push((field, Box::new(move || button.has_focus())));
            driver_panel = Some(button);
            continue;
        }
        let choice = labelled(field);
        controls.push((field, Box::new(move || choice.has_focus())));
        let slot = match field {
            Field::Driver | Field::InputDevice => &mut device,
            Field::OutputDevice => &mut output_device,
            Field::WasapiOutput => &mut output,
            Field::SampleRate => &mut rate,
            Field::Period => &mut period,
            Field::InputChannel => &mut input_channel,
            Field::LeftChannel => &mut left,
            Field::RightChannel => &mut right,
            Field::DriverPanel => unreachable!("a button"),
        };
        *slot = Some(choice);
    }
    let required = |choice: Option<Choice>| choice.expect("every system has this list");

    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    let refresh = Button::builder(&panel).with_label(&refresh_label()).build();
    let apply = Button::builder(&panel)
        .with_id(APPLY_ID)
        .with_label(&apply_label())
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
        platform,
        note,
        panel,
        device: required(device),
        output_device,
        driver_panel,
        rate: required(rate),
        period: required(period),
        input_channel: required(input_channel),
        output,
        left: required(left),
        right: required(right),
        devices: RefCell::new(Devices::default()),
        device_names: RefCell::new(Vec::new()),
        output_names: RefCell::new(Vec::new()),
        outputs: RefCell::new(Vec::new()),
        rates: RefCell::new(Vec::new()),
        periods: RefCell::new(Vec::new()),
        choice: RefCell::new(configuration.clone()),
    });
    let configured_input = configuration
        .input_device
        .clone()
        .unwrap_or_else(|| configuration.driver.clone());
    lists.fill_devices(devices.clone(), &configured_input, &configuration.driver);
    lists.follow();

    {
        // Windows: another driver. macOS: another input device, which sets the output device to
        // the same one when it plays; the output device can then be changed apart.
        let shown_lists = lists.clone();
        let original = configuration.clone();
        lists.device.on_selection_changed(move |_| {
            let lists = &shown_lists;
            if let Some(list) = &lists.output_device {
                let input = lists.input_device().map(|d| d.name).unwrap_or_default();
                let (_, before) = lists.shown();
                let devices = lists.devices.borrow().clone();
                let outputs = devices::output_devices(lists.platform, &devices.drivers);
                if let Some(output) = devices::output_after_input(&input, &outputs, &before) {
                    fill_choice(list, &lists.output_names.borrow(), &output);
                }
            }
            lists.output_changed(&original);
        });
    }
    if let Some(list) = lists.output_device {
        let shown_lists = lists.clone();
        let original = configuration.clone();
        list.on_selection_changed(move |_| shown_lists.output_changed(&original));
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
        if let Some(output) = lists.output {
            let shown_lists = lists.clone();
            output.on_selection_changed(move |_| {
                let lists = &shown_lists;
                lists.choice.borrow_mut().wasapi_output = lists.output_chosen();
                lists.follow_output();
            });
        }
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
    if let Some(button) = lists.driver_panel {
        let pending = pending.clone();
        let shown_panel = shown_panel.clone();
        let lists = lists.clone();
        let lister = lister.clone();
        button.on_click(move |_| {
            let Some(driver) = lists.input_device() else {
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
                    let (input, output) = lists.shown();
                    lists.fill_devices(devices, &input, &output);
                    lists.follow();
                }
                Err(error) => message(&dialog, &error),
            }
            refresh.enable(true);
            apply.enable(true);
            // On the button that opened the panel, or on the first list, read again.
            match lists.driver_panel.filter(|_| panel_closed) {
                Some(button) => button.set_focus(),
                None => lists.device.set_focus(),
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
    lists.device.set_focus();
    // Watches for a refreshed device list while the dialog is open.
    timer.start(REFRESH_MS, false);
    let _help = crate::help_keys::register(dialog, move || {
        if let Some((field, _)) = controls.iter().find(|(_, focused)| focused()) {
            devices::help(*field, platform)
        } else if refresh.has_focus() {
            devices::refresh_help(platform)
        } else if apply.has_focus() {
            apply_help()
        } else {
            devices::window_help(platform)
        }
    });
    dialog.show_modal();
    timer.stop();
    dialog.destroy();
    result.take()
}

/// Fills `choice` with `names`, `selected` chosen when it is there, the first otherwise.
fn fill_choice(choice: &Choice, names: &[String], selected: &str) {
    choice.clear();
    for name in names {
        choice.append(name);
    }
    if !names.is_empty() {
        let at = names.iter().position(|n| n == selected).unwrap_or(0);
        choice.set_selection(at as u32);
    }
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
        // macOS shows no mnemonic: only Windows's letters must differ.
        assert_unique_in_every_language(|| labels(Platform::Windows));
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
        let driver = flexasio();
        // The driver's own: its current rate and preferred size.
        assert_eq!(
            offer(Some(&driver), Some(&driver), None, None),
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
        let chosen = offer(Some(&driver), Some(&driver), Some(96_000), Some(4096));
        assert_eq!((chosen.rate, chosen.period), (96_000, 960));
    }

    #[test]
    fn two_devices_offer_the_inputs_of_one_and_the_outputs_rates_and_sizes_of_the_other() {
        let microphone = AsioDriver {
            name: "MacBook Pro Microphone".into(),
            inputs: vec!["Input 1".into()],
            ..AsioDriver::default()
        };
        let speakers = AsioDriver {
            name: "MacBook Pro Speakers".into(),
            inputs: Vec::new(),
            ..flexasio()
        };
        let offered = offer(Some(&speakers), Some(&microphone), None, None);
        assert_eq!(offered.inputs, ["Input 1"]);
        assert_eq!(offered.outputs, ["OUT 0", "OUT 1"]);
        assert_eq!((offered.rate, offered.period), (48_000, 960));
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
            offer(Some(&failed), Some(&failed), Some(48_000), Some(128)),
            Offer::default()
        );
        assert_eq!(offer(None, None, None, None), Offer::default());
        let note = namplivi_core::text::with_locale("fr", || {
            devices::note(Platform::Windows, Some(&failed))
        });
        assert!(
            note.ends_with("Ce pilote ne s’est pas chargé : No device is connected to the PC."),
            "{note}"
        );
    }
}
