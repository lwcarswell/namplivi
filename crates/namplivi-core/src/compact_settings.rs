//! The compact settings of a block, a lane or a section: its active settings, in the order of the
//! parameters pane, as one row of one control. Left and Right go from setting to setting, the
//! other keys change the current one's value within its descriptor's limits and steps: a box is
//! ticked by Up and cleared by Down, a choice goes through its values.

use crate::chain::Node;
use crate::parameters::{self, Descriptor, Kind};
use crate::settings::Settings;
use crate::text::t;

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub descriptor: &'static Descriptor,
    /// Its name alone: the unit is said with the value.
    pub name: String,
    pub value: f64,
}

/// How a setting is presented to the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    /// A slider, its value as text with its unit.
    Slider,
    CheckBox,
    /// A list of choices, its value the chosen one's name.
    Choice,
}

impl Setting {
    pub fn presentation(&self) -> Presentation {
        match self.descriptor.kind {
            Kind::Continuous | Kind::Whole => Presentation::Slider,
            Kind::Boolean => Presentation::CheckBox,
            Kind::Choice(_) => Presentation::Choice,
        }
    }

    /// The value as the reader says it: with its unit in the language's number format, or the
    /// choice's name.
    pub fn value_text(&self) -> String {
        match self.descriptor.kind {
            Kind::Choice(_) => self.descriptor.choice_label(self.value),
            _ => self.descriptor.format(self.value),
        }
    }

    pub fn checked(&self) -> bool {
        self.value != 0.0
    }
}

/// A key the control answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// Another setting is current.
    Moved,
    /// Left on the first setting, or Right on the last: nothing moved.
    AtAnEnd,
    /// The current setting took this value.
    Changed {
        descriptor: &'static Descriptor,
        value: f64,
    },
    /// The value was already at its limit.
    Unchanged,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompactSettings {
    settings: Vec<Setting>,
    current: usize,
}

/// The active settings of `node`, in the pane's order.
fn row(node: &Node) -> Vec<Setting> {
    parameters::for_node(node)
        .iter()
        .filter(|d| parameters::is_active(node, d))
        .map(|descriptor| Setting {
            descriptor,
            name: descriptor.name(),
            value: node.parameters.value(descriptor),
        })
        .collect()
}

impl CompactSettings {
    /// The settings of `node`, the first one current; `None` when it has none active.
    pub fn of(node: &Node) -> Option<CompactSettings> {
        let settings = row(node);
        (!settings.is_empty()).then_some(CompactSettings {
            settings,
            current: 0,
        })
    }

    /// Takes the values of `node`, the same element after a change: a setting that became active
    /// enters the row at its place, one that became inactive leaves it, and the current setting
    /// stays current.
    pub fn refresh(&mut self, node: &Node) {
        let current = self.current_setting().descriptor.id;
        let settings = row(node);
        if settings.is_empty() {
            return;
        }
        self.current = settings
            .iter()
            .position(|s| s.descriptor.id == current)
            .unwrap_or(self.current.min(settings.len() - 1));
        self.settings = settings;
    }

    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn current_setting(&self) -> &Setting {
        &self.settings[self.current]
    }

    /// Reads every setting's name again, in the language in use.
    pub fn relabel(&mut self) {
        for setting in &mut self.settings {
            setting.name = setting.descriptor.name();
        }
    }

    /// Makes the setting `id` current: `false` when it is not in the row.
    pub fn select(&mut self, id: &str) -> bool {
        match self.settings.iter().position(|s| s.descriptor.id == id) {
            Some(index) => {
                self.current = index;
                true
            }
            None => false,
        }
    }

    pub fn press(&mut self, key: Key) -> Outcome {
        let next = match key {
            Key::Left => self.current.checked_sub(1),
            Key::Right => Some(self.current + 1).filter(|n| *n < self.settings.len()),
            _ => return self.change(key),
        };
        match next {
            Some(next) => {
                self.current = next;
                Outcome::Moved
            }
            None => Outcome::AtAnEnd,
        }
    }

    fn change(&mut self, key: Key) -> Outcome {
        let setting = &mut self.settings[self.current];
        let d = setting.descriptor;
        let value = match key {
            Key::Up => d.step(setting.value, 1, false),
            Key::Down => d.step(setting.value, -1, false),
            Key::PageUp => d.step(setting.value, 1, true),
            Key::PageDown => d.step(setting.value, -1, true),
            Key::Home => d.minimum,
            Key::End => d.maximum,
            Key::Left | Key::Right => setting.value,
        };
        if value == setting.value {
            return Outcome::Unchanged;
        }
        setting.value = value;
        Outcome::Changed {
            descriptor: d,
            value,
        }
    }
}

