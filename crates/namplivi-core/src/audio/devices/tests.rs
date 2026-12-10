use super::*;
use crate::text::{languages, with_locale};

/// The words for an ASIO driver, a WASAPI endpoint or a Windows device that `text` holds, in any
/// language the application speaks.
pub(crate) fn windows_words(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    [
        "asio",
        "wasapi",
        "windows",
        "driver",
        "pilote",
        "treiber",
        "controlador",
        "ドライバ",
    ]
    .into_iter()
    .filter(|word| lower.contains(word))
    .collect()
}

/// `texts()` in every language the application speaks.
pub(crate) fn in_every_language(texts: impl Fn() -> Vec<String>) -> Vec<(String, String)> {
    languages()
        .into_iter()
        .flat_map(|language| {
            with_locale(&language.code, &texts)
                .into_iter()
                .map(move |text| (language.code.clone(), text))
        })
        .collect()
}

fn device(name: &str, inputs: usize, outputs: usize) -> Device {
    Device {
        name: name.into(),
        inputs: (1..=inputs).map(|i| format!("Input {i}")).collect(),
        outputs: (1..=outputs).map(|i| format!("Output {i}")).collect(),
        sample_rates: vec![44_100, 48_000],
        buffer_sizes: vec![128, 512],
        current_rate: 48_000,
        preferred_frames: 512,
        error: String::new(),
    }
}

/// A MacBook's speakers and microphone, an interface that records and plays, and the aggregate
/// JUCE made to join two of them.
fn mac_devices() -> Vec<Device> {
    vec![
        device("MacBook Pro Speakers", 0, 2),
        device("Scarlett 2i2", 2, 2),
        device("_JucePrivateAggregateDevice_4242", 3, 2),
        device("MacBook Pro Microphone", 1, 0),
    ]
}

fn names(devices: Vec<&Device>) -> Vec<&str> {
    devices.into_iter().map(|d| d.name.as_str()).collect()
}

#[test]
fn on_the_mac_the_input_list_offers_only_the_devices_that_record() {
    let devices = mac_devices();
    assert_eq!(
        names(input_devices(Platform::Mac, &devices)),
        ["Scarlett 2i2", "MacBook Pro Microphone"]
    );
    assert_eq!(
        names(output_devices(Platform::Mac, &devices)),
        ["MacBook Pro Speakers", "Scarlett 2i2"]
    );
}

#[test]
fn on_windows_both_lists_are_every_asio_driver_even_one_that_did_not_load() {
    let failed = Device {
        name: "SSL ASIO Driver 1".into(),
        error: "No device is connected to the PC.".into(),
        ..Device::default()
    };
    let devices = vec![device("FlexASIO", 2, 2), failed];
    for list in [
        input_devices(Platform::Windows, &devices),
        output_devices(Platform::Windows, &devices),
    ] {
        assert_eq!(names(list), ["FlexASIO", "SSL ASIO Driver 1"]);
    }
}

#[test]
fn choosing_the_input_sets_the_output_on_the_same_device_when_it_plays() {
    let devices = mac_devices();
    let outputs = output_devices(Platform::Mac, &devices);
    assert_eq!(
        output_after_input("Scarlett 2i2", &outputs, "MacBook Pro Speakers").as_deref(),
        Some("Scarlett 2i2")
    );
    // The microphone does not play: the output chosen before stays.
    assert_eq!(
        output_after_input("MacBook Pro Microphone", &outputs, "Scarlett 2i2").as_deref(),
        Some("Scarlett 2i2")
    );
    // The output chosen before is gone: the first that plays.
    assert_eq!(
        output_after_input("MacBook Pro Microphone", &outputs, "Unplugged").as_deref(),
        Some("MacBook Pro Speakers")
    );
    assert_eq!(output_after_input("MacBook Pro Microphone", &[], ""), None);
}

#[test]
fn the_mac_window_has_two_device_lists_and_no_driver_panel_and_windows_keeps_its_own() {
    use Field::*;
    assert_eq!(
        fields(Platform::Mac),
        [
            InputDevice,
            OutputDevice,
            SampleRate,
            Period,
            InputChannel,
            LeftChannel,
            RightChannel
        ]
    );
    assert_eq!(
        fields(Platform::Windows),
        [
            Driver,
            DriverPanel,
            SampleRate,
            Period,
            InputChannel,
            WasapiOutput,
            LeftChannel,
            RightChannel
        ]
    );
}

/// Every text the window shows or says on a system.
fn window_texts(platform: Platform) -> Vec<String> {
    let failed = Device {
        name: "Scarlett 2i2".into(),
        error: "gone".into(),
        ..Device::default()
    };
    let mut texts: Vec<String> = fields(platform)
        .iter()
        .flat_map(|&field| [label(field), help(field, platform)])
        .collect();
    texts.extend([
        window_help(platform),
        refresh_help(platform),
        note(platform, None),
        note(platform, Some(&failed)),
    ]);
    texts
}

#[test]
fn no_text_of_the_mac_window_speaks_of_asio_wasapi_or_a_driver_in_any_language() {
    let spoken: Vec<_> = in_every_language(|| window_texts(Platform::Mac))
        .into_iter()
        .filter(|(_, text)| !windows_words(text).is_empty())
        .collect();
    assert!(spoken.is_empty(), "{spoken:#?}");
}

#[test]
fn the_mac_window_says_that_a_second_device_adds_latency() {
    let help = with_locale("fr", || help(Field::OutputDevice, Platform::Mac));
    assert_eq!(
        help,
        "Le périphérique où va le son. Un autre périphérique que celui d’entrée ajoute de la latence ; Namplivi garde les deux périphériques au même pas."
    );
}

#[test]
fn the_windows_window_keeps_its_texts() {
    let texts = with_locale("fr", || window_texts(Platform::Windows));
    for expected in [
        "Pilote AS&IO",
        "Pa&nneau du pilote…",
        "Le pilote ASIO, puis sa fréquence, la période demandée, le canal d’entrée, le périphérique de sortie et les canaux de sortie. F4 ou Alt+bas ouvre la liste. Le panneau du pilote règle le pilote lui-même. Appliquer utilise ces choix ; Annuler ferme la fenêtre.",
        "Le canal du pilote par lequel entre la guitare.",
        "Liste à nouveau les pilotes ASIO, pour une interface branchée ou un pilote installé depuis l’ouverture de la fenêtre.",
    ] {
        assert!(
            texts.iter().any(|t| t == expected),
            "{expected}\n{texts:#?}"
        );
    }
}
