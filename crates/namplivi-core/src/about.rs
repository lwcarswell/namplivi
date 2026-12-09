//! What the About window says: the version, the licence, where the source code is, TONE3000, where
//! the licence texts are, then each component built into the application, its engine and its
//! plugin with its licence, one fact per line, so the reader reads it line by line. The version
//! and the address come from the workspace's `Cargo.toml`, their only home.

use crate::text::{fill, t};
use Origin::{Crate, Crates, NotACrate};

/// The version of this build, as `Cargo.toml` gives it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where the source code is: the workspace's `repository`.
pub const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
/// The file of the licence texts and copyright notices of the list, shipped beside the
/// executable and inside the plugin.
pub const LICENCE_TEXTS: &str = "THIRD-PARTY-LICENSES.txt";
/// The file of Namplivi's own licence, beside it.
pub const LICENCE: &str = "LICENSE";

/// Where a component of the list comes from.
pub enum Origin {
    /// The crate of the component's name.
    Crate,
    /// Several crates published together, under one name in the list.
    Crates(&'static [&'static str]),
    /// Not a crate: a library built into one, Rust's own, or C++ code of the engine or the plugin.
    /// `scripts/licences.py` knows where its texts are.
    NotACrate,
}

/// What Namplivi built for Windows carries of others' work, each with its licence: in the
/// executable, wxWidgets and the libraries it is built with, Prism and the code it is built with,
/// Rust's library and the crates linked in; then, in the engine and the plugin, JUCE and what it
/// embeds, NAM Core and what it embeds, and the code ported into the effects. Procedural macros
/// and build crates leave nothing in the executable and are not named. `scripts/licences.py` writes
/// the licence texts of this list and refuses a list that is not what Cargo links and what the
/// engine's build compiles.
pub const COMPONENTS: [(&str, &str, Origin); 103] = [
    ("wxWidgets", "wxWindows Library Licence 3.1", NotACrate),
    ("zlib", "zlib License", NotACrate),
    ("libpng", "PNG Reference Library License 2", NotACrate),
    ("Expat", "MIT", NotACrate),
    ("NanoSVG", "zlib License", NotACrate),
    (
        "wxDragon",
        "MIT / Apache 2.0",
        Crates(&["wxdragon", "wxdragon-sys"]),
    ),
    ("Prism", "Mozilla Public License 2.0", NotACrate),
    ("fmt", "MIT", NotACrate),
    ("Highway", "Apache 2.0 / BSD 3-Clause", NotACrate),
    ("simdutf", "Apache 2.0", NotACrate),
    ("concurrentqueue", "BSD 2-Clause", NotACrate),
    ("dr_wav", "Unlicense", NotACrate),
    ("moderncom", "MIT", NotACrate),
    (
        "NVDA controller client",
        "Mozilla Public License 2.0",
        NotACrate,
    ),
    ("NVGT", "zlib License", NotACrate),
    ("prismer", "MIT", Crates(&["prismer", "prism-sys"])),
    ("Rust standard library", "MIT / Apache 2.0", NotACrate),
    (
        "AccessKit",
        "MIT / Apache 2.0",
        Crates(&["accesskit", "accesskit_consumer", "accesskit_windows"]),
    ),
    ("uuid", "Apache 2.0 / MIT", Crate),
    ("hashbrown", "MIT / Apache 2.0", Crate),
    ("foldhash", "Zlib", Crate),
    ("static_assertions", "MIT / Apache 2.0", Crate),
    (
        "windows-rs",
        "MIT / Apache 2.0",
        Crates(&[
            "windows",
            "windows-collections",
            "windows-core",
            "windows-future",
            "windows-link",
            "windows-numerics",
            "windows-result",
            "windows-strings",
            "windows-sys",
            "windows-threading",
        ]),
    ),
    ("key-chord", "MIT", Crate),
    ("wx-utils", "MIT", Crate),
    ("patois", "MIT", Crate),
    ("inventory", "MIT / Apache 2.0", Crate),
    ("sys-locale", "MIT / Apache 2.0", Crate),
    ("bitflags", "MIT / Apache 2.0", Crate),
    ("log", "MIT / Apache 2.0", Crate),
    ("flate2", "MIT / Apache 2.0", Crate),
    ("crc32fast", "MIT / Apache 2.0", Crate),
    ("cfg-if", "MIT / Apache 2.0", Crate),
    ("miniz_oxide", "MIT / Zlib / Apache 2.0", Crate),
    ("adler2", "0BSD / MIT / Apache 2.0", Crate),
    ("simd-adler32", "MIT", Crate),
    ("serde_json", "MIT / Apache 2.0", Crate),
    ("serde_core", "MIT / Apache 2.0", Crate),
    ("itoa", "MIT / Apache 2.0", Crate),
    ("memchr", "Unlicense / MIT", Crate),
    ("zmij", "MIT", Crate),
    ("sha2", "MIT / Apache 2.0", Crate),
    ("digest", "MIT / Apache 2.0", Crate),
    ("block-buffer", "MIT / Apache 2.0", Crate),
    ("crypto-common", "MIT / Apache 2.0", Crate),
    ("hybrid-array", "MIT / Apache 2.0", Crate),
    ("typenum", "MIT / Apache 2.0", Crate),
    ("const-oid", "Apache 2.0 / MIT", Crate),
    ("cpufeatures", "MIT / Apache 2.0", Crate),
    ("ureq", "MIT / Apache 2.0", Crate),
    ("ureq-proto", "MIT / Apache 2.0", Crate),
    ("native-tls", "MIT / Apache 2.0", Crate),
    ("schannel", "MIT", Crate),
    ("base64", "MIT / Apache 2.0", Crate),
    ("der", "Apache 2.0 / MIT", Crate),
    ("pem-rfc7468", "Apache 2.0 / MIT", Crate),
    ("base64ct", "Apache 2.0 / MIT", Crate),
    ("zeroize", "Apache 2.0 / MIT", Crate),
    ("percent-encoding", "MIT / Apache 2.0", Crate),
    ("rustls-pki-types", "MIT / Apache 2.0", Crate),
    ("http", "MIT / Apache 2.0", Crate),
    ("bytes", "MIT", Crate),
    ("httparse", "MIT / Apache 2.0", Crate),
    ("utf8-zero", "MIT / Apache 2.0", Crate),
    ("ship-shape", "MIT", Crate),
    ("homeport", "MIT", Crate),
    ("dirs", "MIT / Apache 2.0", Crate),
    ("dirs-sys", "MIT / Apache 2.0", Crate),
    ("option-ext", "Mozilla Public License 2.0", Crate),
    ("minisign-verify", "MIT", Crate),
    ("pulldown-cmark", "MIT", Crate),
    ("unicase", "MIT / Apache 2.0", Crate),
    ("serde", "MIT / Apache 2.0", Crate),
    ("rustls", "Apache 2.0 / ISC / MIT", Crate),
    ("rustls-webpki", "ISC", Crate),
    ("webpki-roots", "CDLA Permissive 2.0", Crate),
    ("aws-lc-rs", "ISC and (Apache 2.0 / ISC)", Crate),
    (
        "aws-lc-sys",
        "ISC and (Apache 2.0 / ISC) and Apache 2.0 and MIT and BSD 3-Clause and (Apache 2.0 / ISC / MIT) and (Apache 2.0 / ISC / MIT-0)",
        Crate,
    ),
    ("untrusted", "ISC", Crate),
    ("once_cell", "MIT / Apache 2.0", Crate),
    ("subtle", "BSD 3-Clause", Crate),
    ("JUCE", "GNU AGPL 3.0", NotACrate),
    ("ASIO SDK", "GNU GPL 3.0", NotACrate),
    ("VST3 SDK", "MIT", NotACrate),
    ("PreSonus Plug-In Extensions", "Public domain", NotACrate),
    ("HarfBuzz", "MIT Modern Variant", NotACrate),
    ("SheenBidi", "Apache 2.0", NotACrate),
    ("LunaSVG", "MIT", NotACrate),
    ("PlutoVG", "MIT", NotACrate),
    ("IJG JPEG library", "IJG License", NotACrate),
    ("libwebp", "BSD 3-Clause", NotACrate),
    ("FLAC", "BSD 3-Clause", NotACrate),
    ("libogg", "BSD 3-Clause", NotACrate),
    ("libvorbis", "BSD 3-Clause", NotACrate),
    ("Opus", "BSD 3-Clause", NotACrate),
    ("opusfile", "BSD 3-Clause", NotACrate),
    ("libopusenc", "BSD 3-Clause", NotACrate),
    ("NAM Core", "MIT", NotACrate),
    ("JSON for Modern C++", "MIT", NotACrate),
    ("Eigen", "Mozilla Public License 2.0", NotACrate),
    ("AudioDSPTools", "MIT / zlib License", NotACrate),
    ("Neural Amp Modeler plugin", "MIT", NotACrate),
    ("TONE3000 plugin", "MIT", NotACrate),
];

