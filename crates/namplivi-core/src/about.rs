//! What the About window says: the version, the licence, where the source code is, TONE3000, where
//! the licence texts are, then each component built into the application, its engine and its
//! plugin with its licence, one fact per line, so the reader reads it line by line. The version
//! and the address come from the workspace's `Cargo.toml`, their only home.

use crate::platform::Platform;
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

/// The systems a component of the list is built into Namplivi for.
pub const BOTH: &[Platform] = &[Platform::Windows, Platform::Mac];
pub const WINDOWS: &[Platform] = &[Platform::Windows];
pub const MAC: &[Platform] = &[Platform::Mac];

/// What Namplivi carries of others' work, each with its licence and the systems whose build holds
/// it: in the executable, wxWidgets and the libraries it is built with, Prism and the code it is
/// built with, Rust's library and the crates linked in; then, in the engine and the plugin, JUCE
/// and what it embeds, NAM Core and what it embeds, and the code ported into the effects.
/// Procedural macros and build crates leave nothing in the executable and are not named.
/// `scripts/licences.py` writes the licence texts of each system's list and refuses a list that is
/// not what Cargo links for that system and what its engine's build compiles. A component named
/// twice, once per system, covers other crates on each.
pub const COMPONENTS: [(&str, &str, Origin, &[Platform]); 114] = [
    (
        "wxWidgets",
        "wxWindows Library Licence 3.1",
        NotACrate,
        BOTH,
    ),
    ("zlib", "zlib License", NotACrate, BOTH),
    ("libpng", "PNG Reference Library License 2", NotACrate, BOTH),
    ("Expat", "MIT", NotACrate, WINDOWS),
    ("NanoSVG", "zlib License", NotACrate, BOTH),
    (
        "wxDragon",
        "MIT / Apache 2.0",
        Crates(&["wxdragon", "wxdragon-sys"]),
        BOTH,
    ),
    ("Prism", "Mozilla Public License 2.0", NotACrate, BOTH),
    ("fmt", "MIT", NotACrate, BOTH),
    ("Highway", "Apache 2.0 / BSD 3-Clause", NotACrate, BOTH),
    ("simdutf", "Apache 2.0", NotACrate, BOTH),
    ("concurrentqueue", "BSD 2-Clause", NotACrate, BOTH),
    ("dr_wav", "Unlicense", NotACrate, BOTH),
    ("moderncom", "MIT", NotACrate, WINDOWS),
    (
        "NVDA controller client",
        "Mozilla Public License 2.0",
        NotACrate,
        WINDOWS,
    ),
    ("NVGT", "zlib License", NotACrate, BOTH),
    ("prismer", "MIT", Crates(&["prismer", "prism-sys"]), BOTH),
    ("Rust standard library", "MIT / Apache 2.0", NotACrate, BOTH),
    (
        "AccessKit",
        "MIT / Apache 2.0",
        Crates(&["accesskit", "accesskit_consumer", "accesskit_windows"]),
        WINDOWS,
    ),
    (
        "AccessKit",
        "MIT / Apache 2.0",
        Crates(&["accesskit", "accesskit_consumer", "accesskit_macos"]),
        MAC,
    ),
    ("uuid", "Apache 2.0 / MIT", Crate, BOTH),
    ("hashbrown", "MIT / Apache 2.0", Crate, BOTH),
    ("foldhash", "Zlib", Crate, BOTH),
    ("static_assertions", "MIT / Apache 2.0", Crate, WINDOWS),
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
        WINDOWS,
    ),
    (
        "objc2",
        "MIT",
        Crates(&[
            "objc2",
            "objc-sys",
            "objc2-encode",
            "objc2-foundation",
            "objc2-app-kit",
        ]),
        MAC,
    ),
    (
        "core-foundation",
        "MIT / Apache 2.0",
        Crates(&["core-foundation", "core-foundation-sys"]),
        MAC,
    ),
    ("libc", "MIT / Apache 2.0", Crate, MAC),
    ("key-chord", "MIT", Crate, BOTH),
    ("wx-utils", "MIT", Crate, BOTH),
    ("patois", "MIT", Crate, BOTH),
    ("inventory", "MIT / Apache 2.0", Crate, BOTH),
    ("sys-locale", "MIT / Apache 2.0", Crate, BOTH),
    ("bitflags", "MIT / Apache 2.0", Crate, BOTH),
    ("log", "MIT / Apache 2.0", Crate, BOTH),
    ("flate2", "MIT / Apache 2.0", Crate, BOTH),
    ("crc32fast", "MIT / Apache 2.0", Crate, BOTH),
    ("cfg-if", "MIT / Apache 2.0", Crate, BOTH),
    ("miniz_oxide", "MIT / Zlib / Apache 2.0", Crate, BOTH),
    ("adler2", "0BSD / MIT / Apache 2.0", Crate, BOTH),
    ("simd-adler32", "MIT", Crate, BOTH),
    ("serde_json", "MIT / Apache 2.0", Crate, BOTH),
    ("serde_core", "MIT / Apache 2.0", Crate, BOTH),
    ("itoa", "MIT / Apache 2.0", Crate, BOTH),
    ("memchr", "Unlicense / MIT", Crate, BOTH),
    ("zmij", "MIT", Crate, BOTH),
    ("sha2", "MIT / Apache 2.0", Crate, BOTH),
    ("digest", "MIT / Apache 2.0", Crate, BOTH),
    ("block-buffer", "MIT / Apache 2.0", Crate, BOTH),
    ("crypto-common", "MIT / Apache 2.0", Crate, BOTH),
    ("hybrid-array", "MIT / Apache 2.0", Crate, BOTH),
    ("typenum", "MIT / Apache 2.0", Crate, BOTH),
    ("const-oid", "Apache 2.0 / MIT", Crate, BOTH),
    ("cpufeatures", "MIT / Apache 2.0", Crate, BOTH),
    ("ureq", "MIT / Apache 2.0", Crate, BOTH),
    ("ureq-proto", "MIT / Apache 2.0", Crate, BOTH),
    ("native-tls", "MIT / Apache 2.0", Crate, BOTH),
    ("schannel", "MIT", Crate, WINDOWS),
    (
        "security-framework",
        "MIT / Apache 2.0",
        Crates(&["security-framework", "security-framework-sys"]),
        MAC,
    ),
    ("base64", "MIT / Apache 2.0", Crate, BOTH),
    ("der", "Apache 2.0 / MIT", Crate, BOTH),
    ("pem-rfc7468", "Apache 2.0 / MIT", Crate, BOTH),
    ("base64ct", "Apache 2.0 / MIT", Crate, BOTH),
    ("zeroize", "Apache 2.0 / MIT", Crate, BOTH),
    ("percent-encoding", "MIT / Apache 2.0", Crate, BOTH),
    ("rustls-pki-types", "MIT / Apache 2.0", Crate, BOTH),
    ("http", "MIT / Apache 2.0", Crate, BOTH),
    ("bytes", "MIT", Crate, BOTH),
    ("httparse", "MIT / Apache 2.0", Crate, BOTH),
    ("utf8-zero", "MIT / Apache 2.0", Crate, BOTH),
    ("ship-shape", "MIT", Crate, BOTH),
    ("tempfile", "MIT / Apache 2.0", Crate, MAC),
    ("fastrand", "Apache 2.0 / MIT", Crate, MAC),
    (
        "rustix",
        "Apache 2.0 WITH LLVM-exception / Apache 2.0 / MIT",
        Crate,
        MAC,
    ),
    ("errno", "MIT / Apache 2.0", Crate, MAC),
    ("getrandom", "MIT / Apache 2.0", Crate, MAC),
    ("homeport", "MIT", Crate, BOTH),
    ("dirs", "MIT / Apache 2.0", Crate, BOTH),
    ("dirs-sys", "MIT / Apache 2.0", Crate, BOTH),
    ("option-ext", "Mozilla Public License 2.0", Crate, BOTH),
    ("minisign-verify", "MIT", Crate, BOTH),
    ("pulldown-cmark", "MIT", Crate, BOTH),
    ("unicase", "MIT / Apache 2.0", Crate, BOTH),
    ("serde", "MIT / Apache 2.0", Crate, BOTH),
    ("rustls", "Apache 2.0 / ISC / MIT", Crate, BOTH),
    ("rustls-webpki", "ISC", Crate, BOTH),
    ("webpki-roots", "CDLA Permissive 2.0", Crate, BOTH),
    ("aws-lc-rs", "ISC and (Apache 2.0 / ISC)", Crate, BOTH),
    (
        "aws-lc-sys",
        "ISC and (Apache 2.0 / ISC) and Apache 2.0 and MIT and BSD 3-Clause and (Apache 2.0 / ISC / MIT) and (Apache 2.0 / ISC / MIT-0)",
        Crate,
        BOTH,
    ),
    ("untrusted", "ISC", Crate, BOTH),
    ("once_cell", "MIT / Apache 2.0", Crate, BOTH),
    ("subtle", "BSD 3-Clause", Crate, BOTH),
    ("JUCE", "GNU AGPL 3.0", NotACrate, BOTH),
    ("ASIO SDK", "GNU GPL 3.0", NotACrate, WINDOWS),
    ("VST3 SDK", "MIT", NotACrate, BOTH),
    (
        "PreSonus Plug-In Extensions",
        "Public domain",
        NotACrate,
        BOTH,
    ),
    ("Audio Unit SDK", "Apache 2.0", NotACrate, MAC),
    ("HarfBuzz", "MIT Modern Variant", NotACrate, BOTH),
    ("SheenBidi", "Apache 2.0", NotACrate, BOTH),
    ("LunaSVG", "MIT", NotACrate, BOTH),
    ("PlutoVG", "MIT", NotACrate, BOTH),
    ("IJG JPEG library", "IJG License", NotACrate, BOTH),
    ("libwebp", "BSD 3-Clause", NotACrate, BOTH),
    ("FLAC", "BSD 3-Clause", NotACrate, BOTH),
    ("libogg", "BSD 3-Clause", NotACrate, BOTH),
    ("libvorbis", "BSD 3-Clause", NotACrate, BOTH),
    ("Opus", "BSD 3-Clause", NotACrate, BOTH),
    ("opusfile", "BSD 3-Clause", NotACrate, BOTH),
    ("libopusenc", "BSD 3-Clause", NotACrate, BOTH),
    ("NAM Core", "MIT", NotACrate, BOTH),
    ("JSON for Modern C++", "MIT", NotACrate, BOTH),
    ("Eigen", "Mozilla Public License 2.0", NotACrate, BOTH),
    ("AudioDSPTools", "MIT / zlib License", NotACrate, BOTH),
    ("Neural Amp Modeler plugin", "MIT", NotACrate, BOTH),
    ("TONE3000 plugin", "MIT", NotACrate, BOTH),
];

