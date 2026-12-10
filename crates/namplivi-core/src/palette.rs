//! The search palette (Ctrl+Shift+P): one field, one list. What is typed finds commands, or,
//! after a first `@`, `?` or `#`, blocks, help entries or the selected block's settings. Every
//! word must be found, case and accents ignored.
//!
//! The commands come from the registry, all of them, with the help's own text: a command added
//! to the registry is in the palette without a change here.

use crate::chain::{Chain, NodeId};
use crate::commands::{CommandId, Registry};
use crate::help::command_entry;
use crate::model::fold;
use crate::parameters::{self, Descriptor, Kind};
use crate::text::{command_label, fill, plain, t};

/// What the field starts with: the commands, the text selected so typing replaces it.
pub const INITIAL: &str = ">";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `>`, or no prefix.
    Commands,
    /// `@`
    Blocks,
    /// `?`
    Help,
    /// `#`
    Parameters,
}

/// The mode a query asks for, and the words to find. Spaces before the prefix do not count.
pub fn mode(query: &str) -> (Mode, &str) {
    let trimmed = query.trim_start();
    let mut chars = trimmed.chars();
    let mode = match chars.next() {
        Some('>') => Mode::Commands,
        Some('@') => Mode::Blocks,
        Some('?') => Mode::Help,
        Some('#') => Mode::Parameters,
        _ => return (Mode::Commands, trimmed),
    };
    (mode, chars.as_str())
}

/// What choosing an entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Run the command.
    Command(CommandId),
    /// Show the command's help.
    Help(CommandId),
    /// Select the block in the chain and go there.
    Block(NodeId),
    /// Go to the selected block's setting in the parameters pane.
    Parameter(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub target: Target,
    /// The list's text.
    pub label: String,
    /// What F1 shows for the entry; also searched.
    pub detail: String,
    /// An unavailable command can be read but not run.
    pub enabled: bool,
}

/// What the palette searches: the registry, the chain, and what the window knows of each
/// command.
pub struct Context<'a> {
    pub registry: &'a Registry,
    pub chain: &'a Chain,
    pub selection: Option<NodeId>,
    pub available: &'a dyn Fn(CommandId) -> bool,
    /// A setting that is on, or the choice made among radio commands.
    pub checked: &'a dyn Fn(CommandId) -> bool,
}

/// The entries `query` finds, in registry, chain or reading order.
pub fn search(context: &Context, query: &str) -> Vec<Entry> {
    let (mode, terms) = mode(query);
    let words: Vec<String> = terms.split_whitespace().map(fold).collect();
    candidates(context, mode)
        .into_iter()
        .filter(|entry| {
            let haystack = fold(&format!("{} {}", entry.label, entry.detail));
            words.iter().all(|word| haystack.contains(word.as_str()))
        })
        .collect()
}

