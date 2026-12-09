use super::*;
use crate::settings::Settings;
use crate::text::with_locale;
use crate::tone3000::test_server::{Reply, TestServer};
use crate::tone3000::{Service, Session, Tokens};

const PAGE_1: &str = include_str!("../../../tests/fixtures/tone3000/favorited_page1.json");
const PAGE_2: &str = include_str!("../../../tests/fixtures/tone3000/favorited_page2.json");
const TRENDING: &str = include_str!("../../../tests/fixtures/tone3000/trending.json");
const SEARCH: &str = include_str!("../../../tests/fixtures/tone3000/search_5150.json");

fn query(list: List, kind: Kind, architecture: Architecture, filter: &str) -> Query {
    Query {
        choices: Choices {
            list,
            kind,
            architecture,
            ..Choices::default()
        },
        filter: filter.to_string(),
    }
}

fn search(kind: Kind, architecture: Architecture, sort: Sort, text: &str) -> Query {
    Query {
        choices: Choices {
            list: List::Search,
            kind,
            architecture,
            sort,
            ..Choices::default()
        },
        filter: text.to_string(),
    }
}

fn favorites() -> Query {
    query(List::Favorited, Kind::Nam, Architecture::A2, "")
}

fn page(body: &str, query: &Query) -> Page {
    Page::from_answer(&serde_json::from_str(body).unwrap(), query).unwrap()
}

fn session() -> Tokens {
    Tokens {
        access: "at-fixture-1".into(),
        refresh: "rt-fixture-1".into(),
        expires_at: None,
    }
}

#[test]
fn the_search_nam_models_and_a2_are_offered_at_first() {
    with_locale("en", || {
        let choices = Choices::from_settings(&Settings::default());
        assert_eq!(
            (choices.list, choices.kind, choices.architecture),
            (List::Search, Kind::Nam, Architecture::A2)
        );
        let labels = |items: Vec<String>| items;
        assert_eq!(
            labels(List::ALL.iter().map(|l| l.label()).collect()),
            [
                "Search",
                "Favorites",
                "Trending",
                "New",
                "My downloads on TONE3000"
            ]
        );
        assert_eq!(choices.sort, Sort::BestMatch);
        assert_eq!(
            labels(Sort::ALL.iter().map(|s| s.label()).collect()),
            ["Relevance", "Trending first", "Newest", "Most downloaded"]
        );
        assert_eq!(
            labels(Kind::ALL.iter().map(|k| k.label()).collect()),
            ["NAM models", "Impulse responses", "All"]
        );
        assert_eq!(
            labels(Architecture::ALL.iter().map(|a| a.label()).collect()),
            ["A2", "A1", "Custom"]
        );
    })
}

#[test]
fn the_choices_but_the_list_are_remembered_in_the_settings() {
    let mut settings = Settings::parse("language=fr\n");
    let chosen = Choices {
        list: List::Downloaded,
        kind: Kind::Ir,
        architecture: Architecture::Custom,
        sort: Sort::Downloads,
        ..Choices::default()
    };
    chosen.write_to(&mut settings);
    let text = settings.to_text();
    assert!(!text.contains("tone3000_list"), "{text}");
    let read = Settings::parse(&text);
    assert_eq!(read.language.as_deref(), Some("fr"));
    assert_eq!(
        Choices::from_settings(&read),
        Choices {
            list: List::Search,
            ..chosen
        }
    );
    // A list an earlier version remembered is not read: a launch starts on the search.
    let earlier = Settings::parse("tone3000_list=favorited\n");
    assert_eq!(Choices::from_settings(&earlier).list, List::Search);
    // A value of a later version falls back to the default of that choice alone.
    let odd = Settings::parse("tone3000_sort=created\ntone3000_kind=ir\n");
    assert_eq!(
        Choices::from_settings(&odd),
        Choices {
            kind: Kind::Ir,
            ..Choices::default()
        }
    );
}

/// The endpoint of page `page` of `q`, and its parameters in alphabetical order.
fn pairs(q: &Query, page: u32) -> (String, Vec<(String, String)>) {
    let path = q.path(page);
    let (endpoint, query) = path.split_once('?').unwrap_or((&path, ""));
    let mut pairs = crate::tone3000::form_decode(query);
    pairs.sort();
    (endpoint.to_string(), pairs)
}

