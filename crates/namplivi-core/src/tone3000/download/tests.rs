use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::text::with_locale;
use crate::tone3000::test_server::{Reply, Request, TestServer};
use crate::tone3000::{SITE, Service, Session, Tokens};

const MODELS_1: &str = include_str!("../../../tests/fixtures/tone3000/models_page1.json");
const MODELS_2: &str = include_str!("../../../tests/fixtures/tone3000/models_page2.json");
const PAGE_1: &str = include_str!("../../../tests/fixtures/tone3000/favorited_page1.json");

fn session() -> Tokens {
    Tokens {
        access: "at-fixture-1".into(),
        refresh: "rt-fixture-1".into(),
        expires_at: None,
    }
}

/// "JCM800 Crunch" by Amp Lab, from the favorites' fixture: three A2 models.
fn jcm800() -> Tone {
    let page: Value = serde_json::from_str(PAGE_1).unwrap();
    Tone::from_value(&page["data"][1]).unwrap()
}

/// The fixtures' models, their files served by `server`.
fn models(server: &TestServer) -> Vec<Model> {
    [MODELS_1, MODELS_2]
        .iter()
        .flat_map(|body| {
            let page: Value = serde_json::from_str(&body.replace(SITE, &server.base)).unwrap();
            page["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| Model::from_value(m).unwrap())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A folder of its own for one test, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("namplivi-tone3000-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The files directly in `dir`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The body each model's file is served with: its identifier, repeated to `size` bytes.
fn body(id: u64, size: usize) -> String {
    let unit = format!("{id};");
    unit.repeat(size / unit.len() + 1)[..size].to_string()
}

/// TONE3000 standing in, serving the fixtures' models: the model URLs point at it. `file`
/// answers each model's download, by identifier.
fn serve(file: impl Fn(u64, &Request) -> Reply + Send + 'static) -> TestServer {
    let base = Arc::new(Mutex::new(String::new()));
    let seen = base.clone();
    let server = TestServer::start(move |request| {
        let base = seen.lock().unwrap().clone();
        let path = request.path();
        if path == "/api/v1/models" {
            let page = match request.query("page").as_deref() {
                Some("2") => MODELS_2,
                _ => MODELS_1,
            };
            return Reply::json(200, &page.replace(SITE, &base));
        }
        match path
            .strip_prefix("/api/v1/models/")
            .and_then(|rest| rest.split('/').next())
            .and_then(|id| id.parse().ok())
        {
            Some(id) => file(id, request),
            None => Reply::json(404, r#"{"error":"not found"}"#),
        }
    });
    *base.lock().unwrap() = server.base.clone();
    server
}

#[test]
fn the_models_of_a_tone_are_every_page_of_the_chosen_architecture() {
    let server = serve(|_, _| Reply::json(404, "{}"));
    let tokens = Session::new(session());
    let listed = Service::new(&server.base)
        .models(&tokens, &jcm800(), Architecture::A2)
        .unwrap();
    let names: Vec<_> = listed.iter().map(|m| m.name.clone().unwrap()).collect();
    assert_eq!(names, ["Gain 3", "Gain 5", "Gain 8"]);
    let asked: Vec<(Option<String>, Option<String>, Option<String>)> = server
        .requests()
        .iter()
        .map(|r| (r.query("tone_id"), r.query("architecture"), r.query("page")))
        .collect();
    assert_eq!(
        asked,
        [
            (Some("97208".into()), Some("2".into()), Some("1".into())),
            (Some("97208".into()), Some("2".into()), Some("2".into())),
        ]
    );
    assert_eq!(
        server.requests()[0].header("authorization"),
        Some("Bearer at-fixture-1")
    );
    with_locale("en", || {
        let rows: Vec<String> = listed
            .iter()
            .zip([false, true, false])
            .map(|(m, present)| m.row(present))
            .collect();
        assert_eq!(
            rows,
            [
                "Gain 3, standard",
                "Gain 5, lite, already downloaded",
                "Gain 8"
            ]
        );
    });
}

#[test]
fn the_button_says_what_the_boxes_take_in_each_case() {
    with_locale("en", || {
        let title = Some("Peavey 5150");
        let none = [false; 12];
        let all = [true; 12];
        assert_eq!(
            button_text(title, Files::Models, &all, &none),
            "Download the 12 models of Peavey 5150"
        );
        let mut three = [false; 12];
        three[..3].fill(true);
        assert_eq!(
            button_text(title, Files::Models, &three, &none),
            "Download 3 models out of 12 of Peavey 5150"
        );
        // Ten already there: the two others checked are exactly what is missing.
        let mut present = [true; 12];
        present[10..].fill(false);
        let mut new = [false; 12];
        new[10..].fill(true);
        assert_eq!(
            button_text(title, Files::Models, &new, &present),
            "Download the 2 new models of Peavey 5150"
        );
        assert_eq!(
            button_text(title, Files::Models, &none, &present),
            "No model chosen"
        );
        // One of them unchecked: no longer what is missing.
        new[11] = false;
        assert_eq!(
            button_text(title, Files::Models, &new, &present),
            "Download 1 model out of 12 of Peavey 5150"
        );
    });
}

#[test]
fn the_button_counts_impulse_responses_for_a_tone_of_impulse_responses() {
    with_locale("fr", || {
        let title = Some("4x12 V30");
        let irs = Files::ImpulseResponses;
        let none = [false; 12];
        let all = [true; 12];
        assert_eq!(
            button_text(title, irs, &all, &none),
            "Télécharger les 12 réponses impulsionnelles de 4x12 V30"
        );
        assert_eq!(
            button_text(title, irs, &[true], &[false]),
            "Télécharger la réponse impulsionnelle de 4x12 V30"
        );
        let mut present = [true; 12];
        present[10..].fill(false);
        let mut new = [false; 12];
        new[10..].fill(true);
        assert_eq!(
            button_text(title, irs, &new, &present),
            "Télécharger les 2 nouvelles réponses impulsionnelles de 4x12 V30"
        );
        present[10] = true;
        new[10] = false;
        assert_eq!(
            button_text(title, irs, &new, &present),
            "Télécharger la nouvelle réponse impulsionnelle de 4x12 V30"
        );
        let mut three = [false; 12];
        three[..3].fill(true);
        assert_eq!(
            button_text(title, irs, &three, &none),
            "Télécharger 3 réponses impulsionnelles sur 12 de 4x12 V30"
        );
        three[1..].fill(false);
        assert_eq!(
            button_text(title, irs, &three, &none),
            "Télécharger 1 réponse impulsionnelle sur 12 de 4x12 V30"
        );
        assert_eq!(
            button_text(title, irs, &none, &none),
            "Aucune réponse impulsionnelle choisie"
        );
        // A NAM tone keeps its models.
        assert_eq!(
            button_text(title, Files::Models, &all, &none),
            "Télécharger les 12 modèles de 4x12 V30"
        );
        assert_eq!(
            button_text(title, Files::Models, &none, &none),
            "Aucun modèle choisi"
        );
    });
}

#[test]
fn the_row_of_a_tone_of_impulse_responses_counts_impulse_responses_downloaded() {
    with_locale("fr", || {
        let irs = Files::ImpulseResponses;
        let said = |present, count| downloaded_text(present, count, irs).unwrap_or_default();
        assert_eq!(
            said(1, Some(3)),
            "1 réponse impulsionnelle sur 3 téléchargée"
        );
        assert_eq!(
            said(2, Some(3)),
            "2 réponses impulsionnelles sur 3 téléchargées"
        );
        assert_eq!(said(3, Some(3)), "téléchargé");
        assert_eq!(said(1, None), "1 réponse impulsionnelle téléchargée");
        assert_eq!(said(2, None), "2 réponses impulsionnelles téléchargées");
        assert_eq!(downloaded_text(0, Some(3), irs), None);
        // A NAM tone keeps its models.
        assert_eq!(
            downloaded_text(1, Some(3), Files::Models),
            Some("1 modèle sur 3 téléchargé".into())
        );
        assert_eq!(
            downloaded_text(2, None, Files::Models),
            Some("2 modèles téléchargés".into())
        );
    });
}

#[test]
fn the_progress_of_a_download_of_impulse_responses_counts_impulse_responses() {
    with_locale("fr", || {
        assert_eq!(
            progress_text(Files::ImpulseResponses, 3, 12),
            "Réponse impulsionnelle 3 sur 12"
        );
        assert_eq!(progress_text(Files::Models, 3, 12), "Modèle 3 sur 12");
    });
    let ir = Tone {
        format: Some("ir".into()),
        ..jcm800()
    };
    assert_eq!(Files::of(&ir), Files::ImpulseResponses);
    assert_eq!(Files::of(&jcm800()), Files::Models);
}

#[test]
fn the_end_of_a_download_of_impulse_responses_counts_impulse_responses() {
    let failed = |n: u64| -> Vec<(Model, Error)> {
        (0..n)
            .map(|id| {
                let model = Model {
                    id,
                    name: None,
                    size: None,
                    url: String::new(),
                };
                (model, Error::Network("reset".into()))
            })
            .collect()
    };
    let said = |files, done, failures, cancelled| {
        Summary {
            folder: "Cab Man - 4x12 V30".into(),
            done,
            failed: failed(failures),
            cancelled,
            ended: false,
            files,
        }
        .text()
    };
    let irs = Files::ImpulseResponses;
    with_locale("fr", || {
        assert_eq!(
            said(irs, 12, 0, false),
            "12 réponses impulsionnelles téléchargées dans Cab Man - 4x12 V30."
        );
        assert_eq!(
            said(irs, 1, 0, false),
            "1 réponse impulsionnelle téléchargée dans Cab Man - 4x12 V30."
        );
        assert_eq!(
            said(irs, 0, 0, true),
            "Téléchargement annulé. Aucune réponse impulsionnelle téléchargée."
        );
        assert_eq!(
            said(irs, 1, 0, true),
            "Téléchargement annulé. 1 réponse impulsionnelle téléchargée dans Cab Man - 4x12 V30."
        );
        assert_eq!(
            said(irs, 3, 0, true),
            "Téléchargement annulé. 3 réponses impulsionnelles téléchargées dans Cab Man - 4x12 V30."
        );
        assert_eq!(
            said(irs, 0, 2, false),
            "Aucune réponse impulsionnelle téléchargée, 2 en échec."
        );
        assert_eq!(
            said(irs, 1, 2, false),
            "1 réponse impulsionnelle téléchargée, 2 en échec."
        );
        assert_eq!(
            said(irs, 10, 2, false),
            "10 réponses impulsionnelles téléchargées, 2 en échec."
        );
        // A NAM tone keeps its models.
        assert_eq!(
            said(Files::Models, 12, 0, false),
            "12 modèles téléchargés dans Cab Man - 4x12 V30."
        );
        assert_eq!(
            said(Files::Models, 10, 2, false),
            "10 modèles téléchargés, 2 en échec."
        );
    });
}

#[test]
fn a_folder_name_loses_what_windows_forbids_and_is_bounded() {
    let mut tone = jcm800();
    assert_eq!(folder_name(&tone), "Amp Lab - JCM800 Crunch");
    tone.title = Some("AC/DC: \"Back\" <in> Black?* |live|. ".into());
    assert_eq!(folder_name(&tone), "Amp Lab - AC DC Back in Black live");
    tone.title = Some("x".repeat(200));
    let name = folder_name(&tone);
    assert_eq!(name.chars().count(), NAME_LIMIT);
    assert!(name.starts_with("Amp Lab - xxx"), "{name}");
    tone.creator = None;
    tone.title = Some("CON".into());
    assert_eq!(folder_name(&tone), "CON_");
    tone.title = Some("é".repeat(100));
    assert_eq!(folder_name(&tone).chars().count(), NAME_LIMIT);
}

#[test]
fn a_name_of_four_bytes_that_are_not_four_characters_is_kept() {
    for name in ["aaé", "Crè", "a日", "a€"] {
        assert_eq!(clean(name, NAME_LIMIT), name);
    }
    assert_eq!(clean("com7", NAME_LIMIT), "com7_");
    assert_eq!(clean("LPT0", NAME_LIMIT), "LPT0");
}

#[test]
fn two_tones_of_one_name_and_two_models_of_one_name_get_numbers() {
    let root = folder("homonyms");
    let first = jcm800();
    let mut second = jcm800();
    second.id = 97209;
    let a = ToneFolder::open(&root, &first).unwrap();
    let b = ToneFolder::open(&root, &second).unwrap();
    assert_eq!(a.name(), "Amp Lab - JCM800 Crunch");
    assert_eq!(b.name(), "Amp Lab - JCM800 Crunch (2)");
    // Opened again, each tone finds its own folder.
    assert_eq!(ToneFolder::open(&root, &second).unwrap().path, b.path);

    let server = serve(|id, _| Reply::json(200, &body(id, 10)));
    let mut same = models(&server);
    for m in &mut same {
        m.name = Some("Clean".into());
    }
    let tokens = Session::new(session());
    let summary = Service::new(&server.base)
        .download(
            &tokens,
            &root,
            &first,
            &same,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(summary.done, 3, "{summary:?}");
    assert_eq!(
        files(&a.path),
        ["Clean (2).nam", "Clean (3).nam", "Clean.nam", RECORD]
    );
}

#[test]
fn the_record_of_a_tone_folder_is_written_and_read_back() {
    let root = folder("record");
    let server = serve(|id, _| Reply::json(200, &body(id, 1000)));
    let tokens = Session::new(session());
    let all = models(&server);
    let summary = Service::new(&server.base)
        .download(
            &tokens,
            &root,
            &jcm800(),
            &all[..2],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    with_locale("en", || {
        assert_eq!(
            summary.text(),
            "2 models downloaded into Amp Lab - JCM800 Crunch."
        );
    });
    let dir = root.join("Amp Lab - JCM800 Crunch");
    assert_eq!(files(&dir), ["Gain 3.nam", "Gain 5.nam", RECORD]);
    assert_eq!(
        std::fs::read_to_string(dir.join("Gain 5.nam")).unwrap(),
        body(300002, 1000)
    );
    let text = std::fs::read_to_string(dir.join(RECORD)).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value,
        json!({
            "version": 1,
            "tone_id": 97208,
            "models": [
                { "id": 300001, "file": "Gain 3.nam" },
                { "id": 300002, "file": "Gain 5.nam" },
            ],
        })
    );
    assert_eq!(
        Record::parse(&text),
        Some(Record {
            tone: 97208,
            models: vec![
                Kept {
                    id: 300001,
                    file: "Gain 3.nam".into()
                },
                Kept {
                    id: 300002,
                    file: "Gain 5.nam".into()
                },
            ],
        })
    );
    // A record naming a file outside its folder, or of another version, is not believed.
    assert_eq!(
        Record::parse(
            r#"{"version":1,"tone_id":1,"models":[{"id":2,"file":"..\\x.nam"},{"id":3,"file":"a.nam"}]}"#
        )
        .unwrap()
        .models,
        [Kept {
            id: 3,
            file: "a.nam".into()
        }]
    );
    assert_eq!(
        Record::parse(r#"{"version":2,"tone_id":1,"models":[]}"#),
        None
    );
}

#[test]
fn what_is_downloaded_is_recognized_even_when_the_tone_was_renamed() {
    let root = folder("recognized");
    let server = serve(|id, _| Reply::json(200, &body(id, 100)));
    let tokens = Session::new(session());
    let all = models(&server);
    let service = Service::new(&server.base);
    service
        .download(
            &tokens,
            &root,
            &jcm800(),
            &all[..2],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();

    let mut renamed = jcm800();
    renamed.title = Some("JCM800 Crunch v2".into());
    let found = ToneFolder::find(&root, renamed.id).expect("the tone's folder");
    assert_eq!(found.name(), "Amp Lab - JCM800 Crunch");
    assert_eq!(found.present(), HashSet::from([300001, 300002]));
    assert_eq!(on_disk(&root), HashMap::from([(97208, 2)]));
    with_locale("en", || {
        assert_eq!(
            downloaded_text(2, renamed.count(Architecture::A2), Files::Models),
            Some("2 models out of 3 downloaded".into())
        );
        assert_eq!(
            downloaded_text(3, Some(3), Files::Models),
            Some("downloaded".into())
        );
        assert_eq!(downloaded_text(0, Some(3), Files::Models), None);
    });

    // A model downloaded again keeps its file, into the same folder; a file deleted by the user
    // is no longer present.
    service
        .download(
            &tokens,
            &root,
            &renamed,
            &all[1..],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    let dir = root.join("Amp Lab - JCM800 Crunch");
    assert_eq!(
        files(&dir),
        ["Gain 3.nam", "Gain 5.nam", "Gain 8.nam", RECORD]
    );
    assert_eq!(files(&root), ["Amp Lab - JCM800 Crunch"]);
    std::fs::remove_file(dir.join("Gain 3.nam")).unwrap();
    assert_eq!(
        ToneFolder::find(&root, 97208).unwrap().present(),
        HashSet::from([300002, 300003])
    );
}

#[test]
fn a_cancel_leaves_no_partial_file_and_keeps_the_files_finished() {
    let root = folder("cancel");
    let cancel = Arc::new(AtomicBool::new(false));
    let during = cancel.clone();
    // The second file is large: the cancel comes while it is being written.
    let server = serve(move |id, _| {
        if id == 300002 {
            during.store(true, Ordering::SeqCst);
            Reply::json(200, &body(id, 1 << 20))
        } else {
            Reply::json(200, &body(id, 100))
        }
    });
    let tokens = Session::new(session());
    let mut started = Vec::new();
    let summary = Service::new(&server.base)
        .download(
            &tokens,
            &root,
            &jcm800(),
            &models(&server),
            &cancel,
            |n, total| started.push((n, total)),
        )
        .unwrap();
    assert_eq!(started, [(1, 3), (2, 3)]);
    assert!(summary.cancelled);
    assert_eq!(summary.done, 1);
    let dir = root.join("Amp Lab - JCM800 Crunch");
    assert_eq!(files(&dir), ["Gain 3.nam", RECORD]);
    assert_eq!(
        ToneFolder::find(&root, 97208).unwrap().present(),
        HashSet::from([300001])
    );
    with_locale("en", || {
        assert_eq!(
            summary.text(),
            "Download cancelled. 1 model downloaded into Amp Lab - JCM800 Crunch."
        );
    });
}

#[test]
fn a_file_longer_to_come_than_a_request_may_take_is_downloaded_while_it_keeps_coming() {
    let root = folder("slow");
    let server =
        serve(|id, _| Reply::trickled(&body(id, 2000), 10, std::time::Duration::from_millis(100)));
    let service = Service::with_limits(
        &server.base,
        std::time::Duration::from_millis(300),
        std::time::Duration::from_secs(5),
    );
    let summary = service
        .download(
            &Session::new(session()),
            &root,
            &jcm800(),
            &models(&server)[..1],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!((summary.done, summary.failed.len()), (1, 0), "{summary:?}");
}

#[test]
fn a_file_that_stops_coming_fails_once_it_has_waited_the_idle_limit() {
    let root = folder("stalled");
    let server = serve(|id, _| Reply::held(&body(id, 2000), Arc::new(AtomicBool::new(false))));
    let service = Service::with_limits(
        &server.base,
        std::time::Duration::from_secs(5),
        std::time::Duration::from_millis(300),
    );
    let summary = service
        .download(
            &Session::new(session()),
            &root,
            &jcm800(),
            &models(&server)[..1],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(summary.done, 0);
    assert!(
        matches!(summary.failed[..], [(_, Error::Network(_))]),
        "{summary:?}"
    );
    assert_eq!(files(&root.join("Amp Lab - JCM800 Crunch")), [RECORD]);
}

#[test]
fn a_file_failing_in_the_middle_is_counted_and_the_others_are_downloaded() {
    let root = folder("failure");
    let server = serve(|id, _| {
        if id == 300002 {
            Reply::json(500, r#"{"error":"storage unavailable"}"#)
        } else {
            Reply::json(200, &body(id, 100))
        }
    });
    let tokens = Session::new(session());
    let summary = Service::new(&server.base)
        .download(
            &tokens,
            &root,
            &jcm800(),
            &models(&server),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(summary.done, 2);
    assert_eq!(summary.failed.len(), 1);
    let (model, error) = &summary.failed[0];
    assert_eq!(model.id, 300002);
    assert_eq!(
        error.to_string(),
        "TONE3000 refused: HTTP 500, storage unavailable"
    );
    let dir = root.join("Amp Lab - JCM800 Crunch");
    assert_eq!(files(&dir), ["Gain 3.nam", "Gain 8.nam", RECORD]);
    with_locale("en", || {
        assert_eq!(summary.text(), "2 models downloaded, 1 failed.");
    });
}

#[test]
fn the_real_service_downloads_a_model() {
    let Ok(access) = std::env::var(crate::tone3000::REAL_TOKEN) else {
        eprintln!(
            "skipped: {} is not set, and only the tests it lets through reach TONE3000",
            crate::tone3000::REAL_TOKEN
        );
        return;
    };
    let tokens = Session::new(Tokens {
        access,
        refresh: String::new(),
        expires_at: None,
    });
    let service = Service::tone3000();
    // "5150" by tubetune, a public tone with an A1 model.
    let tone = Tone::from_value(&json!({
        "id": 47176,
        "title": "5150",
        "format": "nam",
        "user": { "username": "tubetune" }
    }))
    .unwrap();
    let listed = service.models(&tokens, &tone, Architecture::A1).unwrap();
    assert!(!listed.is_empty(), "no A1 model");
    let root = folder("real");
    let summary = service
        .download(
            &tokens,
            &root,
            &tone,
            &listed[..1],
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!((summary.done, summary.failed.len()), (1, 0), "{summary:?}");
    let folder = ToneFolder::find(&root, 47176).unwrap();
    let kept = &folder.record.models[0];
    let text = std::fs::read_to_string(folder.path.join(&kept.file)).unwrap();
    let nam: Value = serde_json::from_str(&text).expect("a .nam file is JSON");
    assert!(nam.get("weights").is_some(), "no weights in the file");
}

#[test]
fn an_impulse_response_is_listed_and_downloaded_as_a_model() {
    const TRENDING: &str = include_str!("../../../tests/fixtures/tone3000/trending.json");
    let trending: Value = serde_json::from_str(TRENDING).unwrap();
    let ir = Tone::from_value(&trending[2]).unwrap();
    assert_eq!(ir.format.as_deref(), Some("ir"));
    // An impulse response has no architecture: asking for one would list none.
    let base = Arc::new(Mutex::new(String::new()));
    let seen = base.clone();
    let server = TestServer::start(move |request| {
        let base = seen.lock().unwrap().clone();
        match request.path() {
            "/api/v1/models" => Reply::json(
                200,
                &format!(
                    r#"{{"data":[{{"id":7001,"name":"SM57 cap edge","model_url":"{base}/api/v1/models/7001/download/sm57.WAV","size":null}}],"page":1,"total_pages":1}}"#
                ),
            ),
            _ => Reply::json(200, "RIFF-fixture"),
        }
    });
    *base.lock().unwrap() = server.base.clone();
    let tokens = Session::new(session());
    let service = Service::new(&server.base);
    let listed = service.models(&tokens, &ir, Architecture::A2).unwrap();
    assert_eq!(server.requests()[0].query("architecture"), None);
    let root = folder("ir");
    let summary = service
        .download(
            &tokens,
            &root,
            &ir,
            &listed,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(summary.done, 1);
    assert_eq!(
        files(&root.join("Cab Man - 4x12 V30")),
        ["SM57 cap edge.wav", RECORD]
    );
    with_locale("fr", || {
        assert_eq!(
            summary.text(),
            "1 réponse impulsionnelle téléchargée dans Cab Man - 4x12 V30."
        );
    });
}