/// The list of `platform`'s build, in order: each component's name, licence and origin.
pub fn components(
    platform: Platform,
) -> impl Iterator<Item = (&'static str, &'static str, &'static Origin)> {
    COMPONENTS
        .iter()
        .filter(move |(_, _, _, on)| on.contains(&platform))
        .map(|(name, licence, origin, _)| (*name, *licence, origin))
}

pub fn about_text(platform: Platform) -> String {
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
    lines.extend(components(platform).map(|(name, licence, _)| format!("{name}: {licence}")));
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
        let text = with_locale("en", || about_text(Platform::Windows));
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
        let english = with_locale("en", || about_text(Platform::Windows));
        let english: Vec<&str> = english.lines().take(7).collect();
        for language in ["de", "es", "fr", "it", "ja", "pt_BR"] {
            let text = with_locale(language, || about_text(Platform::Windows));
            let lines: Vec<&str> = text.lines().take(7).collect();
            assert!(lines[5].contains(LICENCE_TEXTS), "{language}: {}", lines[5]);
            for at in [1, 2, 4, 5, 6] {
                assert_ne!(lines[at], english[at], "{language}, line {at}");
            }
        }
        let french = with_locale("fr", || about_text(Platform::Windows));
        assert_eq!(
            french.lines().nth(5).unwrap(),
            "Textes de licence : LICENSE et THIRD-PARTY-LICENSES.txt, dans le dossier de Namplivi et dans son plugin."
        );
    }

    /// Each component, one per line, to the last line of the text.
    #[test]
    fn the_about_text_ends_with_each_component_and_its_licence_one_per_line() {
        let text = with_locale("en", || about_text(Platform::Windows));
        let lines: Vec<&str> = text
            .lines()
            .skip_while(|l| !l.starts_with("Built into Namplivi"))
            .collect();
        assert_eq!(lines.len() - 1, components(Platform::Windows).count());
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

    /// The Mac's build compiles neither the ASIO SDK nor Windows' own crates, and links the Mac's
    /// accessibility and system crates instead.
    #[test]
    fn the_mac_list_names_what_the_mac_build_holds_and_nothing_of_windows() {
        let text = with_locale("en", || about_text(Platform::Mac));
        let lines: Vec<&str> = text
            .lines()
            .skip_while(|l| !l.starts_with("Built into Namplivi"))
            .collect();
        for line in [
            "wxWidgets: wxWindows Library Licence 3.1",
            "AccessKit: MIT / Apache 2.0",
            "objc2: MIT",
            "JUCE: GNU AGPL 3.0",
            "VST3 SDK: MIT",
            "NAM Core: MIT",
        ] {
            assert!(lines.contains(&line), "{line} in {text}");
        }
        for name in [
            "ASIO SDK",
            "windows-rs",
            "schannel",
            "NVDA controller client",
            "moderncom",
            "Expat",
        ] {
            assert!(
                !lines.iter().any(|l| l.starts_with(&format!("{name}: "))),
                "{name} in {text}"
            );
        }
        assert_eq!(lines.last(), Some(&"TONE3000 plugin: MIT"));
    }

    #[test]
    fn no_system_names_a_component_twice() {
        for platform in [Platform::Windows, Platform::Mac] {
            let mut names: Vec<&str> = components(platform).map(|(name, _, _)| name).collect();
            let count = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), count, "{platform:?}");
        }
    }
}
