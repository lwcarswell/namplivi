//! The real port's own rules, and the verification ship-shape runs on what it downloads, against a
//! local server that stands in for the release: its installer and its signature.

use std::sync::atomic::AtomicBool;

use namplivi_core::tone3000::test_server::{Reply, TestServer};

use super::*;

/// A minisign public key made for these tests; its secret half signed [`SIGNED`] into
/// [`SIGNATURE`] and was then discarded.
const TEST_KEY: &str = "RWT+FfPUkba+YtOXbho64n/iqOECoedNHjC3hUD82EgMTkzvd/T4sfDE";

/// What the server gives as the installer.
const SIGNED: &str = "namplivi_setup.exe as the tests serve it\n";

/// The signature of [`SIGNED`] by the secret half of [`TEST_KEY`].
const SIGNATURE: &str = "untrusted comment: signature from a test key
RUT+FfPUkba+YoXP1zJYhtBi+7k5AQY87jm7gRZq7XIAShk45hDSTevqpZaK3+3GrkkT/mSnen3SkCNjxis4sXrOWuTUUfv9Jgk=
trusted comment: timestamp:1764547200\tfile:namplivi_setup.exe
3WJe3SKxjXjkk0GWczVDsCTgWYDuJlxlGsKzZCExUw58AGqHiP3yZXZ9wW9Sg+Zhy2jyFbSVNmD6s1yc4EtjAQ==
";

/// A signature of [`SIGNED`] by another key, under the key id of [`TEST_KEY`]: what someone who
/// replaced the release's files without the secret key would publish.
const FORGED: &str = "untrusted comment: signature from a test key
RUT+FfPUkba+YtuVP4dnPBP46Mhv8cXCc+yZc2zOVIfamDoS7kzZ75EsP01aZIkJxaMaZcSXZGC/k6up/rGHka+7ve+y/N/YsAg=
trusted comment: timestamp:1764547200\tfile:namplivi_setup.exe
mJiJ0gEn+aN6iCVId6th2v0bOXCHe0MOr6KYc9OPhp73bcz6S/avIVkJq1kY7aSvswrPj7rOEadrqI5R0ebmBg==
";

/// A release served at the address ship-shape would read in its answer: the installer and its
/// signature.
fn release(installer: &'static str, signature: &'static str) -> TestServer {
    TestServer::start(move |request| {
        if request.path().ends_with(".minisig") {
            Reply::json(200, signature)
        } else {
            Reply::json(200, installer)
        }
    })
}

/// Downloads and verifies the installer of `server` as the flow does, under `key`. The file is
/// named after the test, so that tests running side by side keep apart, and never after the real
/// installer, which a real update may have left in the temporary folder.
fn download(
    server: &TestServer,
    key: &str,
    name: &str,
) -> Result<PathBuf, ship_shape::UpdateError> {
    let config = configuration("someone/thing", None, Path::new(r"C:\nowhere"), key);
    let file = format!("namplivi_test_{name}_{}.exe", std::process::id());
    let installed = std::env::temp_dir().join(&file);
    let _ = std::fs::remove_file(&installed);
    ship_shape::download_update_file(
        &config,
        &format!("{}/download/{file}", server.base),
        &format!("{}/download/{file}.minisig", server.base),
        &AtomicBool::new(false),
        |_, _| {},
    )
}

#[test]
fn an_installer_whose_signature_verifies_is_kept_for_the_installation() {
    let server = release(SIGNED, SIGNATURE);
    let path = download(&server, TEST_KEY, "verified").expect("verified");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), SIGNED);
    std::fs::remove_file(&path).unwrap();
}

/// A false signature refuses the installation: the flow shows ship-shape's security error, never
/// calls the exit handler, and no installer is left to run.
#[test]
fn a_false_signature_refuses_the_installation() {
    let server = release(SIGNED, FORGED);
    let error = download(&server, TEST_KEY, "forged").expect_err("refused");
    assert!(
        matches!(error, ship_shape::UpdateError::Verification(_)),
        "{error:?}"
    );
    let file = format!("namplivi_test_forged_{}.exe", std::process::id());
    assert!(!std::env::temp_dir().join(&file).exists());
    assert!(!std::env::temp_dir().join(format!("{file}.tmp")).exists());
}