/// The compact settings' key in the settings file.
const SETTING: &str = "compact_settings";

/// Whether the settings keep the compact settings on: off unless they say so.
pub fn enabled(settings: &Settings) -> bool {
    settings.value(SETTING) == Some("on")
}

pub fn set_enabled(settings: &mut Settings, on: bool) {
    settings.set_value(SETTING, if on { "on" } else { "off" });
}

/// The answer to the compact settings' command.
pub fn answer(on: bool) -> String {
    if on {
        t("Compact settings on.")
    } else {
        t("Compact settings off.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Node, Processor};
    use crate::parameters::{DELAY_MODE, OFFSET, PING_PONG};
    use crate::text::with_locale;

    fn names(settings: &CompactSettings) -> Vec<String> {
        settings.settings().iter().map(|s| s.name.clone()).collect()
    }

    fn set(node: &mut Node, id: &str, value: f64) {
        let descriptor = parameters::find(node, id).unwrap();
        node.parameters.set(descriptor, value);
    }

    /// A NAM block's row is its pane's: the five knobs, then the output mode; the knobs keep
    /// their keys, which stop at the row's ends and at the limits.
    #[test]
    fn a_nam_block_shows_its_pane_settings_whose_keys_stop_at_the_ends_and_at_the_limits() {
        with_locale("fr", || {
            let mut row = CompactSettings::of(&Node::block("amp")).unwrap();
            assert_eq!(
                names(&row),
                [
                    "Gain d’entrée",
                    "Volume de sortie",
                    "Basses",
                    "Médiums",
                    "Aigus",
                    "Mode de sortie NAM"
                ]
            );
            assert_eq!(row.current_setting().value_text(), "0 dB");
            assert_eq!(row.press(Key::Left), Outcome::AtAnEnd);
            assert_eq!(row.current(), 0);
            assert_eq!(row.press(Key::Right), Outcome::Moved);
            assert_eq!(row.press(Key::Right), Outcome::Moved);
            assert!(matches!(row.press(Key::Up), Outcome::Changed { value, .. } if value == 5.1));
            assert!(
                matches!(row.press(Key::PageDown), Outcome::Changed { value, .. } if value == 4.1)
            );
            assert!(matches!(row.press(Key::End), Outcome::Changed { value, .. } if value == 10.0));
            assert_eq!(row.press(Key::Up), Outcome::Unchanged);
            assert_eq!(row.current_setting().value_text(), "10");
            for _ in 0..3 {
                assert_eq!(row.press(Key::Right), Outcome::Moved);
            }
            assert_eq!(row.press(Key::Right), Outcome::AtAnEnd);
            assert_eq!(row.current(), 5);
            assert_eq!(row.current_setting().presentation(), Presentation::Choice);
            assert_eq!(row.current_setting().value_text(), "Brut");
        });
    }

    /// Up ticks a box and Down clears it; on a choice they go through the values, stopping at the
    /// first and the last.
    #[test]
    fn up_and_down_tick_and_clear_a_box_and_go_through_a_choice() {
        with_locale("fr", || {
            let mut lane = Node::lane("A", vec![]);
            let mut row = CompactSettings::of(&lane).unwrap();
            row.press(Key::Right);
            row.press(Key::Right);
            assert_eq!(row.current_setting().name, "Inverser la polarité");
            assert_eq!(row.current_setting().presentation(), Presentation::CheckBox);
            assert!(!row.current_setting().checked());
            assert_eq!(row.press(Key::Down), Outcome::Unchanged);
            let Outcome::Changed { descriptor, value } = row.press(Key::Up) else {
                panic!("Up ticks the box");
            };
            assert_eq!(value, 1.0);
            assert!(row.current_setting().checked());
            assert_eq!(row.press(Key::Up), Outcome::Unchanged);
            lane.parameters.set(descriptor, value);
            row.refresh(&lane);
            assert!(row.current_setting().checked());
            assert!(matches!(row.press(Key::Down), Outcome::Changed { value, .. } if value == 0.0));

            let mut row = CompactSettings::of(&Node::block_of(Processor::Delay, "d")).unwrap();
            assert_eq!(row.current_setting().value_text(), "Personnalisé");
            row.press(Key::Right);
            assert_eq!(row.current_setting().value_text(), "Normal");
            assert!(
                matches!(row.press(Key::Up), Outcome::Changed { value, .. } if value == PING_PONG)
            );
            assert_eq!(row.current_setting().value_text(), "Ping-pong");
            assert!(
                matches!(row.press(Key::Up), Outcome::Changed { value, .. } if value == OFFSET)
            );
            assert_eq!(row.press(Key::Up), Outcome::Unchanged);
            assert!(
                matches!(row.press(Key::Down), Outcome::Changed { value, .. } if value == PING_PONG)
            );
        });
    }

    /// A lane's pan is a slider named Pan, its value read with its side.
    #[test]
    fn a_lanes_pan_is_named_pan_and_read_with_its_side() {
        with_locale("fr", || {
            let mut lane = Node::lane("A", vec![]);
            let mut row = CompactSettings::of(&lane).unwrap();
            row.press(Key::Right);
            let pan = row.current_setting();
            assert_eq!(pan.name, "Panoramique");
            assert_eq!(pan.presentation(), Presentation::Slider);
            assert_eq!(pan.value_text(), "Centre");
            let Outcome::Changed { descriptor, value } = row.press(Key::PageDown) else {
                panic!("Page Down moves the pan");
            };
            lane.parameters.set(descriptor, value);
            row.refresh(&lane);
            assert_eq!(row.current_setting().value_text(), "10 % à gauche");
        });
    }

    /// Only the active settings are in the row: a delay's mode brings in the settings it makes
    /// act, at their place, and takes them out again, the current setting staying current.
    #[test]
    fn a_setting_enters_the_row_when_it_acts_and_leaves_it_when_it_stops() {
        with_locale("fr", || {
            let mut delay = Node::block_of(Processor::Delay, "d");
            let mut row = CompactSettings::of(&delay).unwrap();
            // The EQ and the loop model's drive and level always act, after the others.
            let tail = [
                "Coupe-bas des répétitions",
                "Coupe-haut des répétitions",
                "Fréquence du plateau grave",
                "Gain du plateau grave",
                "Fréquence de la bande médium",
                "Gain de la bande médium",
                "Largeur de la bande médium (Q)",
                "Fréquence du plateau aigu",
                "Gain du plateau aigu",
                "Gain d’entrée du modèle de boucle",
                "Niveau du modèle de boucle",
            ];
            let with_tail = |head: &[&str]| -> Vec<String> {
                head.iter()
                    .chain(tail.iter())
                    .map(|s| s.to_string())
                    .collect()
            };
            assert_eq!(
                names(&row),
                with_tail(&[
                    "Préréglage",
                    "Mode",
                    "Synchro au tempo",
                    "Durée",
                    "Réinjection",
                    "Mélange"
                ])
            );

            row.press(Key::Right);
            set(&mut delay, DELAY_MODE, PING_PONG);
            row.refresh(&delay);
            assert_eq!(
                names(&row),
                with_tail(&[
                    "Préréglage",
                    "Mode",
                    "Synchro au tempo",
                    "Durée",
                    "Réinjection",
                    "Mélange",
                    "Largeur",
                    "Premier écho à droite"
                ])
            );
            assert_eq!(row.current(), 1);
            assert_eq!(row.current_setting().value_text(), "Ping-pong");

            for _ in 0..4 {
                row.press(Key::Right);
            }
            set(&mut delay, DELAY_MODE, OFFSET);
            row.refresh(&delay);
            assert_eq!(
                names(&row),
                with_tail(&[
                    "Préréglage",
                    "Mode",
                    "Synchro au tempo",
                    "Durée",
                    "Réinjection",
                    "Mélange",
                    "Largeur",
                    "Écart",
                    "Droite en avance"
                ])
            );
            assert_eq!(row.current_setting().name, "Mélange");
        });
    }

    /// A section's row holds its one box.
    #[test]
    fn a_section_shows_its_latency_box() {
        with_locale("fr", || {
            let section = Node::section("par", vec![Node::lane("A", vec![])]);
            let row = CompactSettings::of(&section).unwrap();
            assert_eq!(names(&row), ["Compenser les différences de latence"]);
            assert!(row.current_setting().checked());
        });
    }
}
