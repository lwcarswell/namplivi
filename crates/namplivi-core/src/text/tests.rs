//! The tests of `text`: the catalogue checks among them.

use super::*;
use patois_build::po::PoDocument;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The catalogues and their template.
fn po_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("po")
}

fn template_path() -> PathBuf {
    po_folder().join("namplivi-core.pot")
}

fn source_folders() -> [PathBuf; 2] {
    ["namplivi-core", "namplivi"].map(|krate| workspace().join("crates").join(krate).join("src"))
}

fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
}

fn source_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for folder in source_folders() {
        rust_files(&folder, &mut files);
    }
    files
}

/// A template without its creation date, which xgettext writes anew on every run, nor the version
/// of the manifest, which a version's commit changes without touching a string.
fn undated(template: &str) -> String {
    template
        .replace("\r\n", "\n")
        .lines()
        .filter(|line| {
            !line.starts_with("\"POT-Creation-Date:") && !line.starts_with("\"Project-Id-Version:")
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn a_new_version_or_date_leaves_the_template_fresh() {
    let template = "msgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: namplivi-core 1.0.0\\n\"\n\
                    \"POT-Creation-Date: earlier\\n\"\n\nmsgid \"Mute\"\nmsgstr \"\"\n";
    let rebuilt = template
        .replace("1.0.0", "2.0.0")
        .replace("earlier", "later");
    assert_eq!(undated(template), undated(&rebuilt));
    assert_ne!(undated(template), undated(&rebuilt.replace("Mute", "Solo")));
}

/// The template xgettext makes from every call of `t` in the two crates' `src/`, made in a folder of
/// its own, so that a run beside this one never reads it half-written. Not `patois_build::gen_pot`,
/// which also reads every dependency marked `translatable`: wx-utils is, and the strings of its
/// dialogs and shortcut editor, which Namplivi does not use, would call for translations.
fn generated_template() -> String {
    let folder = std::env::temp_dir().join(format!("namplivi-pot-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    patois_build::gen_pot_from_dirs(
        &source_folders(),
        &folder,
        DOMAIN,
        env!("CARGO_PKG_VERSION"),
    )
    .unwrap_or_else(|e| {
        panic!("gen_pot_from_dirs: {e} (GNU gettext's xgettext must be on the PATH)")
    });
    let pot = folder.join(format!("{DOMAIN}.pot"));
    join_native_texts(&pot);
    let template = fs::read_to_string(&pot).unwrap();
    let _ = fs::remove_dir_all(&folder);
    template
}

/// The folders of the native code whose `tr()` texts the catalogues translate
/// (engine/text/text.h): the plugin's and the engine's, with their subfolders.
fn native_source_folders() -> [PathBuf; 2] {
    ["engine", "plugin"].map(|folder| workspace().join(folder))
}

fn native_files() -> Vec<PathBuf> {
    fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
        let mut found: Vec<PathBuf> = fs::read_dir(folder)
            .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
            .flatten()
            .map(|e| e.path())
            .collect();
        found.sort();
        for path in found {
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|e| e == "cpp" || e == "h") {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for folder in native_source_folders() {
        walk(&folder, &mut files);
    }
    files
}

/// Adds the native code's `tr()` texts to the template xgettext made from the Rust code, after
/// its own: a text both write is listed once, where the Rust code put it.
fn join_native_texts(pot: &Path) {
    let status = std::process::Command::new("xgettext")
        .args([
            "--join-existing",
            "--keyword=tr",
            "--language=C++",
            "--from-code=UTF-8",
            "--add-comments=TRANSLATORS",
            "--no-location",
            "--no-wrap",
        ])
        .arg(format!("--package-name={DOMAIN}"))
        .arg(format!("--package-version={}", env!("CARGO_PKG_VERSION")))
        .arg(format!("--output={}", pot.display()))
        .args(native_files())
        .status()
        .unwrap_or_else(|e| panic!("xgettext: {e} (GNU gettext's xgettext must be on the PATH)"));
    assert!(status.success(), "xgettext could not read the native texts");
    // A {0} reads to xgettext as a C++20 format string; patois-build drops the Rust side's flags
    // the same way, and the catalogues carry none.
    let template = fs::read_to_string(pot).unwrap();
    let kept: String = template
        .lines()
        .filter(|line| *line != "#, c++-format")
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(pot, kept).unwrap();
}

/// The msgids of the committed template, whose freshness is checked below.
fn template_strings() -> Vec<String> {
    PoDocument::parse(&fs::read_to_string(template_path()).unwrap())
        .entries
        .into_iter()
        .map(|e| e.msgid)
        .filter(|msgid| !msgid.is_empty())
        .collect()
}

fn placeholders(text: &str) -> Vec<usize> {
    (0..10)
        .filter(|i| text.contains(&format!("{{{i}}}")))
        .collect()
}

fn mnemonics(text: &str) -> usize {
    text.replace("&&", "").matches('&').count()
}

#[test]
fn the_template_lists_every_string_of_the_code() {
    let generated = generated_template();
    let path = template_path();
    let committed = fs::read_to_string(&path).unwrap_or_default();
    if undated(&committed) != undated(&generated)
        && std::env::var_os("NAMPLIVI_UPDATE_POT").is_some()
    {
        fs::write(&path, &generated).unwrap();
        return;
    }
    assert!(
        undated(&committed) == undated(&generated),
        "{} is out of date: run `cargo test -p namplivi-core the_template_lists_every_string_of_the_code` \
         with NAMPLIVI_UPDATE_POT=1",
        path.display()
    );
}

/// Whether `file` is a module of tests moved out of its parent: `tests.rs`, or a file under a
/// `tests` folder of `src`.
fn is_test_module(file: &Path) -> bool {
    let inside = file.strip_prefix(workspace()).unwrap_or(file);
    inside.file_stem().is_some_and(|s| s == "tests")
        || inside
            .parent()
            .is_some_and(|p| p.components().any(|c| c.as_os_str() == "tests"))
}

/// A call of `t`, written so that neither the lint nor this file's own scans read one here.
const CALL: &str = concat!("t", "(");

/// A call of patois's plural, written the same way.
const PLURAL_CALL: &str = concat!("n", "t", "(");

/// Whether the text before a match ends a word, so that the match starts one: `format(`,
/// `x.t(` and `fn t(` are no calls of `t`.
fn starts_a_call(before: &str) -> bool {
    !before
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && !before.trim_end().ends_with("fn")
}

/// The one-line literals passed to `t()` in `source`, as written, escapes included.
fn literals_of_t(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find(CALL) {
        let starts_word = starts_a_call(&rest[..at]);
        rest = &rest[at + CALL.len()..];
        let Some(body) = rest.trim_start().strip_prefix('"') else {
            continue;
        };
        if !starts_word {
            continue;
        }
        let mut literal = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => {
                    literal.push(c);
                    literal.extend(chars.next());
                }
                c => literal.push(c),
            }
        }
        found.push(literal);
    }
    found
}

/// The calls of `source` that xgettext would not put in the template, or that the catalogue checks
/// cannot judge: a `t()` whose argument is not a plain literal (a raw string, which patois-build
/// blanks before xgettext reads it, or a variable), and any plural. Comment lines, doc comments
/// included, may name `t()`.
fn calls_the_template_misses(source: &str) -> Vec<String> {
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .map(|line| format!("{line}\n"))
        .collect();
    let mut problems = Vec::new();
    for (at, _) in code.match_indices(PLURAL_CALL) {
        if starts_a_call(&code[..at]) {
            problems.push(
                "nt() is not extracted yet: teach the catalogue checks plurals first".to_string(),
            );
        }
    }
    for (at, _) in code.match_indices(CALL) {
        let argument = code[at + CALL.len()..].trim_start();
        // patois's own `t`, which only the text module calls, takes the msgid ours hands on.
        let wrapped = code[..at].ends_with("patois::");
        if starts_a_call(&code[..at]) && !wrapped && !argument.starts_with('"') {
            let shown: String = argument.chars().take(20).collect();
            problems.push(format!("t() needs a plain string literal: t({shown}"));
        }
    }
    problems
}

#[test]
fn every_call_of_t_takes_one_plain_literal() {
    let mut problems = Vec::new();
    // This file writes such calls in its messages and in the strings its tests scan.
    for file in source_files()
        .into_iter()
        .filter(|f| !f.ends_with("namplivi-core/src/text/tests.rs"))
    {
        let source = fs::read_to_string(&file).unwrap();
        for problem in calls_the_template_misses(&source) {
            problems.push(format!("{}: {problem}", file.display()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_raw_string_is_refused() {
    let problems = calls_the_template_misses(&"T(r\"raw\")".replace("T(", CALL));
    assert!(
        problems.len() == 1 && problems[0].contains("plain string literal"),
        "{problems:?}"
    );
}

#[test]
fn a_plural_is_refused_until_the_checks_know_plurals() {
    let problems =
        calls_the_template_misses(&"NT(\"one\", \"many\", n)".replace("NT(", PLURAL_CALL));
    assert!(
        problems.len() == 1 && problems[0].contains("nt() is not extracted yet"),
        "{problems:?}"
    );
}

#[test]
fn a_plain_literal_across_lines_and_a_definition_pass() {
    let source = "a = T(\"One\");\nb = T(\n    \"Two\"\n);\n/// T(label) in a comment\nfn T(msgid: &str)\nx.T(y); formaT(z);"
        .replace("T(", CALL);
    assert_eq!(calls_the_template_misses(&source), Vec::<String>::new());
}

/// xgettext reads every file of `src`, tests included. A string a test hands to `t()` reaches the
/// template, so it must be one the application says too.
#[test]
fn a_test_hands_t_only_strings_the_application_says() {
    let mut said = HashSet::new();
    let mut from_tests = Vec::new();
    let files = source_files();
    for file in &files {
        let source = fs::read_to_string(file).unwrap().replace("\r\n", "\n");
        let (code, tests) = if is_test_module(file) {
            ("", source.as_str())
        } else {
            source
                .split_once("#[cfg(test)]\nmod tests")
                .unwrap_or((source.as_str(), ""))
        };
        said.extend(literals_of_t(code));
        from_tests.extend(literals_of_t(tests).into_iter().map(|l| (l, file)));
    }
    let strays: Vec<String> = from_tests
        .into_iter()
        .filter(|(literal, _)| !said.contains(literal))
        .map(|(literal, file)| format!("{}: t(\"{literal}\")", file.display()))
        .collect();
    assert!(
        strays.is_empty(),
        "strings only tests say would enter the template:\n{}",
        strays.join("\n")
    );
}

#[test]
fn literals_of_t_are_read_as_written() {
    let source = "a = T(\"One\");\nb = T(\n    \"Two \\\"quoted\\\"\"\n);\nformaT(\"no\"); x.T(\"no\"); T(label)"
        .replace("T(", CALL);
    assert_eq!(literals_of_t(&source), ["One", "Two \\\"quoted\\\""]);
}

/// patois-build's lint: two literals joined by `+` inside `t()` would put the first alone in the
/// template.
#[test]
fn no_call_of_t_joins_literals() {
    let folders = source_folders();
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    patois_build::lint::check_sources(&folders).unwrap_or_else(|problems| panic!("{problems}"));
}

/// A chord a text writes by hand: a modifier joined to a key (`Ctrl+L`, `Shift+Tab`), or the word
/// Ctrl or Alt. A Mac would read it with Windows' names: a text takes its chords from the registry
/// or from `dialog_keys`, written for the platform. A function key alone is written the same on
/// both systems.
fn hand_written_chords(msgid: &str) -> Vec<String> {
    let words: Vec<&str> = msgid
        .split(|c: char| c.is_whitespace() || ",;:.()".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    words
        .into_iter()
        .filter(|word| {
            let modifier = ["Ctrl+", "Alt+", "Shift+"]
                .iter()
                .any(|m| word.contains(m) && word.len() > m.len());
            modifier || *word == "Ctrl" || *word == "Alt"
        })
        .map(String::from)
        .collect()
}

#[test]
fn a_hand_written_chord_is_found_and_a_key_name_alone_is_not() {
    assert_eq!(hand_written_chords("Ctrl+L comes back here."), ["Ctrl+L"]);
    assert_eq!(
        hand_written_chords("Tab and Shift+Tab: the chain"),
        ["Shift+Tab"]
    );
    assert_eq!(hand_written_chords("{0} Alt: the menu bar."), ["Alt"]);
    assert!(hand_written_chords("Shift with the arrows selects; F1: help, {0} copies.").is_empty());
}

/// No text of the catalogue writes a chord by hand ([`hand_written_chords`]), except the key
/// names a chord is written with.
#[test]
fn no_text_of_the_catalogue_writes_a_chord_by_hand() {
    let names = ["Ctrl", "Alt"];
    let found: Vec<(String, Vec<String>)> = template_strings()
        .into_iter()
        .filter(|msgid| !names.contains(&msgid.as_str()))
        .map(|msgid| {
            let chords = hand_written_chords(&msgid);
            (msgid, chords)
        })
        .filter(|(_, chords)| !chords.is_empty())
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

/// patois-build's lint: a translation ending in a shortcut its English lacks, which msgmerge
/// leaves behind when a label loses its shortcut.
#[test]
fn no_translation_ends_in_a_shortcut_its_english_lacks() {
    let catalogues = fs::read_dir(po_folder())
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "po"))
        .count();
    assert!(catalogues >= 1, "no catalogue under {:?}", po_folder());
    patois_build::lint::check_catalogs(&po_folder())
        .unwrap_or_else(|problems| panic!("{problems}"));
}

#[test]
fn every_catalogue_translates_every_string_and_nothing_else() {
    let strings = template_strings();
    let mut catalogues = 0;
    for entry in fs::read_dir(po_folder()).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "po") {
            continue;
        }
        let document = PoDocument::parse(&fs::read_to_string(&path).unwrap());
        catalogues += 1;
        let mut problems = Vec::new();
        let mut seen = HashSet::new();
        for e in document.entries.iter().filter(|e| !e.msgid.is_empty()) {
            if !seen.insert(&e.msgid) {
                problems.push(format!("twice: {:?}", e.msgid));
            }
            if !strings.contains(&e.msgid) {
                problems.push(format!("no longer in the code: {:?}", e.msgid));
            }
        }
        for text in &strings {
            match document.entries.iter().find(|e| e.msgid == *text) {
                None => problems.push(format!("missing: {text:?}")),
                Some(e) if e.msgstr.is_empty() || e.is_fuzzy => {
                    problems.push(format!("untranslated or fuzzy: {text:?}"))
                }
                Some(e) => {
                    if placeholders(text) != placeholders(&e.msgstr) {
                        problems.push(format!("placeholders differ: {text:?}"));
                    }
                    if mnemonics(text) != mnemonics(&e.msgstr) {
                        problems.push(format!("mnemonic count differs: {text:?}"));
                    }
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{}:\n{}",
            path.display(),
            problems.join("\n")
        );
    }
    assert!(catalogues >= 1, "no catalogue under {:?}", po_folder());
}

#[test]
fn seven_languages_ship_and_are_embedded() {
    let codes: Vec<String> = languages().into_iter().map(|l| l.code).collect();
    assert_eq!(codes, ["en", "de", "es", "fr", "it", "pt_BR", "ja"]);
    for (code, exit) in [
        ("en", "E&xit"),
        ("fr_FR", "&Quitter"),
        ("de", "&Beenden"),
        ("es", "&Salir"),
        ("it", "&Esci"),
        ("pt_BR", "Sai&r"),
        ("ja", "終了(&X)"),
    ] {
        with_locale(code, || assert_eq!(command_label(CommandId::Exit), exit));
    }
    assert_eq!(language_name("fr"), "Français");
    assert_eq!(language_name("pt_BR"), "Português (Brasil)");
}

#[test]
fn the_installer_refuses_a_processor_without_avx2_in_the_words_of_the_application() {
    let script = fs::read_to_string(workspace().join("installer/namplivi.iss")).unwrap();
    for code in languages().into_iter().map(|l| l.code) {
        let key = format!("{code}.NoAVX2=");
        let installer = script
            .lines()
            .find_map(|line| line.strip_prefix(&key))
            .unwrap_or_else(|| panic!("installer/namplivi.iss has no {key} line"));
        let application = with_locale(&code, crate::launch::avx2_refusal);
        assert_eq!(installer, application, "{code}");
    }
}

#[test]
fn no_file_reaches_patois_around_the_locale_guard() {
    let mut problems = Vec::new();
    for file in source_files().iter().filter(|f| {
        !f.ends_with("namplivi-core/src/text.rs") && !f.ends_with("namplivi-core/src/text/tests.rs")
    }) {
        let source = fs::read_to_string(file).unwrap();
        if source.contains("patois::") {
            problems.push(format!(
                "{}: names patois; use namplivi_core::text::t",
                file.display()
            ));
        }
        // A test calling it would lift the guard for the rest of its binary.
        if (source.contains("text::init(") || source.contains("text::init_without_wx("))
            && !file.ends_with("namplivi/src/main.rs")
        {
            problems.push(format!(
                "{}: calls text::init, which only main.rs may call; a test uses with_locale",
                file.display()
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
#[should_panic(expected = "with_locale")]
fn a_string_read_outside_with_locale_fails_at_once() {
    command_label(CommandId::Exit);
}

#[test]
fn a_language_command_names_its_language_in_itself() {
    let names = [
        "English",
        "Deutsch",
        "Español",
        "Français",
        "Italiano",
        "Português (Brasil)",
        "日本語",
    ];
    for interface in ["en", "fr", "ja"] {
        with_locale(interface, || {
            for (index, name) in names.iter().enumerate() {
                let index = u8::try_from(index).unwrap();
                assert_eq!(command_label(CommandId::Language(index)), *name);
            }
        });
    }
}

#[test]
fn the_meter_command_help_names_the_way_back_to_the_main_window() {
    let english = with_locale("en", || {
        command_help(CommandId::OpenNamMeter, crate::platform::Platform::Windows)
    });
    assert!(
        english.contains("From the meter, the same command goes back to the main window"),
        "{english}"
    );
    let french = with_locale("fr", || {
        command_help(CommandId::OpenNamMeter, crate::platform::Platform::Windows)
    });
    assert!(
        french.contains("Depuis le relevé, la même commande ramène à la fenêtre principale"),
        "{french}"
    );
}

#[test]
fn the_help_of_each_announcement_level_says_what_it_announces() {
    let help = |locale: &str| {
        with_locale(locale, || {
            [
                command_help(
                    CommandId::Verbosity(Verbosity::Minimal),
                    crate::platform::Platform::Windows,
                ),
                command_help(
                    CommandId::Verbosity(Verbosity::Normal),
                    crate::platform::Platform::Windows,
                ),
            ]
        })
    };
    assert_eq!(
        help("en"),
        [
            "Announce only the essentials. The journal keeps everything.",
            "Announce every result.",
        ]
    );
    assert_eq!(
        help("fr"),
        [
            "Annoncer seulement l’essentiel. Le Journal garde tout.",
            "Annoncer tous les résultats.",
        ]
    );
}

#[test]
fn fill_and_plain() {
    assert_eq!(
        fill("{0} ({1} occurrences.)", &["Saved", "3"]),
        "Saved (3 occurrences.)"
    );
    assert_eq!(plain("&Keyboard help"), "Keyboard help");
    assert_eq!(plain("Save && &quit"), "Save & quit");
}

/// Every shipped language carries wxWidgets' own catalogue, staged by the build script and
/// embedded by `patois::embed_wx_translations!`; a missing one would leave its stock strings in
/// English.
#[cfg(feature = "wx")]
#[test]
fn wxwidgets_catalogues_are_embedded_for_each_shipped_language() {
    use wxdragon::translations::TranslationsLoader;
    let mut embedded = wx::WxStdCatalogLoader.available_translations("wxstd");
    embedded.sort();
    assert_eq!(embedded, ["de", "es", "fr", "it", "ja", "pt_BR"]);
    for language in embedded {
        assert!(
            wx::WxStdCatalogLoader
                .load_catalog("wxstd-3.3", &language)
                .is_some(),
            "{language}"
        );
    }
}

/// wxWidgets' stock strings speak the language `text::init` gives Namplivi.
#[cfg(feature = "wx")]
#[test]
fn wxwidgets_stock_strings_take_the_language_of_namplivi() {
    use wxdragon::translations::translate;
    for (locale, cancel) in [
        ("fr", "&Annuler"),
        ("de", "Ab&brechen"),
        ("es", "&Cancelar"),
        ("it", "&Annulla"),
        ("ja", "キャンセル(&C)"),
        ("pt_BR", "&Cancelar"),
        ("en", "&Cancel"),
    ] {
        with_locale(locale, || {
            wx::init(locale);
            assert_eq!(translate("&Cancel"), cancel, "{locale}");
        });
    }
}

/// The names wxWidgets writes in a menu item's accelerator text, read through wxWidgets' own
/// lookup in the catalogue it loads for each translated language, are the names a chord writes in
/// that language. The stock labels of the same English text, outside the key context, keep
/// wxWidgets' own translation.
#[cfg(feature = "wx")]
#[test]
fn wxwidgets_names_the_keys_of_an_accelerator_as_namplivi_does() {
    use wxdragon::translations::translate;

    /// Puts wxWidgets back in English however the test ends, so that a failure here does not
    /// leave the next wx test of this process in French.
    struct BackToEnglish;
    impl Drop for BackToEnglish {
        fn drop(&mut self) {
            wx::init("en");
        }
    }

    let translated: Vec<String> = languages()
        .into_iter()
        .map(|l| l.code)
        .filter(|code| code != "en")
        .collect();
    assert_eq!(translated.len(), 6, "{translated:?}");
    for language in &translated {
        with_locale(language, || {
            let _english = BackToEnglish;
            wx::init(language);
            let names = crate::chord::wx_key_names();
            let read: Vec<(&str, String)> = names
                .iter()
                // A msgid with a context is stored as the context, the byte 4, then the msgid.
                .map(|(msgid, _)| (*msgid, translate(&format!("keyboard key\u{4}{msgid}"))))
                .collect();
            assert_eq!(read, names, "{language}");
            if language == "fr" {
                assert!(names.contains(&("Shift", "Maj".to_string())), "{names:?}");
                assert!(names.contains(&("Up", "haut".to_string())), "{names:?}");
                assert_eq!(translate("Delete"), "Supprimer");
                assert_eq!(translate("Up"), "Haut");
            }
        });
    }
}

#[test]
fn the_help_of_open_and_save_names_the_chain_and_not_the_audio_configuration() {
    let help = |locale: &str| {
        with_locale(locale, || {
            [CommandId::OpenProject, CommandId::SaveProject]
                .map(|id| command_help(id, crate::platform::Platform::Windows))
        })
    };
    assert_eq!(
        help("en"),
        [
            "Open a saved chain, after protecting unsaved changes. The audio configuration does not change; audio that was playing goes on through the opened chain.",
            "Save the chain: its blocks, their settings and the paths of their models and impulse responses. The audio configuration is not saved there. A .bak copy protects the previous save.",
        ]
    );
    assert_eq!(
        help("fr"),
        [
            "Ouvrir une chaîne enregistrée, après protection des modifications non enregistrées. La configuration audio ne change pas ; l’audio qui jouait continue avec la chaîne ouverte.",
            "Enregistrer la chaîne : ses blocs, leurs réglages et les chemins de leurs modèles et réponses impulsionnelles. La configuration audio n’y est pas enregistrée. Une copie .bak protège la sauvegarde précédente.",
        ]
    );
}

/// The commands that open a folder name the system's file manager: the Finder on the Mac, the
/// Explorer under Windows, in every language shipped.
#[test]
fn the_folder_commands_name_the_finder_on_the_mac_and_the_explorer_under_windows() {
    use crate::platform::Platform;
    let opening = [
        CommandId::OpenModelsFolder,
        CommandId::OpenImpulseResponsesFolder,
        CommandId::OpenLogFolder,
    ];
    // How each language writes the Explorer's name.
    let explorer = [
        ("en", "Explorer"),
        ("fr", "Explorateur"),
        ("de", "Explorer"),
        ("es", "Explorador"),
        ("it", "Esplora file"),
        ("ja", "エクスプローラー"),
        ("pt_BR", "Explorador de Arquivos"),
    ];
    for (locale, name) in explorer {
        for id in opening {
            let windows = with_locale(locale, || command_help(id, Platform::Windows));
            let mac = with_locale(locale, || command_help(id, Platform::Mac));
            assert!(windows.contains(name), "{locale} {id:?}: {windows}");
            assert!(!windows.contains("Finder"), "{locale} {id:?}: {windows}");
            assert!(mac.contains("Finder"), "{locale} {id:?}: {mac}");
            assert!(!mac.contains(name), "{locale} {id:?}: {mac}");
        }
    }
    assert_eq!(
        with_locale("fr", || command_help(
            CommandId::OpenLogFolder,
            Platform::Mac
        )),
        "Ouvrir le dossier du journal de diagnostic dans le Finder, le journal sélectionné, pour l’envoyer avec un rapport d’anomalie."
    );
}

#[test]
fn a_help_that_names_no_file_manager_is_the_same_on_both_systems() {
    use crate::platform::Platform;
    for id in [
        CommandId::SaveProject,
        CommandId::OpenNamMeter,
        CommandId::Folders,
    ] {
        assert_eq!(
            with_locale("fr", || command_help(id, Platform::Mac)),
            with_locale("fr", || command_help(id, Platform::Windows)),
        );
    }
}