pub fn about_text() -> String {
    let mut lines = vec![
        fill(&t("Namplivi, version {0}."), &[VERSION]),
        t(
            "A guitar pedalboard built on Neural Amp Modeler, driven from the keyboard with a screen reader.",
        ),
        t("Licence: GNU Affero General Public License, version 3 or later."),
        fill(&t("Source code: {0}"), &[SOURCE]),
        t(
            "TONE3000 is the service where Namplivi finds and downloads tones; the noise gate is a port of the TONE3000 plugin's.",
        ),
        fill(
            // TRANSLATORS: {0} and {1} are file names.
            &t("Licence texts: {0} and {1}, in Namplivi's folder and in its plugin."),
            &[LICENCE, LICENCE_TEXTS],
        ),
        t("Built into Namplivi, its engine and its plugin, under their own licences:"),
    ];
    lines.extend(
        COMPONENTS
            .iter()
            .map(|(name, licence, _)| format!("{name}: {licence}")),
    );
    lines.join("\n")
}

pub fn title() -> String {
    t("About Namplivi")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    #[test]
    fn the_about_text_gives_the_version_the_licence_the_source_and_tone3000() {
        let text = with_locale("en", about_text);
        assert!(
            text.starts_with(&format!(
                "Namplivi, version {VERSION}.\n\
                 A guitar pedalboard built on Neural Amp Modeler, driven from the keyboard with a screen reader.\n\
                 Licence: GNU Affero General Public License, version 3 or later.\n\
                 Source code: https://github.com/thyhellcat/namplivi\n\
                 TONE3000 is the service where Namplivi finds and downloads tones; the noise gate is a port of the TONE3000 plugin's.\n\
                 Licence texts: LICENSE and THIRD-PARTY-LICENSES.txt, in Namplivi's folder and in its plugin.\n\
                 Built into Namplivi, its engine and its plugin, under their own licences:\n"
            )),
            "{text}"
        );
    }

    #[test]
    fn each_language_says_where_the_licence_texts_are_in_its_own_words() {
        let english = with_locale("en", about_text);
        let english: Vec<&str> = english.lines().take(7).collect();
        for language in ["de", "es", "fr", "it", "ja", "pt_BR"] {
            let text = with_locale(language, about_text);
            let lines: Vec<&str> = text.lines().take(7).collect();
            assert!(lines[5].contains(LICENCE_TEXTS), "{language}: {}", lines[5]);
            for at in [1, 2, 4, 5, 6] {
                assert_ne!(lines[at], english[at], "{language}, line {at}");
            }
        }
        let french = with_locale("fr", about_text);
        assert_eq!(
            french.lines().nth(5).unwrap(),
            "Textes de licence : LICENSE et THIRD-PARTY-LICENSES.txt, dans le dossier de Namplivi et dans son plugin."
        );
    }

    /// Each component, one per line, to the last line of the text.
    #[test]
    fn the_about_text_ends_with_each_component_and_its_licence_one_per_line() {
        let text = with_locale("en", about_text);
        let lines: Vec<&str> = text
            .lines()
            .skip_while(|l| !l.starts_with("Built into Namplivi"))
            .collect();
        assert_eq!(lines.len() - 1, COMPONENTS.len());
        assert_eq!(
            lines[1..4],
            [
                "wxWidgets: wxWindows Library Licence 3.1",
                "zlib: zlib License",
                "libpng: PNG Reference Library License 2",
            ]
        );
        for line in [
            "Rust standard library: MIT / Apache 2.0",
            "AccessKit: MIT / Apache 2.0",
            "JUCE: GNU AGPL 3.0",
            "ASIO SDK: GNU GPL 3.0",
            "VST3 SDK: MIT",
            "NAM Core: MIT",
            "Eigen: Mozilla Public License 2.0",
        ] {
            assert!(lines.contains(&line), "{line} in {text}");
        }
        assert_eq!(lines.last(), Some(&"TONE3000 plugin: MIT"));
    }
}
