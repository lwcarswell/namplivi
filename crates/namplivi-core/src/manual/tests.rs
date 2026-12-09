//! The tests of `manual`.

use super::*;
use crate::text::with_locale;

/// The rows of the shortcut tables of `page`: each command's label and its chords.
fn rows(page: &str) -> Vec<(String, String)> {
    page.split("<tr><td>")
        .skip(1)
        .map(|row| {
            let row = &row[..row.find("</td></tr>").expect("a closed row")];
            let (label, chords) = row.split_once("</td><td>").expect("two cells");
            (label.replace("&amp;", "&"), chords.replace("&amp;", "&"))
        })
        .collect()
}

#[test]
fn the_shortcut_table_lists_every_chord_of_the_registry_and_nothing_else() {
    for code in codes() {
        with_locale(code, || {
            let registry = Registry::standard(languages().len());
            let mut wanted: Vec<(String, String)> = registry
                .commands()
                .iter()
                .filter(|c| c.chord.is_some() || c.system.is_some())
                .map(|c| {
                    let mut chords = vec![c.chord.or(c.system).unwrap().written()];
                    chords.extend(c.alias.map(|a| a.written()));
                    (label(&command_label(c.id)), chords.join(" / "))
                })
                .collect();
            let mut found = rows(&page(code));
            // The table goes menu by menu, the registry in its own order: compare as sets.
            found.sort();
            wanted.sort();
            assert_eq!(
                found.len(),
                wanted.len(),
                "{code}: one row per command with a chord"
            );
            for ((label, chords), (wanted_label, wanted_chords)) in found.iter().zip(&wanted) {
                assert_eq!(label, wanted_label, "{code}");
                assert!(
                    chords.starts_with(wanted_chords.split(" / ").next().unwrap()),
                    "{code}: {label} is written {chords:?}, the registry says {wanted_chords:?}"
                );
            }
        });
    }
}

#[test]
fn the_emergency_mute_says_its_chord_answers_outside_the_window() {
    with_locale("fr", || {
        let row = rows(&page("fr"))
            .into_iter()
            .find(|(label, _)| label == "Coupure d'urgence" || label == "Coupure d’urgence")
            .expect("the emergency mute's row");
        assert_eq!(row.1, "Ctrl+Maj+Espace, aussi hors de la fenêtre");
    });
}

#[test]
fn each_language_of_the_interface_has_a_manual_in_its_language() {
    let mut interface: Vec<String> = languages().into_iter().map(|l| l.code).collect();
    let mut manuals: Vec<String> = codes().map(String::from).collect();
    interface.sort();
    manuals.sort();
    assert_eq!(manuals, interface);
    for code in codes() {
        let page = with_locale(code, || page(code));
        let lang = format!("<html lang=\"{}\">", code.replace('_', "-"));
        assert!(page.contains(&lang), "{code}");
        assert!(page.contains("<h1>"), "{code}: a title");
        assert!(page.contains("<table>"), "{code}: the shortcuts");
        assert!(
            !page.contains(SHORTCUTS),
            "{code}: the shortcuts' place filled"
        );
    }
}

/// The shape of a source: each heading's level, each list item, each paragraph, in order.
fn shape(source: &str) -> Vec<&'static str> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            if line.starts_with("### ") {
                "h3"
            } else if line.starts_with("## ") {
                "h2"
            } else if line.starts_with("# ") {
                "h1"
            } else if line.starts_with("- ") {
                "item"
            } else if line
                .split_once(". ")
                .is_some_and(|(n, _)| n.parse::<u8>().is_ok())
            {
                "numbered"
            } else {
                "paragraph"
            }
        })
        .collect()
}

#[test]
fn each_translation_has_the_french_manuals_headings_lists_and_paragraphs() {
    let french = shape(SOURCES.iter().find(|(c, _)| *c == "fr").unwrap().1);
    for (code, source) in SOURCES {
        assert_eq!(shape(source), french, "{code}");
    }
}

#[test]
fn a_label_loses_its_mnemonic_mark_and_a_trailing_one_in_brackets() {
    assert_eq!(label("&Fichier"), "Fichier");
    assert_eq!(label("ファイル(&F)"), "ファイル");
    assert_eq!(label("更新を確認(&U)…"), "更新を確認…");
}

#[test]
fn a_language_without_a_manual_gets_the_english_one() {
    assert_eq!(file_name("fr"), "manual.fr.html");
    assert_eq!(file_name("xx"), "manual.en.html");
    assert_eq!(web_folder("pt_BR"), "pt-br");
}
