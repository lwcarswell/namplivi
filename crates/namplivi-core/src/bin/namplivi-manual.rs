//! Writes the manual of every language for the web: `<folder>/<language>/index.html`, the same
//! page Help > Manual writes, and `<folder>/index.html`, which names the languages. The release's
//! workflow publishes the folder.
//!
//! namplivi-manual <folder>

use std::path::Path;

use namplivi_core::manual;
use namplivi_core::platform::Platform;
use namplivi_core::text::with_locale;

fn main() {
    let Some(folder) = std::env::args().nth(1) else {
        eprintln!("usage: namplivi-manual <folder>");
        std::process::exit(2);
    };
    if let Err(error) = write(Path::new(&folder)) {
        eprintln!("namplivi-manual: {error}");
        std::process::exit(1);
    }
}

fn write(folder: &Path) -> std::io::Result<()> {
    for code in manual::codes() {
        let place = folder.join(manual::web_folder(code));
        std::fs::create_dir_all(&place)?;
        std::fs::write(
            place.join("index.html"),
            // The published manual names the keys of Windows.
            with_locale(code, || manual::page(code, Platform::Windows)),
        )?;
    }
    std::fs::write(folder.join("index.html"), manual::index())
}
