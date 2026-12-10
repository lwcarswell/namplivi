//! The user's manual: one HTML page per language, written from `manual/<code>.md` with the table of
//! the shortcuts made from the command registry. Help > Manual writes the page of the interface's
//! language, and the release's workflow publishes the same pages through `namplivi-manual`: both
//! call [`page`], so the page read online is the page the application opens.

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::commands::{Command, CommandId, Menu, Registry};
use crate::platform::Platform;
use crate::text::{command_label, fill, languages, menu_title, plain, t};

/// Where the table of the shortcuts goes in a manual's source: the keys of the page's system.
const SHORTCUTS: &str = "<!-- shortcuts -->";

/// Where the table of the Mac's shortcuts goes, on every page: the published manual names the keys
/// of Windows everywhere else.
const MAC_SHORTCUTS: &str = "<!-- shortcuts-mac -->";

/// Where a sentence of the Mac's chapters names the chord of the audio configuration: written
/// from the registry, as the application writes it on a Mac.
const MAC_SETTINGS_CHORD: &str = "<!-- settings-chord-mac -->";

/// Each language's source, by the code `text::languages` gives it.
const SOURCES: [(&str, &str); 7] = [
    ("en", include_str!("../manual/en.md")),
    ("fr", include_str!("../manual/fr.md")),
    ("de", include_str!("../manual/de.md")),
    ("es", include_str!("../manual/es.md")),
    ("it", include_str!("../manual/it.md")),
    ("ja", include_str!("../manual/ja.md")),
    ("pt_BR", include_str!("../manual/pt_BR.md")),
];

/// The languages that have a manual, by their codes.
pub fn codes() -> impl Iterator<Item = &'static str> {
    SOURCES.iter().map(|(code, _)| *code)
}

/// The code of the manual for the interface language `code`: its own, or English's.
pub fn code_for(code: &str) -> &'static str {
    codes().find(|c| *c == code).unwrap_or("en")
}

/// The name of the manual's file for the language `code`, in the data folder.
pub fn file_name(code: &str) -> String {
    format!("manual.{}.html", code_for(code))
}

/// The folder of the manual in the language `code` on the web, below the site's address.
pub fn web_folder(code: &str) -> String {
    code_for(code).replace('_', "-").to_lowercase()
}

/// The site's first page: each language's manual, named in that language.
pub fn index() -> String {
    let mut html = String::from(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Namplivi</title>\n</head>\n<body>\n<main>\n<h1>Namplivi</h1>\n<ul>\n",
    );
    for code in codes() {
        html.push_str(&format!(
            "<li><a href=\"{}/\" lang=\"{}\">{}</a></li>\n",
            web_folder(code),
            code.replace('_', "-"),
            escape(&crate::text::language_name(code)),
        ));
    }
    html.push_str("</ul>\n</main>\n</body>\n</html>\n");
    html
}

/// The manual in the language `code`, a whole HTML page. Its shortcut table is read in the
/// interface's language: the caller has switched the interface to `code` first.
pub fn page(code: &str, platform: Platform) -> String {
    let code = code_for(code);
    let source = SOURCES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, source)| *source)
        .unwrap_or_default();
    let title = source
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .unwrap_or("Namplivi");
    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n");
    html.push_str(&format!("<html lang=\"{}\">\n", code.replace('_', "-")));
    html.push_str("<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str(&format!("<title>{}</title>\n", escape(title)));
    html.push_str(
        "<style>body{font-family:sans-serif;line-height:1.5;max-width:46em;margin:auto;padding:1em}\
         table{border-collapse:collapse}th,td{border:1px solid;padding:.25em .5em;text-align:left}</style>\n",
    );
    html.push_str("</head>\n<body>\n<main>\n");
    body(source, platform, &mut html);
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

/// The Markdown of `source` as HTML, written to `html`. Only what the manuals use: headings,
/// paragraphs, lists, links, inline code, emphasis, the shortcuts' places and the Mac's settings
/// chord.
fn body(source: &str, platform: Platform, html: &mut String) {
    for event in Parser::new_ext(source, Options::empty()) {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => html.push_str(&format!("<{}>", heading(level))),
                Tag::Paragraph => html.push_str("<p>"),
                Tag::List(Some(1)) => html.push_str("<ol>\n"),
                Tag::List(Some(start)) => html.push_str(&format!("<ol start=\"{start}\">\n")),
                Tag::List(None) => html.push_str("<ul>\n"),
                Tag::Item => html.push_str("<li>"),
                Tag::Emphasis => html.push_str("<em>"),
                Tag::Strong => html.push_str("<strong>"),
                Tag::Link { dest_url, .. } => {
                    html.push_str(&format!("<a href=\"{}\">", escape(&dest_url)));
                }
                // Holds the shortcuts' place, written below.
                Tag::HtmlBlock => {}
                other => panic!("the manual uses {other:?}, which it does not write"),
            },
            Event::End(tag) => match tag {
                TagEnd::HtmlBlock => {}
                TagEnd::Heading(level) => html.push_str(&format!("</{}>\n", heading(level))),
                TagEnd::Paragraph => html.push_str("</p>\n"),
                TagEnd::List(true) => html.push_str("</ol>\n"),
                TagEnd::List(false) => html.push_str("</ul>\n"),
                TagEnd::Item => html.push_str("</li>\n"),
                TagEnd::Emphasis => html.push_str("</em>"),
                TagEnd::Strong => html.push_str("</strong>"),
                TagEnd::Link => html.push_str("</a>"),
                other => panic!("the manual uses {other:?}, which it does not write"),
            },
            Event::Text(text) => html.push_str(&escape(&text)),
            Event::Code(code) => html.push_str(&format!("<code>{}</code>", escape(&code))),
            Event::SoftBreak => html.push('\n'),
            Event::HardBreak => html.push_str("<br>\n"),
            Event::Html(block) if block.trim() == SHORTCUTS => shortcuts(platform, html),
            Event::Html(block) if block.trim() == MAC_SHORTCUTS => shortcuts(Platform::Mac, html),
            Event::InlineHtml(mark) if mark.trim() == MAC_SETTINGS_CHORD => {
                html.push_str(&escape(&mac_settings_chord()));
            }
            other => panic!("the manual uses {other:?}, which it does not write"),
        }
    }
}

