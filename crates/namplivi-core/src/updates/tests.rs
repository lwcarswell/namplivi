//! The updates' own rules, on the simulated port: the start, the command, the version answered
//! No, the installation that failed.

use std::collections::HashSet;
#[cfg(windows)]
use std::path::Path;

use super::*;
use crate::about::VERSION;
use crate::settings::Settings;
use crate::text::with_locale;

fn on(state: &str) -> Updates {
    Updates::new(Some(Box::new(SimulatedUpdates::parse(state).unwrap())))
}

fn calls(updates: &mut Updates) -> Vec<UpdateCall> {
    updates.simulation().unwrap().calls().to_vec()
}

/// The start's question, its answer, and the offer the window then makes.
fn start_and_answer(updates: &mut Updates, settings: &mut Settings) -> Vec<Step> {
    let mut steps = updates.start(settings);
    steps.extend(updates.poll(settings));
    steps
}

#[test]
fn at_the_start_without_network_nothing_is_offered_and_only_the_log_says_why() {
    let (mut updates, mut settings) = (on("network=none"), Settings::default());
    let steps = start_and_answer(&mut updates, &mut settings);
    assert_eq!(steps[0], Step::AskedAtStart);
    assert!(
        matches!(&steps[1], Step::Answered(Answer::NoAnswer { reason }) if reason.contains("no network"))
    );
    assert!(steps[1].log_line().starts_with("update: no answer: "));
    assert_eq!(steps.len(), 2);
    assert!(!updates.waits());
    assert_eq!(updates.offer(&mut settings, false), []);
    assert_eq!(calls(&mut updates), [UpdateCall::Question]);
    assert_eq!(settings, Settings::default());
}

#[test]
fn at_the_start_up_to_date_nothing_is_offered() {
    let (mut updates, mut settings) = (on(""), Settings::default());
    let steps = start_and_answer(&mut updates, &mut settings);
    assert!(matches!(steps[1], Step::Answered(Answer::UpToDate { .. })));
    assert!(!updates.waits());
    assert_eq!(calls(&mut updates), [UpdateCall::Question]);
}

#[test]
fn a_later_version_found_at_the_start_is_offered_by_the_flow() {
    let (mut updates, mut settings) = (on("newer=9.0.0,flow=open"), Settings::default());
    start_and_answer(&mut updates, &mut settings);
    assert!(updates.waits());
    assert_eq!(
        updates.offer(&mut settings, false),
        [Step::Offered("9.0.0".to_string())]
    );
    assert_eq!(updates.state(), UpdateState::Running);
    assert_eq!(
        calls(&mut updates),
        [UpdateCall::Question, UpdateCall::Flow(Asked::AtStart)]
    );
}

#[test]
fn the_offer_never_comes_while_the_sound_plays_and_comes_at_the_next_start() {
    let (mut updates, mut settings) = (on("newer=9.0.0"), Settings::default());
    start_and_answer(&mut updates, &mut settings);
    assert_eq!(
        updates.offer(&mut settings, true),
        [Step::NotOfferedWhilePlaying("9.0.0".to_string())]
    );
    assert!(!updates.waits());
    assert_eq!(calls(&mut updates), [UpdateCall::Question]);
    let mut next = on("newer=9.0.0");
    start_and_answer(&mut next, &mut settings);
    assert!(next.waits(), "not remembered as offered");
}

#[test]
fn a_version_answered_no_is_not_offered_at_the_next_start_and_the_following_one_is() {
    let mut settings = Settings::default();
    let mut updates = on("newer=9.0.0,flow=declined");
    start_and_answer(&mut updates, &mut settings);
    let offered = updates.offer(&mut settings, false);
    assert!(offered[0].remembers());
    assert_eq!(updates.poll(&mut settings), [Step::FlowOver]);
    assert_eq!(updates.state(), UpdateState::Idle);
    // The settings are what the data folder keeps between two runs.
    let mut settings = Settings::parse(&settings.to_text());

    let mut next = on("newer=9.0.0");
    let steps = start_and_answer(&mut next, &mut settings);
    assert_eq!(steps.last(), Some(&Step::Silenced("9.0.0".to_string())));
    assert!(!next.waits());

    let mut later = on("newer=9.1.0");
    start_and_answer(&mut later, &mut settings);
    assert!(later.waits());
}