fn owned(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn the_request_follows_the_list_the_type_the_architecture_and_the_filter() {
    assert_eq!(
        pairs(&favorites(), 1),
        (
            "/tones/favorited".to_string(),
            owned(&[
                ("architecture", "2"),
                ("format", "nam"),
                ("page", "1"),
                ("page_size", "25"),
            ])
        )
    );
    assert_eq!(
        pairs(
            &query(List::Downloaded, Kind::Nam, Architecture::A1, "5150 lead"),
            3
        ),
        (
            "/tones/downloaded".to_string(),
            owned(&[
                ("architecture", "1"),
                ("format", "nam"),
                ("page", "3"),
                ("page_size", "25"),
                ("query", "5150 lead"),
            ])
        )
    );
    // Impulse responses have no architecture; "All" names no format.
    assert_eq!(
        pairs(&query(List::Favorited, Kind::Ir, Architecture::A2, ""), 1).1,
        owned(&[("format", "ir"), ("page", "1"), ("page_size", "25")])
    );
    assert_eq!(
        pairs(
            &query(List::Favorited, Kind::All, Architecture::Custom, ""),
            1
        )
        .1,
        owned(&[
            ("architecture", "custom"),
            ("page", "1"),
            ("page_size", "25")
        ])
    );
    // Trending and new tones are one page of ten, which the service does not filter by text.
    assert_eq!(
        pairs(
            &query(List::Trending, Kind::Nam, Architecture::A2, "ignored"),
            1
        ),
        (
            "/tones/trending".to_string(),
            owned(&[("architecture", "2"), ("format", "nam")])
        )
    );
    assert_eq!(
        pairs(&query(List::Latest, Kind::Nam, Architecture::A2, ""), 1).0,
        "/tones/latest"
    );
    assert!(List::Favorited.filters_text() && List::Downloaded.filters_text());
    assert!(!List::Trending.filters_text() && !List::Latest.filters_text());
}

#[test]
fn the_search_sends_the_text_the_type_the_architecture_and_the_sort() {
    assert_eq!(
        pairs(
            &search(Kind::Nam, Architecture::A2, Sort::BestMatch, " 5150 "),
            1
        ),
        (
            "/tones/search".to_string(),
            owned(&[
                ("architecture", "2"),
                ("format", "nam"),
                ("page", "1"),
                ("page_size", "25"),
                ("query", "5150"),
                ("sort", "best-match"),
            ])
        )
    );
    let sort = |sort| {
        pairs(&search(Kind::Nam, Architecture::A2, sort, "5150"), 1)
            .1
            .into_iter()
            .find(|(k, _)| k == "sort")
            .map(|(_, v)| v)
    };
    assert_eq!(
        Sort::ALL.iter().map(|s| sort(*s)).collect::<Vec<_>>(),
        [
            Some("best-match".to_string()),
            Some("trending".to_string()),
            Some("newest".to_string()),
            Some("downloads-all-time".to_string())
        ]
    );
    assert_eq!(
        pairs(&search(Kind::Ir, Architecture::A1, Sort::Newest, "4x12"), 2).1,
        owned(&[
            ("format", "ir"),
            ("page", "2"),
            ("page_size", "25"),
            ("query", "4x12"),
            ("sort", "newest"),
        ])
    );
    assert_eq!(
        pairs(
            &search(Kind::All, Architecture::A1, Sort::Trending, "plexi"),
            1
        )
        .1,
        owned(&[
            ("architecture", "1"),
            ("page", "1"),
            ("page_size", "25"),
            ("query", "plexi"),
            ("sort", "trending"),
        ])
    );
    // The sort belongs to the search alone.
    let favorites_sorted = Query {
        choices: Choices {
            list: List::Favorited,
            sort: Sort::Newest,
            ..Choices::default()
        },
        filter: String::new(),
    };
    assert!(!favorites_sorted.path(1).contains("sort"));
    assert!(List::Search.filters_text() && List::Search.sorts());
    assert!(!List::Favorited.sorts());
}

#[test]
fn search_results_are_read_from_their_fixture() {
    with_locale("en", || {
        let server = TestServer::start(|_| Reply::json(200, SEARCH));
        let q = search(Kind::Nam, Architecture::A2, Sort::Downloads, "5150");
        let page = Service::new(&server.base)
            .tones(&Session::new(session()), &q, 1)
            .unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].path(), "/api/v1/tones/search");
        assert_eq!(requests[0].query("query").as_deref(), Some("5150"));
        assert_eq!(
            requests[0].header("authorization"),
            Some("Bearer at-fixture-1")
        );
        // The A1-only tone is left out of an A2 search, as from every other list.
        let rows: Vec<String> = page.tones.iter().map(|t| t.row(Architecture::A2)).collect();
        assert_eq!(
            rows,
            ["5150 Block Letter, Amp head, Block Letter Captures, 4 models"]
        );
        let mut listing = Listing::new(q);
        listing.add(page);
        assert_eq!((listing.count(), listing.next_page()), (1, None));
        assert_eq!(
            listing.tones[0].sheet(Architecture::A2),
            "Title: 5150 Block Letter\n\
             Creator: Block Letter Captures\n\
             Type: NAM model\n\
             Gear: Amp head\n\
             License: cc-by\n\
             Models: 4\n\
             Downloads: 8812\n\
             Favorites: 340\n\
             Published: 11/03/2025\n\
             Description: Original 5150, lead channel, gain 3 to 9."
        );
    })
}