#[test]
fn an_installer_changed_after_its_signature_is_refused() {
    let server = release("namplivi_setup.exe, changed\n", SIGNATURE);
    let error = download(&server, TEST_KEY, "changed").expect_err("refused");
    assert!(
        matches!(error, ship_shape::UpdateError::Verification(_)),
        "{error:?}"
    );
}

/// The key compiled into Namplivi is not the tests' key: what the tests' key signs is refused.
#[test]
fn the_tests_signature_does_not_verify_under_the_key_namplivi_holds() {
    let server = release(SIGNED, SIGNATURE);
    let error = download(&server, PUBLIC_KEY, "compiled").expect_err("refused");
    assert!(
        matches!(error, ship_shape::UpdateError::Verification(_)),
        "{error:?}"
    );
}

/// The two ends of a flow, as ship-shape makes them: the handler called, or let go uncalled.
#[test]
fn a_handler_let_go_uncalled_ends_the_flow_and_one_called_makes_namplivi_leave() {
    let flow = Arc::new(Flow::default());
    let handle = ExitHandle(Arc::clone(&flow));
    let on_exit: Box<dyn FnOnce() + Send> = Box::new(move || handle.leave());
    assert_eq!(flow.end(), None, "held, the flow runs");
    drop(on_exit);
    assert_eq!(flow.end(), Some(FlowEnd::Over));

    let flow = Arc::new(Flow::default());
    let handle = ExitHandle(Arc::clone(&flow));
    let on_exit: Box<dyn FnOnce() + Send> = Box::new(move || handle.leave());
    on_exit();
    assert_eq!(flow.end(), Some(FlowEnd::Leaving));
}

#[test]
fn what_ship_shape_answers_is_read_for_the_core() {
    assert_eq!(
        answer_of(Ok(UpdateCheckOutcome::UpToDate("v0.1.0".to_string()))),
        Answer::UpToDate {
            latest: "v0.1.0".to_string()
        }
    );
    assert_eq!(
        answer_of(Err(ship_shape::UpdateError::Http(404))),
        Answer::NoAnswer {
            reason: "HTTP error: 404".to_string()
        }
    );
}

/// What ship-shape is handed: the installer's name, said to be an installer, this version, the
/// compiled key, and the three arguments of a silent update.
/// Windows only: the arguments are Inno Setup's, and the log path joins with Windows' separator.
#[cfg(windows)]
#[test]
fn ship_shape_is_told_of_an_installer_run_silently() {
    let folder = Path::new(r"D:\Profiles\some one\AppData\Local\Namplivi");
    let config = configuration("someone/thing", None, folder, PUBLIC_KEY);
    assert_eq!(config.github_repo, "someone/thing");
    assert_eq!(config.app_name, "namplivi");
    assert_eq!(config.current_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(config.minisign_public_key, PUBLIC_KEY);
    assert_eq!(config.install_kind, InstallKind::Installer);
    assert_eq!(
        config.installer_args,
        [
            "/VERYSILENT",
            "/NORESTART",
            r#"/LOG="D:\Profiles\some one\AppData\Local\Namplivi\setup.log""#
        ]
    );
}

/// On the Mac ship-shape starts the new version through `open`, which hands it none of this
/// run's environment: the repository the setting names is handed to it, so that a trial keeps
/// asking the trial's releases after the update. With no setting, nothing is handed.
#[test]
fn the_repository_the_setting_names_is_handed_to_the_version_started_after_an_update() {
    let folder = Path::new("/nowhere");
    let trial = configuration("someone/trial", Some("someone/trial"), folder, PUBLIC_KEY);
    assert_eq!(
        trial.macos_relaunch_env,
        [(
            REPOSITORY_SETTING.to_string(),
            std::ffi::OsString::from("someone/trial")
        )]
    );
    let own = configuration("someone/thing", None, folder, PUBLIC_KEY);
    assert!(own.macos_relaunch_env.is_empty());
}

/// A failed installation copies the end of the installer's log, not all of it.
#[test]
fn the_end_of_the_installers_log_is_its_last_lines() {
    let text: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    let tail = last_lines(&text, 3);
    assert_eq!(tail, "line 28\nline 29\nline 30");
    assert_eq!(last_lines("one", 3), "one");
}