#[test]
fn the_command_offers_even_a_version_answered_no() {
    let mut settings = Settings::default();
    let mut updates = on("newer=9.0.0");
    start_and_answer(&mut updates, &mut settings);
    updates.offer(&mut settings, false);
    updates.poll(&mut settings);

    let mut next = on("newer=9.0.0,flow=open");
    start_and_answer(&mut next, &mut settings);
    assert_eq!(next.on_demand(), [Step::AskedOnDemand]);
    assert_eq!(
        calls(&mut next),
        [UpdateCall::Question, UpdateCall::Flow(Asked::OnDemand)]
    );
}

#[test]
fn the_command_starts_the_flow_whatever_the_start_found_and_once_at_a_time() {
    let mut settings = Settings::default();
    let mut updates = on("newer=9.0.0,flow=open");
    updates.start(&mut settings);
    assert_eq!(updates.on_demand(), [Step::AskedOnDemand]);
    assert_eq!(updates.state(), UpdateState::Running);
    // The start's answer, arriving now, is the flow's business.
    assert_eq!(updates.poll(&mut settings), []);
    assert!(!updates.waits());
    assert_eq!(updates.on_demand(), []);
    updates.simulation().unwrap().end_flow(FlowEnd::Over);
    assert_eq!(updates.poll(&mut settings), [Step::FlowOver]);
    assert_eq!(updates.state(), UpdateState::Idle);
}

#[test]
fn a_run_without_a_port_looks_for_no_update() {
    let (mut updates, mut settings) = (Updates::new(None), Settings::default());
    assert_eq!(updates.start(&mut settings), [Step::NoPort]);
    assert_eq!(updates.state(), UpdateState::Absent);
    assert_eq!(updates.on_demand(), []);
}

#[test]
fn an_installer_ready_makes_namplivi_leave_and_remember_its_version() {
    let mut settings = Settings::default();
    let mut updates = on("flow=accepted");
    updates.on_demand();
    let steps = updates.poll(&mut settings);
    assert_eq!(steps, [Step::Leaving]);
    assert!(steps[0].remembers());
    assert_eq!(settings.value("update_left"), Some(VERSION));
    assert_eq!(
        calls(&mut updates),
        [
            UpdateCall::Flow(Asked::OnDemand),
            UpdateCall::SetupLogRemoved
        ]
    );
}

#[test]
fn a_start_in_another_version_after_leaving_says_it_is_installed_and_asks_again() {
    let mut settings = Settings::default();
    settings.set_value("update_left", "0.0.1");
    let mut updates = on("");
    let steps = updates.start(&mut settings);
    assert_eq!(
        steps,
        [
            Step::Installed {
                left: "0.0.1".to_string()
            },
            Step::AskedAtStart
        ]
    );
    assert_eq!(settings.value("update_left"), None);
    assert_eq!(
        calls(&mut updates),
        [UpdateCall::InstallerRemoved, UpdateCall::Question]
    );
}

#[test]
fn a_start_still_in_the_version_that_left_finds_the_installation_failed() {
    let mut settings = Settings::default();
    settings.set_value("update_left", VERSION);
    let mut updates = on("setup-log=Fatal exception");
    let steps = updates.start(&mut settings);
    assert_eq!(
        steps,
        [Step::NotInstalled {
            version: VERSION.to_string(),
            setup_log: Some("Fatal exception".to_string())
        }]
    );
    assert!(steps[0].log_line().contains("Fatal exception"));
    assert_eq!(settings.value("update_left"), None);
    // No question: the user just saw the update fail.
    assert_eq!(calls(&mut updates), [UpdateCall::InstallerRemoved]);
}

// Windows paths and the Windows installer: Windows only.
#[cfg(windows)]
#[test]
fn the_installer_runs_silently_with_its_log_in_the_data_folder() {
    assert_eq!(
        installer_arguments(Path::new(r"C:\Accounts\some one\AppData\Local\Namplivi")),
        [
            "/VERYSILENT",
            "/NORESTART",
            r#"/LOG="C:\Accounts\some one\AppData\Local\Namplivi\setup.log""#
        ]
    );
}

#[test]
fn the_releases_asked_are_those_of_the_public_repository() {
    assert_eq!(repository(), Some("thyhellcat/namplivi"));
}