fn candidates(context: &Context, mode: Mode) -> Vec<Entry> {
    match mode {
        Mode::Commands | Mode::Help => context
            .registry
            .commands()
            .iter()
            .map(|command| {
                let available = (context.available)(command.id);
                let mut label = plain(&command_label(command.id));
                if let Some(chord) = command.chord {
                    label.push_str(" — ");
                    label.push_str(&chord.written(context.registry.platform()));
                }
                if (context.checked)(command.id) {
                    label.push_str(" — ");
                    label.push_str(&t("selected setting"));
                }
                if !available {
                    label.push_str(" — ");
                    label.push_str(&t("Unavailable."));
                }
                let help = mode == Mode::Help;
                Entry {
                    target: if help {
                        Target::Help(command.id)
                    } else {
                        Target::Command(command.id)
                    },
                    label,
                    detail: command_entry(command, available, context.registry.platform()),
                    enabled: help || available,
                }
            })
            .collect(),
        Mode::Blocks => context
            .chain
            .nodes()
            .into_iter()
            .map(|node| {
                let mut names = vec![node.name.clone()];
                let mut at = context.chain.locate(node.id).and_then(|l| l.parent);
                while let Some(parent) = at {
                    let Some(parent_node) = context.chain.node(parent) else {
                        break;
                    };
                    names.insert(0, parent_node.name.clone());
                    at = context.chain.locate(parent).and_then(|l| l.parent);
                }
                Entry {
                    target: Target::Block(node.id),
                    label: names.join(" / "),
                    detail: t("Go to this block in the chain. Its identity and the structure stay unchanged."),
                    enabled: true,
                }
            })
            .collect(),
        Mode::Parameters => {
            let Some(node) = context.selection.and_then(|id| context.chain.node(id)) else {
                return Vec::new();
            };
            parameters::for_node(node)
                .iter()
                .map(|descriptor| Entry {
                    target: Target::Parameter(descriptor.id),
                    label: format!(
                        "{} — {}",
                        descriptor.label(),
                        value_text(descriptor, node.parameters.value(descriptor))
                    ),
                    detail: parameters::help_text(descriptor, context.registry.platform()),
                    // An inactive setting is greyed in the pane, where its entry would lead.
                    enabled: parameters::is_active(node, descriptor),
                })
                .collect()
        }
    }
}

/// A setting's value as its control shows it: on or off, the choice's name, or the number with
/// its unit.
fn value_text(descriptor: &Descriptor, value: f64) -> String {
    match descriptor.kind {
        Kind::Boolean if value == 0.0 => t("Off"),
        Kind::Boolean => t("On"),
        Kind::Choice(_) => descriptor.choice_label(value),
        Kind::Continuous | Kind::Whole => descriptor.format(value),
    }
}

/// The line that names the list: how many entries, or why there are none.
pub fn count_text(query: &str, found: usize) -> String {
    match (found, mode(query).0) {
        (0, Mode::Parameters) => t("No settings available for this block."),
        (0, _) => t("No results. Change the search."),
        (count, _) => fill(&t("Results: {0}."), &[&count.to_string()]),
    }
}

pub fn title() -> String {
    t("Search palette")
}