#[test]
fn a_rate_refusal_is_said_plainly_and_not_tried_again() {
    with_locale("en", || {
        let server = TestServer::start(|_| Reply::json(429, r#"{"error":"Too many requests"}"#));
        let q = search(Kind::Nam, Architecture::A2, Sort::BestMatch, "5150");
        let error = Service::new(&server.base)
            .tones(&Session::new(session()), &q, 1)
            .unwrap_err();
        assert_eq!(server.requests().len(), 1, "no new attempt");
        assert_eq!(
            error.text(),
            "TONE3000 is receiving too many requests from Namplivi. Wait a minute, then try again."
        );
        assert_eq!(
            error.to_string(),
            "TONE3000 refused: HTTP 429, Too many requests"
        );
    })
}

#[test]
fn a_page_of_tones_is_read_from_its_fixture() {
    let page = page(PAGE_1, &favorites());
    assert_eq!((page.page, page.total_pages, page.total), (1, 2, Some(3)));
    let tones = &page.tones;
    assert_eq!(tones.len(), 2);
    let first = &tones[0];
    assert_eq!(first.id, 47176);
    assert_eq!(first.title.as_deref(), Some("5150"));
    // No display name: the username, as the service gives it.
    assert_eq!(first.creator.as_deref(), Some("tubetune"));
    assert_eq!(tones[1].creator.as_deref(), Some("Amp Lab"));
    assert_eq!(first.license.as_deref(), Some("cc-by-nc"));
    assert_eq!(first.format.as_deref(), Some("nam"));
    assert_eq!(
        (first.a1, first.a2, first.custom, first.irs),
        (Some(1), Some(1), Some(0), Some(0))
    );
    assert_eq!((first.downloads, first.favorites), (Some(1520), Some(87)));
    assert_eq!(first.published.as_deref(), Some("2025-03-15T09:00:00.000Z"));
}

#[test]
fn the_row_says_the_title_the_creator_and_the_models_of_the_chosen_architecture() {
    with_locale("en", || {
        let page = page(PAGE_1, &favorites());
        assert_eq!(
            page.tones[0].row(Architecture::A2),
            "5150, Amp head, tubetune, 1 model"
        );
        assert_eq!(
            page.tones[1].row(Architecture::A2),
            "JCM800 Crunch, Amp head, Amp Lab, 3 models"
        );
        assert_eq!(
            page.tones[1].row(Architecture::A1),
            "JCM800 Crunch, Amp head, Amp Lab, no models"
        );
        let trending = Page::from_answer(
            &serde_json::from_str(TRENDING).unwrap(),
            &query(List::Trending, Kind::All, Architecture::A2, ""),
        )
        .unwrap();
        assert_eq!(
            trending.tones.last().unwrap().row(Architecture::A2),
            "4x12 V30, Cab Man, 12 impulse responses"
        );
        let bare = page_2_tone();
        assert_eq!(
            bare.row(Architecture::A2),
            "Untitled capture, creator unknown, number of models unknown"
        );
    })
}

/// A tone of the favorites' fixture whose `gear` is `given`, or left out.
fn tone_of_gear(given: Option<&str>) -> Tone {
    let mut value: serde_json::Value = serde_json::from_str(PAGE_1).unwrap();
    let tone = &mut value["data"][0];
    match given {
        Some(gear) => tone["gear"] = gear.into(),
        None => {
            tone.as_object_mut().unwrap().remove("gear");
        }
    }
    Tone::from_value(tone).unwrap()
}

#[test]
fn the_gear_is_read_from_the_tone_and_said_in_the_language_of_the_application() {
    let expected = [
        ("amp-cab", "Amp and cabinet", "Ampli et baffle"),
        ("amp", "Amp head", "Tête d'ampli"),
        ("cab", "Cabinet", "Baffle"),
        ("pedal", "Pedal", "Pédale"),
        ("outboard", "Outboard", "Matériel de studio"),
        ("space", "Acoustic space", "Espace acoustique"),
        ("experimental", "Experimental", "Expérimental"),
    ];
    for (key, english, french) in expected {
        let tone = tone_of_gear(Some(key));
        assert_eq!(
            with_locale("en", || tone.gear_label()).as_deref(),
            Some(english)
        );
        assert_eq!(
            with_locale("fr", || tone.gear_label()).as_deref(),
            Some(french)
        );
    }
    // A category the application does not know is shown as the service gives it.
    let unknown = tone_of_gear(Some("synth"));
    assert_eq!(
        with_locale("fr", || unknown.gear_label()).as_deref(),
        Some("synth")
    );
    assert_eq!(tone_of_gear(None).gear_label(), None);
}

#[test]
fn the_row_says_the_gear_after_the_title_and_nothing_in_its_place_without_one() {
    with_locale("en", || {
        assert_eq!(
            tone_of_gear(Some("cab")).row(Architecture::A2),
            "5150, Cabinet, tubetune, 1 model"
        );
        assert_eq!(
            tone_of_gear(Some("synth")).row(Architecture::A2),
            "5150, synth, tubetune, 1 model"
        );
        assert_eq!(
            tone_of_gear(None).row(Architecture::A2),
            "5150, tubetune, 1 model"
        );
    });
    with_locale("fr", || {
        assert_eq!(
            tone_of_gear(Some("amp-cab")).row(Architecture::A2),
            "5150, Ampli et baffle, tubetune, 1 modèle"
        );
    })
}

#[test]
fn the_sheet_has_a_gear_line_and_none_without_a_gear() {
    with_locale("en", || {
        assert_eq!(
            sheet_line(&tone_of_gear(Some("pedal")), "Gear"),
            "Gear: Pedal"
        );
        assert_eq!(
            sheet_line(&tone_of_gear(Some("synth")), "Gear"),
            "Gear: synth"
        );
    });
    with_locale("fr", || {
        assert_eq!(
            sheet_line(&tone_of_gear(Some("outboard")), "Matériel"),
            "Matériel : Matériel de studio"
        );
        let sheet = tone_of_gear(None).sheet(Architecture::A2);
        assert!(!sheet.contains("Matériel"), "{sheet}");
    })
}

fn page_2_tone() -> Tone {
    page(PAGE_2, &favorites()).tones.remove(0)
}

#[test]
fn the_sheet_gives_every_field() {
    with_locale("en", || {
        let page = page(PAGE_1, &favorites());
        assert_eq!(
            page.tones[0].sheet(Architecture::A2),
            "Title: 5150\n\
             Creator: tubetune\n\
             Type: NAM model\n\
             Gear: Amp head\n\
             License: cc-by-nc\n\
             Models: 1\n\
             Downloads: 1520\n\
             Favorites: 87\n\
             Published: 03/15/2025\n\
             Description: Peavey 5150, lead channel, no boost."
        );
    })
}

#[test]
fn a_field_the_service_does_not_give_is_unknown_on_the_sheet() {
    with_locale("en", || {
        assert_eq!(
            page_2_tone().sheet(Architecture::A2),
            "Title: Untitled capture\n\
             Creator: unknown\n\
             Type: unknown\n\
             License: unknown\n\
             Models: unknown\n\
             Downloads: unknown\n\
             Favorites: unknown\n\
             Published: unknown\n\
             Description: unknown"
        );
    })
}

#[test]
fn trending_tones_are_kept_by_the_chosen_type_and_architecture() {
    let titles = |kind, architecture| -> Vec<String> {
        let q = query(List::Trending, kind, architecture, "");
        page(TRENDING, &q)
            .tones
            .into_iter()
            .map(|t| t.title.unwrap())
            .collect()
    };
    assert_eq!(titles(Kind::Nam, Architecture::A2), ["Rectifier A2"]);
    assert_eq!(titles(Kind::Nam, Architecture::A1), ["Plexi A1 only"]);
    assert_eq!(
        titles(Kind::Nam, Architecture::Custom),
        Vec::<String>::new()
    );
    assert_eq!(titles(Kind::Ir, Architecture::A2), ["4x12 V30"]);
    assert_eq!(
        titles(Kind::All, Architecture::A2),
        ["Rectifier A2", "4x12 V30"]
    );
}

#[test]
fn the_end_of_a_load_is_said_with_the_number_of_tones() {
    with_locale("en", || {
        assert_eq!(count_text(0), "No tones.");
        assert_eq!(count_text(1), "1 tone.");
        assert_eq!(count_text(23), "23 tones.");
        // A paged list counts what the service says it holds, less what this side filtered out.
        let mut listing = Listing::new(favorites());
        listing.add(page(PAGE_1, &favorites()));
        assert_eq!(listing.count(), 3);
        let a1 = query(List::Favorited, Kind::Nam, Architecture::A1, "");
        let mut filtered = Listing::new(a1.clone());
        filtered.add(page(PAGE_1, &a1));
        assert_eq!(filtered.count(), 2);
        let trending = query(List::Trending, Kind::Nam, Architecture::A2, "");
        let mut one_page = Listing::new(trending.clone());
        one_page.add(page(TRENDING, &trending));
        assert_eq!((one_page.count(), one_page.next_page()), (1, None));
    })
}

#[test]
fn a_list_of_two_pages_is_read_to_the_end() {
    let server = TestServer::start(|request| match request.query("page").as_deref() {
        Some("1") => Reply::json(200, PAGE_1),
        Some("2") => Reply::json(200, PAGE_2),
        _ => Reply::json(404, r#"{"message":"Not found"}"#),
    });
    let service = Service::new(&server.base);
    let tokens = Session::new(session());
    let mut listing = Listing::new(favorites());
    while let Some(next) = listing.next_page() {
        let page = service.tones(&tokens, &listing.query, next).unwrap();
        listing.add(page);
    }
    let titles: Vec<&str> = listing
        .tones
        .iter()
        .map(|t| t.title.as_deref().unwrap())
        .collect();
    assert_eq!(titles, ["5150", "JCM800 Crunch", "Untitled capture"]);
    assert_eq!(listing.count(), 3);
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "one request per page, no more");
    assert_eq!(requests[0].path(), "/api/v1/tones/favorited");
    assert_eq!(
        requests[1].header("authorization"),
        Some("Bearer at-fixture-1")
    );
}

#[test]
fn a_tone_list_the_service_refuses_is_an_error_and_keeps_nothing() {
    let server = TestServer::start(|_| Reply::json(503, r#"{"message":"Maintenance"}"#));
    let service = Service::new(&server.base);
    assert_eq!(
        service
            .tones(&Session::new(session()), &favorites(), 1)
            .unwrap_err(),
        Error::Refused {
            status: 503,
            reason: Some("Maintenance".into())
        }
    );
    let garbage = TestServer::start(|_| Reply::json(200, r#"{"data":"none"}"#));
    assert!(matches!(
        Service::new(&garbage.base)
            .tones(&Session::new(session()), &favorites(), 1)
            .unwrap_err(),
        Error::Unreadable(_)
    ));
}

#[test]
fn the_real_service_lists_the_trending_tones() {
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
    let q = query(List::Trending, Kind::All, Architecture::A2, "");
    let page = Service::tone3000().tones(&tokens, &q, 1).unwrap();
    assert!(page.received > 0, "no trending tone");
    for tone in &page.tones {
        assert!(tone.title.is_some() && tone.creator.is_some(), "{tone:?}");
    }
}

#[test]
fn the_real_service_finds_tones_by_text() {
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
    let q = search(Kind::Nam, Architecture::A2, Sort::Downloads, "5150");
    let page = Service::tone3000().tones(&tokens, &q, 1).unwrap();
    assert!(page.received > 0, "no tone found for 5150");
    assert!(page.total.is_some_and(|n| n > 0), "{page:?}");
    for tone in &page.tones {
        assert!(tone.title.is_some() && tone.creator.is_some(), "{tone:?}");
    }
    let downloads: Vec<u64> = page.tones.iter().filter_map(|t| t.downloads).collect();
    assert!(
        downloads.windows(2).all(|w| w[0] >= w[1]),
        "not sorted by downloads: {downloads:?}"
    );
}

#[test]
fn choosing_the_value_in_force_asks_for_nothing_and_another_asks_once() {
    let mut choices = Choices::default();
    assert!(!choices.choose(Field::List, List::Search.index()));
    assert!(!choices.choose(Field::Sort, Sort::BestMatch.index()));
    assert_eq!(choices, Choices::default());

    assert!(choices.choose(Field::Sort, Sort::Newest.index()));
    assert!(choices.choose(Field::List, List::Favorited.index()));
    assert!(choices.choose(Field::List, List::Search.index()));
    assert!(choices.choose(Field::Kind, Kind::Ir.index()));
    assert!(choices.choose(Field::Architecture, Architecture::A1.index()));
    assert_eq!(
        choices,
        Choices {
            list: List::Search,
            kind: Kind::Ir,
            architecture: Architecture::A1,
            sort: Sort::Newest,
            ..Choices::default()
        }
    );
    assert_eq!(
        Field::ALL.map(|field| choices.index(field)),
        [0, 1, 1, 2],
        "each field's value as its drop-down list holds it"
    );
    // A place past the values chooses nothing.
    assert!(!choices.choose(Field::Kind, Kind::ALL.len()));
    assert_eq!(choices.kind, Kind::Ir);
}

#[test]
fn each_field_offers_its_values_in_order() {
    with_locale("en", || {
        assert_eq!(
            Choices::labels(Field::Sort),
            ["Relevance", "Trending first", "Newest", "Most downloaded"]
        );
        assert_eq!(
            Choices::labels(Field::Kind),
            ["NAM models", "Impulse responses", "All"]
        );
        assert_eq!(Choices::labels(Field::Architecture), ["A2", "A1", "Custom"]);
        assert_eq!(Choices::labels(Field::List).len(), List::ALL.len());
    })
}

#[test]
fn the_text_searched_is_remembered_from_one_launch_to_the_next_without_its_results() {
    let mut memory = SearchMemory::from_settings(&Settings::default());
    assert_eq!(memory.text(), "");
    let searched = search(Kind::Nam, Architecture::A2, Sort::BestMatch, "5150 lead");
    memory.asked(&searched);
    let mut listing = Listing::new(searched.clone());
    listing.add(page(SEARCH, &searched));
    memory.shown(&listing);

    let mut settings = Settings::parse("language=fr\n");
    memory.write_to(&mut settings);
    let next_launch = SearchMemory::from_settings(&Settings::parse(&settings.to_text()));
    assert_eq!(next_launch.text(), "5150 lead");
    assert!(
        next_launch.results().is_none(),
        "results last while the application runs"
    );
    assert_eq!(next_launch.selected(), None);
}

#[test]
fn the_search_results_and_the_tone_selected_are_kept_until_another_search_arrives() {
    let mut memory = SearchMemory::default();
    let first = search(Kind::Nam, Architecture::A2, Sort::BestMatch, "5150");
    memory.asked(&first);
    let mut listing = Listing::new(first.clone());
    listing.add(page(SEARCH, &first));
    memory.shown(&listing);
    let tone = listing.tones[0].id;
    memory.select(Some(tone));
    assert_eq!(memory.results().map(|l| l.tones.len()), Some(1));
    assert_eq!(memory.selected(), Some(tone));

    // Another list shown replaces nothing.
    let trending = query(List::Trending, Kind::Nam, Architecture::A2, "");
    memory.asked(&trending);
    let mut other = Listing::new(trending.clone());
    other.add(page(TRENDING, &trending));
    memory.shown(&other);
    assert_eq!(memory.text(), "5150");
    assert_eq!(memory.results().map(|l| &l.query), Some(&first));
    assert_eq!(memory.selected(), Some(tone));

    // A new search asked for keeps the results shown until its own arrive.
    let second = search(Kind::Nam, Architecture::A2, Sort::Newest, "marshall");
    memory.asked(&second);
    assert_eq!(memory.text(), "marshall");
    assert_eq!(memory.results().map(|l| &l.query), Some(&first));
    let mut replaced = Listing::new(second.clone());
    replaced.add(page(SEARCH, &second));
    memory.shown(&replaced);
    assert_eq!(memory.results().map(|l| &l.query), Some(&second));
    assert_eq!(
        memory.selected(),
        None,
        "a new list starts on its first tone"
    );

    // The search asked for with an empty field keeps nothing.
    memory.asked(&search(Kind::Nam, Architecture::A2, Sort::Newest, "  "));
    assert_eq!(memory.text(), "");
    assert!(memory.results().is_none());
}

fn trending_ir() -> Tone {
    let trending = page(
        TRENDING,
        &query(List::Trending, Kind::All, Architecture::A2, ""),
    );
    trending.tones.into_iter().last().unwrap()
}

fn sheet_line(tone: &Tone, start: &str) -> String {
    tone.sheet(Architecture::A2)
        .lines()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line starting with {start:?}"))
        .to_string()
}

#[test]
fn the_sheet_of_an_impulse_response_counts_impulse_responses_and_a_model_counts_models() {
    with_locale("fr", || {
        let ir = trending_ir();
        assert_eq!(ir.format.as_deref(), Some("ir"));
        assert_eq!(sheet_line(&ir, "Réponses"), "Réponses impulsionnelles : 12");
        assert!(!ir.sheet(Architecture::A2).contains("Modèles"));
        let one = Tone {
            irs: Some(1),
            ..trending_ir()
        };
        assert_eq!(sheet_line(&one, "Réponse"), "Réponse impulsionnelle : 1");
        let nam = page(PAGE_1, &favorites()).tones.remove(0);
        assert_eq!(sheet_line(&nam, "Modèles"), "Modèles : 1");
    })
}

#[test]
fn the_publication_date_is_in_the_short_format_of_the_language() {
    let nam = page(PAGE_1, &favorites()).tones.remove(0);
    assert_eq!(nam.published.as_deref(), Some("2025-03-15T09:00:00.000Z"));
    with_locale("fr", || {
        assert_eq!(
            sheet_line(&nam, "Date de publication"),
            "Date de publication : 15/03/2025"
        );
    });
    with_locale("en", || {
        assert_eq!(sheet_line(&nam, "Published"), "Published: 03/15/2025");
    });
}

#[test]
fn a_publication_date_the_application_cannot_read_is_shown_as_given() {
    with_locale("fr", || {
        for given in ["15 mars 2025", "2025-13-01", "2025-03", "2025-03-1x"] {
            let tone = Tone {
                published: Some(given.into()),
                ..page_2_tone()
            };
            assert_eq!(
                sheet_line(&tone, "Date de publication"),
                format!("Date de publication : {given}")
            );
        }
    })
}

#[test]
fn coming_back_to_the_search_from_another_list_shows_its_text_and_results_kept_with_nothing_asked()
{
    let mut memory = SearchMemory::default();
    let mut choices = Choices {
        list: List::Search,
        ..Choices::default()
    };
    let searched = Query {
        choices,
        filter: "5150".into(),
    };
    memory.asked(&searched);
    let mut listing = Listing::new(searched.clone());
    listing.add(page(SEARCH, &searched));
    memory.shown(&listing);
    let tone = listing.tones[0].id;
    memory.select(Some(tone));

    // To the favorites, whose filter is empty: they are asked for, and the search stays kept.
    assert!(choices.choose(Field::List, List::Favorited.index()));
    assert!(matches!(memory.arrival(&choices), Arrival::Ask));
    memory.asked(&Query {
        choices,
        filter: String::new(),
    });

    // Back to the search: its text and its results, the same tone selected, nothing asked.
    assert!(choices.choose(Field::List, List::Search.index()));
    match memory.arrival(&choices) {
        Arrival::Kept {
            text,
            results,
            selected,
        } => {
            assert_eq!(text, "5150");
            assert_eq!(results.query, searched);
            assert_eq!(results.tones.len(), 1);
            assert_eq!(selected, Some(tone));
        }
        _ => panic!("the results kept are not shown"),
    }

    // Without results, the text waits for Enter.
    assert!(matches!(
        SearchMemory::default().arrival(&choices),
        Arrival::Waiting { text: "" }
    ));
}

#[test]
fn coming_back_to_the_search_with_other_choices_searches_its_text_again_and_shows_nothing_kept() {
    let mut memory = SearchMemory::default();
    let choices = Choices {
        list: List::Search,
        ..Choices::default()
    };
    let searched = Query {
        choices,
        filter: "5150".into(),
    };
    memory.asked(&searched);
    let mut listing = Listing::new(searched.clone());
    listing.add(page(SEARCH, &searched));
    memory.shown(&listing);

    // A type, an architecture or an order changed on another list: the text is searched again.
    for changed in [
        Choices {
            kind: Kind::Ir,
            ..choices
        },
        Choices {
            architecture: Architecture::A1,
            ..choices
        },
        Choices {
            sort: Sort::Newest,
            ..choices
        },
    ] {
        assert!(
            matches!(memory.arrival(&changed), Arrival::Again { text: "5150" }),
            "{changed:?}"
        );
    }

    // The text remembered from the last launch, with no results of this one, waits for Enter.
    let mut settings = Settings::default();
    memory.write_to(&mut settings);
    let launched = SearchMemory::from_settings(&settings);
    assert!(matches!(
        launched.arrival(&Choices {
            kind: Kind::Ir,
            ..choices
        }),
        Arrival::Waiting { text: "5150" }
    ));
}

#[test]
fn a_tone_says_whether_it_is_a_favorite_and_what_the_service_does_not_say_stays_unknown() {
    let favorites = page(PAGE_1, &favorites());
    assert_eq!(favorites.tones[0].favorite, Some(true));
    let found = page(
        SEARCH,
        &search(Kind::All, Architecture::A2, Sort::BestMatch, "5150"),
    );
    assert_eq!(found.tones[0].favorite, Some(false));
    let trending = page(
        TRENDING,
        &query(List::Trending, Kind::All, Architecture::A2, ""),
    );
    assert_eq!(trending.tones[0].favorite, None);
}

#[test]
fn a_tone_of_the_favorites_list_is_a_favorite_even_when_the_service_does_not_say_it() {
    let untold = page_2_tone();
    assert_eq!(untold.favorite, None);
    assert!(untold.is_favorite_in(List::Favorited));
    assert!(!untold.is_favorite_in(List::Trending));
    let told = Tone {
        favorite: Some(false),
        ..untold
    };
    assert!(!told.is_favorite_in(List::Favorited));
}

#[test]
fn adding_to_the_favorites_puts_and_removing_deletes_with_the_session() {
    let server = TestServer::start(|request| match request.method.as_str() {
        "PUT" => Reply::json(200, r#"{"id":1,"tone_id":61002}"#),
        _ => Reply::json(204, ""),
    });
    let service = Service::new(&server.base);
    let session = Session::new(session());
    service.set_favorite(&session, 61002, true).unwrap();
    service.set_favorite(&session, 61002, false).unwrap();
    let sent: Vec<(String, String, Option<String>)> = server
        .requests()
        .iter()
        .map(|r| {
            (
                r.method.clone(),
                r.target.clone(),
                r.header("authorization").map(str::to_string),
            )
        })
        .collect();
    let bearer = Some("Bearer at-fixture-1".to_string());
    assert_eq!(
        sent,
        [
            (
                "PUT".into(),
                "/api/v1/tones/61002/favorite".into(),
                bearer.clone()
            ),
            (
                "DELETE".into(),
                "/api/v1/tones/61002/favorite".into(),
                bearer
            ),
        ]
    );
}

#[test]
fn a_favorite_the_service_refuses_is_an_error_and_a_refused_session_ends() {
    let missing = TestServer::start(|_| Reply::json(404, r#"{"error":"Tone not found"}"#));
    assert_eq!(
        Service::new(&missing.base)
            .set_favorite(&Session::new(session()), 1, true)
            .unwrap_err(),
        Error::Refused {
            status: 404,
            reason: Some("Tone not found".into())
        }
    );
    let refused = TestServer::start(|request| match request.path() {
        "/api/v1/oauth/token" => Reply::json(400, r#"{"error":"invalid_grant"}"#),
        _ => Reply::json(401, r#"{"message":"Unauthorized"}"#),
    });
    assert_eq!(
        Service::new(&refused.base)
            .set_favorite(&Session::new(session()), 1, false)
            .unwrap_err(),
        Error::SessionEnded
    );
}

/// Adds a trending tone the account has not in its favorites, then removes it: the account ends
/// as it began.
#[test]
fn the_real_service_adds_a_tone_to_the_favorites_then_removes_it() {
    let Ok(access) = std::env::var(crate::tone3000::REAL_TOKEN) else {
        eprintln!(
            "skipped: {} is not set, and only the tests it lets through reach TONE3000",
            crate::tone3000::REAL_TOKEN
        );
        return;
    };
    let session = Session::new(Tokens {
        access,
        refresh: String::new(),
        expires_at: None,
    });
    let service = Service::tone3000();
    let trending = query(List::Trending, Kind::All, Architecture::A2, "");
    let tone = service
        .tones(&session, &trending, 1)
        .unwrap()
        .tones
        .into_iter()
        .find(|tone| tone.favorite == Some(false))
        .expect("a trending tone not in the favorites");
    let favorite_now = |service: &Service| {
        let value = service
            .get(&session, &format!("/tones/{}", tone.id))
            .unwrap();
        Tone::from_value(&value).unwrap().favorite
    };
    service.set_favorite(&session, tone.id, true).unwrap();
    let added = favorite_now(&service);
    service.set_favorite(&session, tone.id, false).unwrap();
    let removed = favorite_now(&service);
    eprintln!(
        "tone {} ({:?}): after adding, is_favorite {added:?}; after removing, {removed:?}",
        tone.id, tone.title
    );
    assert_eq!((added, removed), (Some(true), Some(false)));
}

#[test]
fn a_tone_taken_out_of_a_list_leaves_its_count_and_another_tone_keeps_its_state() {
    let mut listing = Listing::new(favorites());
    listing.add(page(PAGE_1, &favorites()));
    assert_eq!(listing.count(), 3);
    listing.set_favorite(97208, false);
    assert_eq!(listing.tones[1].favorite, Some(false));
    assert_eq!(listing.remove(47176), Some(0));
    assert_eq!(listing.remove(47176), None);
    assert_eq!(listing.count(), 2);
    assert_eq!(listing.tones[0].id, 97208);
}

/// Page `page` of a list of `total` favorites numbered from 1, as the service pages them, those
/// in `gone` left out.
fn favorites_page(page: u32, total: u64, gone: &[u64]) -> Page {
    let left: Vec<u64> = (1..=total).filter(|id| !gone.contains(id)).collect();
    let start = ((page - 1) * PAGE_SIZE) as usize;
    let data: Vec<serde_json::Value> = left
        .iter()
        .skip(start)
        .take(PAGE_SIZE as usize)
        .map(|id| serde_json::json!({ "id": id, "format": "nam", "is_favorite": true }))
        .collect();
    let answer = serde_json::json!({
        "data": data,
        "page": page,
        "total": left.len(),
        "total_pages": left.len().div_ceil(PAGE_SIZE as usize),
    });
    Page::from_answer(&answer, &favorites()).unwrap()
}

#[test]
fn after_a_tone_is_taken_out_the_next_page_asked_for_skips_no_tone_and_repeats_none() {
    let mut listing = Listing::new(favorites());
    listing.add(favorites_page(1, 30, &[]));
    assert_eq!(listing.next_page(), Some(2));
    listing.remove(3);
    // The service's pages moved by one: tone 26 is now on its first page.
    let next = listing.next_page().unwrap();
    listing.add(favorites_page(next, 30, &[3]));
    while let Some(next) = listing.next_page() {
        listing.add(favorites_page(next, 30, &[3]));
    }
    let ids: Vec<u64> = listing.tones.iter().map(|tone| tone.id).collect();
    let expected: Vec<u64> = (1..=30).filter(|id| *id != 3).collect();
    assert_eq!(ids, expected);
    assert_eq!(listing.count(), 29);
}

fn with_gears(list: List, kind: Kind, gears: &[Gear], filter: &str) -> Query {
    Query {
        choices: Choices {
            list,
            kind,
            gears: Gears::of(gears),
            ..Choices::default()
        },
        filter: filter.to_string(),
    }
}

/// The value of parameter `name` in page 1 of `q`, if sent.
fn param(q: &Query, name: &str) -> Option<String> {
    pairs(q, 1)
        .1
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
}

#[test]
fn the_search_sends_every_gear_checked_joined_by_underscores() {
    let none = with_gears(List::Search, Kind::Nam, &[], "plexi");
    assert_eq!(param(&none, "gears"), None);
    assert_eq!(param(&none, "gear"), None);
    let one = with_gears(List::Search, Kind::Nam, &[Gear::Pedal], "plexi");
    assert_eq!(param(&one, "gears").as_deref(), Some("pedal"));
    // Sent in the order of the list, whatever the order they were checked in.
    let several = with_gears(
        List::Search,
        Kind::Ir,
        &[Gear::Space, Gear::AmpCab, Gear::Outboard],
        "room",
    );
    assert_eq!(
        param(&several, "gears").as_deref(),
        Some("amp-cab_outboard_space")
    );
    assert_eq!(param(&several, "gear"), None);
}

#[test]
fn a_list_sends_its_gear_only_when_a_single_one_is_checked() {
    for list in [
        List::Favorited,
        List::Trending,
        List::Latest,
        List::Downloaded,
    ] {
        let none = with_gears(list, Kind::Nam, &[], "");
        assert_eq!(
            pairs(&none, 1),
            pairs(&query(list, Kind::Nam, Architecture::A2, ""), 1)
        );
        let one = with_gears(list, Kind::Nam, &[Gear::Cab], "");
        assert_eq!(param(&one, "gear").as_deref(), Some("cab"), "{list:?}");
        assert_eq!(param(&one, "gears"), None, "{list:?}");
        let two = with_gears(list, Kind::Nam, &[Gear::Cab, Gear::Pedal], "");
        assert_eq!(param(&two, "gear"), None, "{list:?}");
        assert_eq!(param(&two, "gears"), None, "{list:?}");
    }
}

/// A page of four tones: a pedal, a cabinet, one of a category the application does not know,
/// and one whose category the service does not give.
const GEAR_PAGE: &str = r#"[
  { "id": 1, "title": "Fuzz", "format": "nam", "gear": "pedal", "a2_models_count": 1 },
  { "id": 2, "title": "4x12", "format": "nam", "gear": "cab", "a2_models_count": 1 },
  { "id": 3, "title": "Synth", "format": "nam", "gear": "synth", "a2_models_count": 1 },
  { "id": 4, "title": "Mystery", "format": "nam", "a2_models_count": 1 }
]"#;

#[test]
fn a_page_keeps_only_the_tones_of_the_gears_checked_and_those_whose_gear_is_not_given() {
    let titles = |gears: &[Gear], kind| -> Vec<String> {
        page(GEAR_PAGE, &with_gears(List::Trending, kind, gears, ""))
            .tones
            .into_iter()
            .map(|t| t.title.unwrap())
            .collect()
    };
    assert_eq!(titles(&[], Kind::Nam), ["Fuzz", "4x12", "Synth", "Mystery"]);
    assert_eq!(titles(&[Gear::Pedal], Kind::Nam), ["Fuzz", "Mystery"]);
    assert_eq!(
        titles(&[Gear::Pedal, Gear::Cab], Kind::Nam),
        ["Fuzz", "4x12", "Mystery"]
    );
    // Type and gear combine: an impulse response is asked for, none of these is one.
    assert_eq!(titles(&[Gear::Pedal], Kind::Ir), Vec::<String>::new());
}

#[test]
fn the_gears_checked_are_remembered_in_the_settings_like_the_type() {
    let mut settings = Settings::default();
    let chosen = Choices {
        gears: Gears::of(&[Gear::Outboard, Gear::Pedal]),
        ..Choices::default()
    };
    chosen.write_to(&mut settings);
    let read = Choices::from_settings(&Settings::parse(&settings.to_text()));
    assert_eq!(read.gears, chosen.gears);
    assert_eq!(
        read.gears.iter().collect::<Vec<_>>(),
        [Gear::Pedal, Gear::Outboard]
    );
    // None checked is remembered as none; a word of a later version is left out.
    let mut cleared = settings.clone();
    Choices::default().write_to(&mut cleared);
    assert!(Choices::from_settings(&cleared).gears.is_empty());
    let odd = Settings::parse("tone3000_gears=synth,cab\n");
    assert_eq!(Choices::from_settings(&odd).gears, Gears::of(&[Gear::Cab]));
}

#[test]
fn checking_a_gear_twice_unchecks_it() {
    let mut gears = Gears::default();
    gears.toggle(Gear::Space);
    assert!(gears.contains(Gear::Space));
    assert!(!gears.contains(Gear::Cab));
    gears.toggle(Gear::Space);
    assert!(gears.is_empty());
}

#[test]
fn the_real_service_searches_several_gears_joined_by_underscores() {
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
    // Impulse responses: the service filters them by format alone, so a tone the page leaves
    // out can only be one of another gear.
    let q = with_gears(List::Search, Kind::Ir, &[Gear::Cab, Gear::Space], "");
    let page = Service::tone3000().tones(&tokens, &q, 1).unwrap();
    let gears: Vec<String> = page.tones.iter().filter_map(|t| t.gear.clone()).collect();
    assert_eq!(
        page.tones.len(),
        page.received,
        "the service sent tones of other gears; kept: {gears:?}"
    );
    assert!(
        gears.iter().any(|g| g == "cab") && gears.iter().any(|g| g == "space"),
        "the service did not send both gears: {gears:?}"
    );
}