/// A minisign public key in its file's form: 42 bytes in base64, the first two `Ed`.
#[test]
fn the_public_key_has_the_form_of_a_minisign_key() {
    assert_eq!(PUBLIC_KEY.len(), 56);
    assert!(PUBLIC_KEY.starts_with("RW"));
    assert!(
        PUBLIC_KEY
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
    );
}

#[test]
fn a_repository_is_read_from_its_address() {
    for (address, read) in [
        ("https://github.com/someone/thing", Some("someone/thing")),
        (
            "https://github.com/someone/thing.git",
            Some("someone/thing"),
        ),
        ("https://github.com/someone/thing/", Some("someone/thing")),
        ("https://example.org/someone/thing", None),
        ("https://github.com/someone", None),
        ("https://github.com/someone/thing/tree/main", None),
    ] {
        assert_eq!(repository_of(address), read, "{address}");
    }
}

#[test]
fn the_setting_names_another_repository_and_the_log_says_so() {
    for setting in [None, Some(""), Some("  ")] {
        assert_eq!(
            repository_asked(setting),
            RepositoryAsked {
                repository: Some("thyhellcat/namplivi".to_string()),
                note: None
            }
        );
    }
    let asked = repository_asked(Some(" someone/else.where_2\n"));
    assert_eq!(asked.repository.as_deref(), Some("someone/else.where_2"));
    let note = asked.note.unwrap();
    assert!(note.contains(REPOSITORY_SETTING) && note.contains("someone/else.where_2"));
    assert_eq!(repository_asked(Some("Thyhellcat/Namplivi")).note, None);
    for malformed in [
        "someone",
        "someone/",
        "someone/else/where",
        "some one/x",
        "-a/b",
    ] {
        let asked = repository_asked(Some(malformed));
        assert_eq!(asked.repository.as_deref(), Some("thyhellcat/namplivi"));
        assert!(asked.note.unwrap().contains("ignored"), "{malformed}");
    }
    assert_eq!(repository_asked_of(None, None).repository, None);
}

#[test]
fn ship_shapes_texts_are_thirty_five_distinct_ones() {
    let texts = with_locale("en", texts::of_windows);
    let distinct: HashSet<&String> = texts.iter().collect();
    assert_eq!(distinct.len(), 35);
}

/// ship-shape reads its texts from Namplivi's catalogues, and fills in their `%s` itself.
#[test]
fn every_language_keeps_the_place_of_what_ship_shape_fills_in() {
    let english = with_locale("en", texts::of_windows);
    for language in ["de", "es", "fr", "it", "pt_BR", "ja"] {
        let translated = with_locale(language, texts::of_windows);
        for (english, translated) in english.iter().zip(&translated) {
            assert_eq!(
                english.matches("%s").count(),
                translated.matches("%s").count(),
                "{language}: {english:?} is {translated:?}"
            );
        }
    }
}

#[test]
fn the_simulated_port_refuses_a_state_that_makes_no_sense() {
    assert!(SimulatedUpdates::parse("not a state").is_err());
    assert!(SimulatedUpdates::parse("newer=").is_err());
}

#[test]
fn the_answers_of_a_search_are_landmarks_a_failed_installation_an_error_and_the_rest_technical() {
    use crate::log::LogKind;
    let answers = [
        Answer::NoAnswer {
            reason: "simulated: no network".to_string(),
        },
        Answer::UpToDate {
            latest: VERSION.to_string(),
        },
        Answer::Newer {
            version: "9.0.0".to_string(),
        },
    ];
    for answer in answers {
        assert_eq!(Step::Answered(answer).log_kind(), LogKind::Landmark);
    }
    let not_installed = Step::NotInstalled {
        version: VERSION.to_string(),
        setup_log: None,
    };
    assert_eq!(not_installed.log_kind(), LogKind::Error);
    for step in [
        Step::NoPort,
        Step::AskedAtStart,
        Step::AskedOnDemand,
        Step::Offered("9.0.0".to_string()),
        Step::Silenced("9.0.0".to_string()),
        Step::NotOfferedWhilePlaying("9.0.0".to_string()),
        Step::FlowOver,
        Step::Leaving,
        Step::Installed {
            left: "0.1.0".to_string(),
        },
    ] {
        assert_eq!(step.log_kind(), LogKind::Event, "{step:?}");
    }
}