/// What the dialog says first, and F1 when no entry is selected.
pub fn instructions() -> String {
    t(
        "> commands; @ blocks; # settings of the selected block; ? help. Down or Tab: the results; Enter: open or run; F1: help on the selected result; Escape: back.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Node;
    use crate::commands::{Command, Menu, Scope};
    use crate::platform::Platform;
    use crate::text::with_locale;

    fn labels(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.label.as_str()).collect()
    }

    /// The standard registry over `chain`, every command available but `unavailable`, only
    /// `checked` ticked, in French.
    fn search_fr(
        chain: &Chain,
        selection: Option<NodeId>,
        unavailable: &[CommandId],
        checked: &[CommandId],
        query: &str,
    ) -> Vec<Entry> {
        let registry = Registry::standard(2, Platform::Windows);
        let available = |id: CommandId| !unavailable.contains(&id);
        let checked = |id: CommandId| checked.contains(&id);
        let context = Context {
            registry: &registry,
            chain,
            selection,
            available: &available,
            checked: &checked,
        };
        with_locale("fr", || search(&context, query))
    }

    #[test]
    fn the_mode_is_the_first_character_after_the_spaces() {
        assert_eq!(mode(""), (Mode::Commands, ""));
        assert_eq!(mode(">son"), (Mode::Commands, "son"));
        assert_eq!(mode("reverb"), (Mode::Commands, "reverb"));
        assert_eq!(mode("  @ampli"), (Mode::Blocks, "ampli"));
        assert_eq!(mode("?aide"), (Mode::Help, "aide"));
        assert_eq!(mode("#gain"), (Mode::Parameters, "gain"));
    }

    #[test]
    fn every_command_of_the_registry_is_found_with_nothing_typed() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[], &[], INITIAL);
        let registry = Registry::standard(2, Platform::Windows);
        assert_eq!(found.len(), registry.commands().len());
        let targets: Vec<Target> = found.iter().map(|e| e.target).collect();
        let expected: Vec<Target> = registry
            .commands()
            .iter()
            .map(|c| Target::Command(c.id))
            .collect();
        assert_eq!(targets, expected);
    }

    #[test]
    fn the_tab_commands_are_found_with_their_chords() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[], &[], "onglet");
        let mut expected = vec![
            // Its help speaks of the local tab, and the help is searched too.
            "Coupure d’urgence — Ctrl+Maj+Espace".to_string(),
            "Onglet suivant — Ctrl+Tab".to_string(),
            "Onglet précédent — Ctrl+Maj+Tab".to_string(),
        ];
        expected.extend((1..=9).map(|n| format!("Onglet {n} — Ctrl+{n}")));
        expected.push("Fermer l’onglet — Ctrl+F4".to_string());
        assert_eq!(labels(&found), expected);
    }

    #[test]
    fn the_tone3000_commands_are_found_with_their_chord() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[], &[], "tone3000");
        assert_eq!(
            labels(&found),
            [
                "Parcourir TONE3000… — Ctrl+Maj+T",
                "Se déconnecter de TONE3000",
                "Ouvrir le dossier des modèles",
                "Ouvrir le dossier des réponses impulsionnelles"
            ]
        );
    }

    /// The palette reads Ctrl+R with one label, and offers Ctrl+Shift+I only on a NAM block that
    /// has an impulse response, as `Situation` decides.
    #[test]
    fn the_palette_offers_removing_the_impulse_response_only_where_there_is_one() {
        use crate::availability::Situation;
        use crate::impulse::ImpulseResponseAsset;
        use crate::session::Session;
        use crate::tabs::Tabs;
        let amp = Node::block("amp");
        let id = amp.id;
        let mut session = Session::new(Chain::new(vec![amp]).unwrap());
        let found = |session: &Session| {
            let tabs: Tabs<()> = Tabs::new("Song", session.clone());
            let situation = Situation {
                tabs: &tabs,
                signed_in: false,
                meter_open: false,
                update: crate::updates::UpdateState::Idle,
                features: None,
            };
            let registry = Registry::standard(2, Platform::Windows);
            let available = |id: CommandId| situation.available(id);
            let context = Context {
                registry: &registry,
                chain: session.chain(),
                selection: session.selection(),
                available: &available,
                checked: &|_| false,
            };
            with_locale("fr", || {
                // Other commands speak of impulse responses: only the block's two are asked here.
                search(&context, "réponse impulsionnelle")
                    .into_iter()
                    .map(|e| e.label)
                    .filter(|label| label.contains("impulsionnelle") && label.contains("Ctrl+"))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            found(&session),
            [
                "Choisir une réponse impulsionnelle… — Ctrl+R",
                "Retirer la réponse impulsionnelle — Ctrl+Maj+I — Indisponible.",
            ]
        );
        let response = ImpulseResponseAsset {
            path: "cab.wav".to_string(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 4800,
            cabinet: true,
        };
        assert!(session.set_impulse_response(id, Some(response)));
        assert_eq!(
            found(&session),
            [
                "Choisir une réponse impulsionnelle… — Ctrl+R",
                "Retirer la réponse impulsionnelle — Ctrl+Maj+I",
            ]
        );
    }

    #[test]
    fn a_command_added_to_a_registry_is_found_without_a_palette_change() {
        let registry = Registry::new(
            vec![
                Command::new(CommandId::Exit, Menu::File, Scope::Everywhere),
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).chord("F1"),
            ],
            Platform::Windows,
        )
        .unwrap();
        let chain = Chain::empty();
        let context = Context {
            registry: &registry,
            chain: &chain,
            selection: None,
            available: &|_| true,
            checked: &|_| false,
        };
        let found = with_locale("fr", || search(&context, ""));
        assert_eq!(labels(&found), ["Quitter", "Aide clavier — F1"]);
    }

    #[test]
    fn every_word_is_required_whatever_its_case_and_accents() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[], &[], "coupure URGENCE");
        assert_eq!(labels(&found), ["Coupure d’urgence — Ctrl+Maj+Espace"]);
        assert_eq!(found[0].target, Target::Command(CommandId::EmergencyMute));
        // Accents typed or not: "reverberation" finds "réverbération".
        let found = search_fr(&chain, None, &[], &[], ">AJOUTER reverberation");
        assert_eq!(labels(&found), ["Ajouter une réverbération… — Ctrl+Maj+R"]);
        assert!(search_fr(&chain, None, &[], &[], "coupure urgence bloc").is_empty());
        let found = search_fr(&chain, None, &[], &[], "reverb");
        assert_eq!(labels(&found), ["Ajouter une réverbération… — Ctrl+Maj+R"]);
    }

    #[test]
    fn the_detail_is_the_help_of_the_command_and_is_searched_too() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[], &[], "sans fondu");
        assert_eq!(labels(&found), ["Coupure d’urgence — Ctrl+Maj+Espace"]);
        let registry = Registry::standard(2, Platform::Windows);
        let expected = with_locale("fr", || {
            command_entry(
                registry.get(CommandId::EmergencyMute),
                true,
                Platform::Windows,
            )
        });
        assert_eq!(found[0].detail, expected);
        assert!(
            found[0]
                .detail
                .starts_with("Coupure d’urgence — Ctrl+Maj+Espace, aussi hors de la fenêtre"),
            "{}",
            found[0].detail
        );
    }

    #[test]
    fn an_unavailable_command_is_read_but_not_run_and_its_help_still_opens() {
        let chain = Chain::empty();
        let found = search_fr(&chain, None, &[CommandId::Rename], &[], "renommer");
        assert_eq!(labels(&found), ["Renommer… — F2 — Indisponible."]);
        assert!(!found[0].enabled);
        assert!(
            found[0].detail.contains("Indisponible."),
            "{}",
            found[0].detail
        );
        let help = search_fr(&chain, None, &[CommandId::Rename], &[], "?renommer");
        assert_eq!(labels(&help), ["Renommer… — F2 — Indisponible."]);
        assert_eq!(help[0].target, Target::Help(CommandId::Rename));
        assert!(help[0].enabled);
    }

    #[test]
    fn a_ticked_setting_says_so() {
        let chain = Chain::empty();
        let normal = CommandId::Verbosity(crate::announcements::Verbosity::Normal);
        let found = search_fr(&chain, None, &[], &[normal], "annonces normal");
        assert_eq!(labels(&found), ["Annonces : Normal — réglage sélectionné"]);
    }

    #[test]
    fn the_palette_itself_and_the_emergency_commands_are_there() {
        let chain = Chain::empty();
        for (query, id, label) in [
            (
                "palette recherche",
                CommandId::Palette,
                "Palette de recherche… — Ctrl+Maj+P",
            ),
            (
                "coupure",
                CommandId::EmergencyMute,
                "Coupure d’urgence — Ctrl+Maj+Espace",
            ),
        ] {
            let found = search_fr(&chain, None, &[], &[], query);
            let entry = found
                .iter()
                .find(|e| e.target == Target::Command(id))
                .unwrap_or_else(|| panic!("{query}: {:?}", labels(&found)));
            assert_eq!(entry.label, label);
            assert!(entry.enabled);
        }
    }

    fn parallel_chain() -> (Chain, NodeId, NodeId) {
        let amp = Node::block("Ampli");
        let amp_id = amp.id;
        let reverb = Node::block("Réverbe");
        let reverb_id = reverb.id;
        let chain = Chain::new(vec![
            Node::block("Entrée"),
            Node::section(
                "Parallèle",
                vec![
                    Node::lane("Voie 1", vec![amp]),
                    Node::lane("Voie 2", vec![reverb]),
                ],
            ),
        ])
        .unwrap();
        (chain, amp_id, reverb_id)
    }

    #[test]
    fn at_finds_the_blocks_by_their_path_in_chain_order() {
        let (chain, amp, reverb) = parallel_chain();
        let found = search_fr(&chain, None, &[], &[], "@");
        assert_eq!(
            labels(&found),
            [
                "Entrée",
                "Parallèle",
                "Parallèle / Voie 1",
                "Parallèle / Voie 1 / Ampli",
                "Parallèle / Voie 2",
                "Parallèle / Voie 2 / Réverbe"
            ]
        );
        assert!(found.iter().all(|e| e.enabled));
        let found = search_fr(&chain, None, &[], &[], "@ reverbe");
        assert_eq!(labels(&found), ["Parallèle / Voie 2 / Réverbe"]);
        assert_eq!(found[0].target, Target::Block(reverb));
        let found = search_fr(&chain, None, &[], &[], "@voie 1");
        assert_eq!(found.last().map(|e| e.target), Some(Target::Block(amp)));
    }

    #[test]
    fn hash_lists_the_selected_blocks_settings_with_their_values() {
        let (chain, amp, _) = parallel_chain();
        let found = search_fr(&chain, Some(amp), &[], &[], "#");
        assert_eq!(
            labels(&found),
            [
                "Gain d’entrée, décibels — 0 dB",
                "Volume de sortie, décibels — 0 dB",
                "Basses — 5",
                "Médiums — 5",
                "Aigus — 5",
                "Mode de sortie NAM — Brut",
            ]
        );
        let found = search_fr(&chain, Some(amp), &[], &[], "#volume sortie");
        assert_eq!(labels(&found), ["Volume de sortie, décibels — 0 dB"]);
        assert_eq!(found[0].target, Target::Parameter(parameters::OUTPUT_GAIN));
        assert!(
            found[0]
                .detail
                .starts_with("Haut et Bas changent la valeur de 0,1 dB"),
            "{}",
            found[0].detail
        );
    }

    #[test]
    fn hash_names_a_lanes_gain_its_volume() {
        let (chain, _, _) = parallel_chain();
        let lane = chain.roots()[1].children[0].id;
        let found = search_fr(&chain, Some(lane), &[], &[], "#volume");
        assert_eq!(labels(&found), ["Volume de la voie, décibels — 0 dB"]);
        assert_eq!(found[0].target, Target::Parameter(parameters::GAIN));
    }

    #[test]
    fn hash_without_a_block_with_settings_finds_nothing_and_says_why() {
        let (chain, _, _) = parallel_chain();
        assert!(search_fr(&chain, None, &[], &[], "#").is_empty());
        // A section has a setting of its own: its compensation.
        let section = chain.roots()[1].id;
        let found = search_fr(&chain, Some(section), &[], &[], "#");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].target, Target::Parameter(parameters::COMPENSATE));
        with_locale("fr", || {
            assert_eq!(
                count_text("#gain", 0),
                "Aucun paramètre disponible pour ce bloc."
            );
            assert_eq!(
                count_text(">xyz", 0),
                "Aucun résultat. Modifiez la recherche."
            );
            assert_eq!(count_text("@", 3), "Résultats : 3.");
        });
    }

    #[test]
    fn on_a_mac_the_palette_writes_the_chords_as_apple_does() {
        let registry = Registry::standard(2, Platform::Mac);
        let chain = Chain::new(Vec::new()).unwrap();
        let context = Context {
            registry: &registry,
            chain: &chain,
            selection: None,
            available: &|_| true,
            checked: &|_| false,
        };
        let entries = with_locale("en", || search(&context, ""));
        let load = entries
            .iter()
            .find(|e| e.target == Target::Command(CommandId::LoadModel))
            .expect("the model browser's entry");
        assert!(load.label.ends_with(" — Control-M"), "{}", load.label);
        for entry in &entries {
            for text in [&entry.label, &entry.detail] {
                assert!(
                    !text
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word == "Ctrl" || word == "Alt"),
                    "{text}"
                );
            }
        }
    }
}