fn heading(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

/// The table of the shortcuts: one heading per menu of the menu bar, in its order, then the
/// commands outside it; under each, every command that has a chord, with its chords.
fn shortcuts(platform: Platform, html: &mut String) {
    let registry = Registry::standard(languages().len(), platform);
    let mut groups: Vec<(String, Vec<&Command>)> = Menu::ALL
        .iter()
        .map(|&menu| {
            let commands = registry
                .commands()
                .iter()
                .filter(|c| c.menu == Some(menu))
                .collect();
            (label(&menu_title(menu)), commands)
        })
        .collect();
    groups.push((
        t("Outside the menus"),
        registry
            .commands()
            .iter()
            .filter(|c| c.menu.is_none())
            .collect(),
    ));
    for (title, commands) in groups {
        let rows: Vec<(String, String)> = commands
            .into_iter()
            .filter_map(|command| {
                Some((
                    label(&command_label(command.id)),
                    chords(command, platform)?,
                ))
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        html.push_str(&format!("<h3>{}</h3>\n", escape(&title)));
        html.push_str(&format!(
            "<table>\n<thead><tr><th scope=\"col\">{}</th><th scope=\"col\">{}</th></tr></thead>\n<tbody>\n",
            escape(&t("Command")),
            escape(&t("Shortcut")),
        ));
        for (label, chords) in rows {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>\n",
                escape(&label),
                escape(&chords)
            ));
        }
        html.push_str("</tbody>\n</table>\n");
    }
}

/// The chord of the audio configuration on a Mac, in the interface's language.
fn mac_settings_chord() -> String {
    Registry::standard(languages().len(), Platform::Mac)
        .get(CommandId::AudioSettings)
        .chord
        .expect("the audio configuration has a chord")
        .written(Platform::Mac)
}

/// A command's chords as the table writes them, or `None` when it has none.
fn chords(command: &Command, platform: Platform) -> Option<String> {
    let everywhere = |chord: crate::chord::Chord| {
        fill(
            &t("{0}, also outside the window"),
            &[&chord.written(platform)],
        )
    };
    let mut written: Vec<String> = Vec::new();
    if let Some(chord) = command.chord {
        written.push(if command.system == Some(chord) {
            everywhere(chord)
        } else {
            chord.written(platform)
        });
    }
    written.extend(command.aliases.iter().map(|alias| alias.written(platform)));
    if let Some(system) = command.other_system_chord() {
        written.push(everywhere(system));
    }
    (!written.is_empty()).then(|| written.join(" / "))
}

/// A menu label as the manual writes it: without its mnemonic marks, nor the "(&X)" that a label
/// whose script has no letter to mark carries.
fn label(text: &str) -> String {
    let mut text = text.to_string();
    if let Some(at) = text.find("(&") {
        let mark: String = text[at..].chars().take(4).collect();
        if mark.ends_with(')') {
            text.replace_range(at..at + mark.len(), "");
        }
    }
    plain(text.trim_end())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests;
