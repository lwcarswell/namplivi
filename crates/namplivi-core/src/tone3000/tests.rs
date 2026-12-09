use super::*;
use std::sync::atomic::AtomicBool;

use test_server::{Reply, TestServer};

/// RFC 7636, appendix B: the 32 octets of its example verifier.
const RFC_OCTETS: [u8; 32] = [
    116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77,
    105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
];

fn random() -> [u8; RANDOM_BYTES] {
    let mut bytes = [0u8; RANDOM_BYTES];
    bytes[..32].copy_from_slice(&RFC_OCTETS);
    for (i, b) in bytes[32..].iter_mut().enumerate() {
        *b = i as u8;
    }
    bytes
}

fn query_of(url: &str) -> Vec<(String, String)> {
    form_decode(url.split_once('?').map_or("", |(_, q)| q))
}

#[test]
fn the_authorization_request_carries_pkce_s256_and_the_state() {
    let pkce = Pkce::from_random(&random());
    // RFC 7636, appendix B.
    assert_eq!(pkce.verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
    assert_eq!(
        pkce.challenge,
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    // Bytes 0 to 15, in base64url without padding.
    assert_eq!(pkce.state, "AAECAwQFBgcICQoLDA0ODw");

    let service = Service::new("https://www.tone3000.com");
    let url = service.authorize_url(&pkce, "http://127.0.0.1:50123/callback");
    assert!(
        url.starts_with("https://www.tone3000.com/api/v1/oauth/authorize?"),
        "{url}"
    );
    let mut query = query_of(&url);
    query.sort();
    let expected: Vec<(String, String)> = [
        ("client_id", CLIENT_ID),
        (
            "code_challenge",
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM",
        ),
        ("code_challenge_method", "S256"),
        ("redirect_uri", "http://127.0.0.1:50123/callback"),
        ("response_type", "code"),
        ("state", "AAECAwQFBgcICQoLDA0ODw"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    assert_eq!(query, expected);
    // The redirect's colon and slashes are escaped in the query.
    assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A50123%2Fcallback"));
}

#[test]
fn two_sign_ins_never_share_a_verifier_or_a_state() {
    let mut other = random();
    other[0] ^= 1;
    other[47] ^= 1;
    let (a, b) = (Pkce::from_random(&random()), Pkce::from_random(&other));
    assert_ne!(a.verifier, b.verifier);
    assert_ne!(a.state, b.state);
}

const TOKEN: &str = include_str!("../../tests/fixtures/tone3000/token.json");
const DEVICE: &str = include_str!("../../tests/fixtures/tone3000/device_authorization.json");
const USER: &str = include_str!("../../tests/fixtures/tone3000/user.json");
const USER_VERIFIED: &str = include_str!("../../tests/fixtures/tone3000/user_verified.json");
const INVALID_GRANT: &str = include_str!("../../tests/fixtures/tone3000/invalid_grant.json");

fn pages() -> Pages {
    Pages {
        language: "fr".into(),
        title: "TONE3000".into(),
        signed_in: "Revenez à Namplivi.".into(),
        failed: "Échec.".into(),
    }
}

/// What the browser does with the authorization page: TONE3000 sends it back to the redirect
/// with `answer(state)` as its query. Gives the page the redirect showed.
fn browser(
    answer: impl FnOnce(&str) -> String + Send + 'static,
) -> (impl FnOnce(&str) -> bool, std::sync::mpsc::Receiver<String>) {
    let (shown, page) = std::sync::mpsc::channel();
    let open = move |url: &str| {
        let query = query_of(url);
        let get = |name: &str| query.iter().find(|(k, _)| k == name).unwrap().1.clone();
        let (redirect, state) = (get("redirect_uri"), get("state"));
        let back = format!("{redirect}?{}", answer(&state));
        std::thread::spawn(move || {
            let mut response = ureq::get(&back).call().unwrap();
            shown
                .send(response.body_mut().read_to_string().unwrap())
                .unwrap();
        });
        true
    };
    (open, page)
}

#[test]
fn the_token_answer_is_read_from_its_fixture() {
    let tokens = Tokens::from_answer(TOKEN, 1_000).unwrap();
    assert_eq!(tokens.access, "at-fixture-1");
    assert_eq!(tokens.refresh, "rt-fixture-1");
    assert_eq!(tokens.expires_at, Some(4_600));
    // Without a lifetime, the session's end is unknown: the service's refusal will tell.
    let unknown = Tokens::from_answer(r#"{"access_token":"a","refresh_token":"r"}"#, 0).unwrap();
    assert_eq!(unknown.expires_at, None);
    assert!(matches!(
        Tokens::from_answer(r#"{"refresh_token":"r"}"#, 0),
        Err(Error::Unreadable(_))
    ));
}

#[test]
fn the_browser_sign_in_exchanges_the_code_for_the_session() {
    let server = TestServer::start(|_| Reply::json(200, TOKEN));
    let service = Service::new(&server.base);
    let (open, page) = browser(|state| format!("code=the-code&state={state}"));
    let cancel = AtomicBool::new(false);
    let tokens = service
        .sign_in_with_browser(&random(), &pages(), &cancel, open)
        .unwrap();
    assert_eq!(tokens.access, "at-fixture-1");
    assert!(page.recv().unwrap().contains("Revenez à Namplivi."));

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let exchange = &requests[0];
    assert_eq!(
        (exchange.method.as_str(), exchange.path()),
        ("POST", "/api/v1/oauth/token")
    );
    assert_eq!(
        exchange.form("grant_type").as_deref(),
        Some("authorization_code")
    );
    assert_eq!(exchange.form("code").as_deref(), Some("the-code"));
    assert_eq!(
        exchange.form("code_verifier").as_deref(),
        Some("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")
    );
    assert_eq!(exchange.form("client_id").as_deref(), Some(CLIENT_ID));
    let redirect = exchange.form("redirect_uri").unwrap();
    assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
    // Cloudflare refuses a client without a User-Agent of its own.
    assert!(
        exchange
            .header("user-agent")
            .unwrap()
            .starts_with("Namplivi/"),
        "{:?}",
        exchange.header("user-agent")
    );
}

#[test]
fn a_redirect_with_another_state_is_refused_before_any_exchange() {
    let server = TestServer::start(|_| Reply::json(200, TOKEN));
    let service = Service::new(&server.base);
    let (open, page) = browser(|_| "code=the-code&state=forged".to_string());
    let result = service.sign_in_with_browser(&random(), &pages(), &AtomicBool::new(false), open);
    assert_eq!(result.unwrap_err(), Error::StateMismatch);
    assert!(page.recv().unwrap().contains("Échec."));
    assert!(server.requests().is_empty());
}

#[test]
fn a_refusal_in_the_browser_is_said_as_such() {
    let server = TestServer::start(|_| Reply::json(200, TOKEN));
    let service = Service::new(&server.base);
    let (open, _page) = browser(|state| format!("error=access_denied&state={state}"));
    let result = service.sign_in_with_browser(&random(), &pages(), &AtomicBool::new(false), open);
    assert_eq!(result.unwrap_err(), Error::Denied);
    assert!(server.requests().is_empty());
}

#[test]
fn a_refused_exchange_names_the_status_and_logs_no_secret() {
    let server = TestServer::start(|_| Reply::json(400, INVALID_GRANT));
    let service = Service::new(&server.base);
    let (open, _page) = browser(|state| format!("code=the-code&state={state}"));
    let error = service
        .sign_in_with_browser(&random(), &pages(), &AtomicBool::new(false), open)
        .unwrap_err();
    assert_eq!(
        error,
        Error::Refused {
            status: 400,
            reason: Some("invalid_grant".into())
        }
    );
    let logged = error.to_string();
    assert!(
        logged.contains("400") && logged.contains("invalid_grant"),
        "{logged}"
    );
    for secret in ["the-code", "dBjftJeZ4CVP", "E9Melhoa2Ow"] {
        assert!(!logged.contains(secret), "{logged}");
    }
}

#[test]
fn a_service_out_of_reach_is_a_network_error() {
    // A port just freed: nothing listens there.
    let base = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let service = Service::new(&base);
    let (open, _page) = browser(|state| format!("code=the-code&state={state}"));
    let error = service
        .sign_in_with_browser(&random(), &pages(), &AtomicBool::new(false), open)
        .unwrap_err();
    assert!(matches!(error, Error::Network(_)), "{error:?}");
}

#[test]
fn closing_the_dialog_cancels_a_browser_sign_in_left_waiting() {
    let service = Service::new("http://127.0.0.1:9");
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let open = move |_: &str| {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        true
    };
    let result = service.sign_in_with_browser(&random(), &pages(), &cancel, open);
    assert_eq!(result.unwrap_err(), Error::Cancelled);
}

#[test]
fn a_cancel_is_seen_while_a_connection_to_the_redirect_says_nothing() {
    let service = Service::new("http://127.0.0.1:9");
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let (keep, kept) = std::sync::mpsc::channel();
    let open = move |url: &str| {
        let query = query_of(url);
        let redirect = &query.iter().find(|(k, _)| k == "redirect_uri").unwrap().1;
        let address = redirect
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap()
            .to_string();
        // Connected, and silent until the end of the test.
        keep.send(std::net::TcpStream::connect(address).unwrap())
            .unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        true
    };
    let started = std::time::Instant::now();
    let result = service.sign_in_with_browser(&random(), &pages(), &cancel, open);
    let waited = started.elapsed();
    drop(kept);
    assert_eq!(result.unwrap_err(), Error::Cancelled);
    assert!(
        waited < std::time::Duration::from_secs(2),
        "the cancel took {waited:?}"
    );
}

#[test]
fn a_request_to_the_loopback_listener_with_a_huge_length_is_refused() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    client
        .write_all(b"POST /callback HTTP/1.1\r\nContent-Length: 18446744073709551615\r\n\r\nx")
        .unwrap();
    let (stream, _) = listener.accept().unwrap();
    assert!(wire::read_request(&stream).is_none());
}

/// The device authorization's answer, polled at once in the tests.
fn device_now() -> String {
    DEVICE.replace("\"interval\": 5", "\"interval\": 0")
}

#[test]
fn the_device_code_answer_is_read_from_its_fixture() {
    let code = DeviceCode::from_answer(DEVICE).unwrap();
    assert_eq!(code.user_code, "WDJB-MJHT");
    assert_eq!(code.verification_uri, "https://www.tone3000.com/activate");
    assert_eq!((code.expires_in, code.interval), (600, 5));
    assert!(!format!("{code:?}").contains("dc-fixture-1"));
    // RFC 8628: five seconds between polls when the service does not say.
    let bare = DeviceCode::from_answer(
        r#"{"device_code":"d","user_code":"U","verification_uri":"v","expires_in":600}"#,
    )
    .unwrap();
    assert_eq!(bare.interval, 5);
}

#[test]
fn the_code_sign_in_polls_until_the_account_lets_the_application_in() {
    let polls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = polls.clone();
    let device = device_now();
    let server = TestServer::start(move |request| match request.path() {
        "/api/v1/oauth/device_authorization" => Reply::json(200, &device),
        _ if counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 => {
            Reply::json(400, r#"{"error":"authorization_pending"}"#)
        }
        _ => Reply::json(200, TOKEN),
    });
    let service = Service::new(&server.base);
    let code = service.start_device().unwrap();
    assert_eq!(code.user_code, "WDJB-MJHT");
    let tokens = service.wait_device(&code, &AtomicBool::new(false)).unwrap();
    assert_eq!(tokens.access, "at-fixture-1");

    let requests = server.requests();
    assert_eq!(requests.len(), 4);
    let start = &requests[0];
    assert_eq!(start.method, "POST");
    assert_eq!(start.form("client_id").as_deref(), Some(CLIENT_ID));
    assert_eq!(start.form("scope").as_deref(), Some("read"));
    for poll in &requests[1..] {
        assert_eq!(poll.path(), "/api/v1/oauth/token");
        assert_eq!(
            poll.form("grant_type").as_deref(),
            Some("urn:ietf:params:oauth:grant-type:device_code")
        );
        assert_eq!(poll.form("device_code").as_deref(), Some("dc-fixture-1"));
        assert_eq!(poll.form("client_id").as_deref(), Some(CLIENT_ID));
    }
}

#[test]
fn a_code_the_service_says_expired_is_said() {
    let device = device_now();
    let server = TestServer::start(move |request| match request.path() {
        "/api/v1/oauth/device_authorization" => Reply::json(200, &device),
        _ => Reply::json(400, r#"{"error":"expired_token"}"#),
    });
    let service = Service::new(&server.base);
    let code = service.start_device().unwrap();
    let error = service
        .wait_device(&code, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(error, Error::Expired);
}

#[test]
fn a_code_past_its_lifetime_is_abandoned_as_expired() {
    let device = device_now().replace("\"expires_in\": 600", "\"expires_in\": 1");
    let server = TestServer::start(move |request| match request.path() {
        "/api/v1/oauth/device_authorization" => Reply::json(200, &device),
        _ => Reply::json(400, r#"{"error":"authorization_pending"}"#),
    });
    let service = Service::new(&server.base);
    let code = service.start_device().unwrap();
    let started = std::time::Instant::now();
    let error = service
        .wait_device(&code, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(error, Error::Expired);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn a_code_refused_on_the_activation_page_is_said() {
    let device = device_now();
    let server = TestServer::start(move |request| match request.path() {
        "/api/v1/oauth/device_authorization" => Reply::json(200, &device),
        _ => Reply::json(400, r#"{"error":"access_denied"}"#),
    });
    let service = Service::new(&server.base);
    let code = service.start_device().unwrap();
    let error = service
        .wait_device(&code, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(error, Error::Denied);
}

fn old_session(expires_at: Option<u64>) -> Tokens {
    Tokens {
        access: "at-old".into(),
        refresh: "rt-old".into(),
        expires_at,
    }
}

/// TONE3000 that gives `TOKEN` to a refresh and the account only to its new access token.
fn refreshing_server() -> TestServer {
    TestServer::start(|request| match request.path() {
        "/api/v1/oauth/token" => Reply::json(200, TOKEN),
        "/api/v1/user" if request.header("authorization") == Some("Bearer at-fixture-1") => {
            Reply::json(200, USER)
        }
        _ => Reply::json(401, r#"{"message":"Unauthorized"}"#),
    })
}

#[test]
fn an_expired_access_token_is_refreshed_before_the_request() {
    let server = refreshing_server();
    let service = Service::new(&server.base);
    let session = Session::new(old_session(Some(0)));
    let account = service.account(&session).unwrap();
    assert_eq!(account.name, "test_player");
    assert_eq!(session.tokens().access, "at-fixture-1");
    assert_eq!(session.tokens().refresh, "rt-fixture-1");

    let requests = server.requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    let refresh = &requests[0];
    assert_eq!(refresh.form("grant_type").as_deref(), Some("refresh_token"));
    assert_eq!(refresh.form("refresh_token").as_deref(), Some("rt-old"));
    assert_eq!(refresh.form("client_id").as_deref(), Some(CLIENT_ID));
    assert_eq!(requests[1].path(), "/api/v1/user");
}

#[test]
fn an_access_token_refused_is_refreshed_once_and_the_request_made_again() {
    let server = refreshing_server();
    let service = Service::new(&server.base);
    // Its end unknown: only the refusal tells it is over.
    let session = Session::new(old_session(None));
    let account = service.account(&session).unwrap();
    assert_eq!(account.name, "test_player");
    let paths: Vec<String> = server
        .requests()
        .iter()
        .map(|r| r.path().to_string())
        .collect();
    assert_eq!(
        paths,
        ["/api/v1/user", "/api/v1/oauth/token", "/api/v1/user"]
    );
}

#[test]
fn a_refresh_the_service_refuses_ends_the_session() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v1/oauth/token" => Reply::json(400, INVALID_GRANT),
        _ => Reply::json(401, "{}"),
    });
    let service = Service::new(&server.base);
    let session = Session::new(old_session(Some(0)));
    assert_eq!(service.account(&session).unwrap_err(), Error::SessionEnded);
}

#[test]
fn a_refresh_that_fails_otherwise_keeps_the_session() {
    let server = TestServer::start(|_| Reply::json(503, "Service Unavailable"));
    let service = Service::new(&server.base);
    let session = Session::new(old_session(Some(0)));
    assert_eq!(
        service.account(&session).unwrap_err(),
        Error::Refused {
            status: 503,
            reason: None
        }
    );
    assert_eq!(session.tokens(), old_session(Some(0)));
}

/// Each refresh a keeper heard: (old refresh token, new access token).
type Refreshes = Arc<Mutex<Vec<(String, String)>>>;

/// A session whose every refresh is recorded.
fn recorded(tokens: Tokens) -> (Session, Refreshes) {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let record = kept.clone();
    let session = Session::kept_by(
        tokens,
        Arc::new(move |old: &Tokens, new: &Tokens| {
            record
                .lock()
                .unwrap()
                .push((old.refresh.clone(), new.access.clone()));
        }),
    );
    (session, kept)
}

fn refreshes(server: &TestServer) -> usize {
    server
        .requests()
        .iter()
        .filter(|r| r.path() == "/api/v1/oauth/token")
        .count()
}

#[test]
fn a_refreshed_session_is_kept_even_when_the_request_then_fails() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v1/oauth/token" => Reply::json(200, TOKEN),
        _ => Reply::json(500, r#"{"error":"down"}"#),
    });
    let service = Service::new(&server.base);
    let (session, kept) = recorded(old_session(Some(0)));
    assert!(matches!(
        service.account(&session),
        Err(Error::Refused { status: 500, .. })
    ));
    assert_eq!(session.tokens().access, "at-fixture-1");
    assert_eq!(
        *kept.lock().unwrap(),
        [("rt-old".to_string(), "at-fixture-1".to_string())]
    );
}

#[test]
fn requests_made_together_on_an_expired_session_refresh_it_once() {
    let server = refreshing_server();
    let service = Arc::new(Service::new(&server.base));
    let (session, kept) = recorded(old_session(Some(0)));
    let session = Arc::new(session);
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (service, session) = (service.clone(), session.clone());
            std::thread::spawn(move || service.account(&session))
        })
        .collect();
    for worker in workers {
        assert_eq!(worker.join().unwrap().unwrap().name, "test_player");
    }
    assert_eq!(refreshes(&server), 1);
    assert_eq!(kept.lock().unwrap().len(), 1);
}

#[test]
fn requests_refused_together_refresh_the_session_once() {
    let server = refreshing_server();
    let service = Arc::new(Service::new(&server.base));
    // Its end unknown: only the refusals tell it is over.
    let session = Arc::new(Session::new(old_session(None)));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (service, session) = (service.clone(), session.clone());
            std::thread::spawn(move || service.account(&session))
        })
        .collect();
    for worker in workers {
        assert_eq!(worker.join().unwrap().unwrap().name, "test_player");
    }
    assert_eq!(refreshes(&server), 1);
}

#[test]
fn a_refresh_answer_without_a_new_refresh_token_keeps_the_old_one() {
    let server =
        TestServer::start(|_| Reply::json(200, r#"{"access_token":"at-new","expires_in":3600}"#));
    let service = Service::new(&server.base);
    let tokens = service.refresh(&old_session(Some(0))).unwrap();
    assert_eq!(
        (tokens.access.as_str(), tokens.refresh.as_str()),
        ("at-new", "rt-old")
    );
}

#[test]
fn the_account_is_named_by_its_display_name_otherwise_its_username() {
    assert_eq!(Account::from_answer(USER).unwrap().name, "test_player");
    assert_eq!(
        Account::from_answer(USER_VERIFIED).unwrap().name,
        "Tube Tune"
    );
    assert!(matches!(
        Account::from_answer(r#"{"id":1}"#),
        Err(Error::Unreadable(_))
    ));
}

#[test]
fn the_real_service_names_the_signed_in_account() {
    let Ok(access) = std::env::var(REAL_TOKEN) else {
        eprintln!(
            "skipped: {REAL_TOKEN} is not set, and only the tests it lets through reach TONE3000"
        );
        return;
    };
    let session = Session::new(Tokens {
        access,
        refresh: String::new(),
        expires_at: None,
    });
    let account = Service::tone3000().account(&session).unwrap();
    assert!(!account.name.is_empty());
}

#[test]
fn a_kept_session_is_read_back_as_it_was_written() {
    let kept = Kept {
        tokens: old_session(Some(1_234)),
        account: "Tube Tune".into(),
    };
    let (first, second) = kept.to_parts();
    assert!(
        !second.contains("at-old"),
        "the refresh token is kept apart"
    );
    assert_eq!(Kept::from_parts(&first, &second), Some(kept.clone()));
    let unknown_end = Kept {
        tokens: old_session(None),
        ..kept
    };
    let (first, second) = unknown_end.to_parts();
    assert_eq!(Kept::from_parts(&first, &second), Some(unknown_end));
    assert_eq!(Kept::from_parts("garbage", "rt"), None);
    assert_eq!(Kept::from_parts("", ""), None);
}

/// The server the machine of the second level reaches leaves the closing to the client: the side
/// that closes first keeps the connection's ports, and the machine, restored before each pass,
/// opens its connections again on the same ports.
#[test]
fn the_server_the_machine_reaches_waits_for_the_client_to_close_first() {
    use std::io::{ErrorKind, Read, Write};
    let server = TestServer::start_at("127.0.0.1:0", |_| Reply::json(200, "{}"));
    let mut stream = std::net::TcpStream::connect(server.base.trim_start_matches("http://"))
        .expect("a connection");
    stream
        .write_all(b"GET /api/v1/user HTTP/1.1\r\nHost: tone3000\r\n\r\n")
        .unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut received = Vec::new();
    let mut buffer = [0u8; 512];
    let answer = b"\r\n\r\n{}";
    while !received.ends_with(answer) {
        let read = stream.read(&mut buffer).expect("the answer");
        assert_ne!(read, 0, "closed before the answer: {received:?}");
        received.extend_from_slice(&buffer[..read]);
    }
    match stream.read(&mut buffer) {
        Ok(0) => panic!("the server closed first"),
        Ok(read) => panic!("more than the answer: {:?}", &buffer[..read]),
        Err(e) => assert!(
            matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "{e}"
        ),
    }
}

/// A connection that sends nothing is ended by the server the machine reaches without keeping
/// its ports: by a reset, not by a closing.
#[test]
fn the_server_the_machine_reaches_resets_a_connection_that_sends_nothing() {
    use std::io::{ErrorKind, Read};
    let server = TestServer::start_at("127.0.0.1:0", |_| Reply::json(200, "{}"));
    let mut stream = std::net::TcpStream::connect(server.base.trim_start_matches("http://"))
        .expect("a connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buffer = [0u8; 16];
    match stream.read(&mut buffer) {
        Ok(0) => panic!("the server closed the connection"),
        Ok(read) => panic!("an answer to nothing: {:?}", &buffer[..read]),
        Err(e) => assert_eq!(e.kind(), ErrorKind::ConnectionReset, "{e}"),
    }
}
