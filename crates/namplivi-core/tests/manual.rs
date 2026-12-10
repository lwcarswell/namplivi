//! The manual the release publishes is the one Help > Manual writes: `namplivi-manual` writes
//! each language's page through the same function.

use namplivi_core::manual;
use namplivi_core::platform::Platform;
use namplivi_core::text::with_locale;

#[test]
fn the_published_manual_is_byte_for_byte_the_one_the_application_writes() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("manual-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_namplivi-manual"))
        .arg(&folder)
        .status()
        .unwrap();
    assert!(status.success());
    for code in manual::codes() {
        let published =
            std::fs::read(folder.join(manual::web_folder(code)).join("index.html")).unwrap();
        let written = with_locale(code, || manual::page(code, Platform::Windows));
        assert!(published == written.as_bytes(), "{code}");
    }
    let index = std::fs::read_to_string(folder.join("index.html")).unwrap();
    for code in manual::codes() {
        assert!(index.contains(&format!("href=\"{}/\"", manual::web_folder(code))));
    }
    let _ = std::fs::remove_dir_all(&folder);
}
