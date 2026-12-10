//! Compiles each catalogue, `po/<lang>.po`, into `locale/<lang>/LC_MESSAGES/namplivi-core.mo` with
//! GNU gettext's msgfmt, which `patois::embed_domain!` then embeds in the library. The `.mo`
//! files are build outputs, ignored by Git.
//! With the `wx` feature, it also puts wxWidgets' own catalogues of the same languages where
//! `patois::embed_wx_translations!` looks for them.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The languages shipped: one per `po/<lang>.po`.
fn languages() -> Vec<String> {
    let mut languages: Vec<String> = fs::read_dir("po")
        .expect("crates/namplivi-core/po, the catalogues")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "po"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
        .collect();
    languages.sort();
    languages
}

fn mo_path(language: &str) -> PathBuf {
    Path::new("locale")
        .join(language)
        .join("LC_MESSAGES")
        .join("namplivi-core.mo")
}

/// Writes `bytes` to `file`, its folder made, only when they differ from what is there: an
/// unchanged catalogue does not rebuild the crate.
fn write_if_changed(file: &Path, bytes: &[u8]) {
    if fs::read(file).ok().as_deref() == Some(bytes) {
        return;
    }
    let folder = file.parent().expect("a file in a folder");
    fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    fs::write(file, bytes).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
}

/// Each catalogue goes through msgfmt into `OUT_DIR`, then to `locale/` when it differs from what
/// is there. A missing msgfmt stops the build, and so does a catalogue it refuses: never an
/// executable in English alone. Not `patois_build::compile_translations`, which only warns in
/// both cases, and tells Cargo to watch `locale/`, which it writes into: every Cargo command would
/// run this script again and rebuild the crate and all that depends on it.
fn compile_catalogues(languages: &[String], profile: &str) {
    if Command::new("msgfmt").arg("--version").output().is_err() {
        panic!(
            "msgfmt was not found on the PATH. Namplivi's catalogues are compiled by GNU gettext: \
             install it (on Windows: winget install mlocati.GetText, which puts msgfmt, xgettext \
             and msgmerge on the machine's PATH), open a new terminal, then build again."
        );
    }
    println!("cargo:rerun-if-changed=po");
    // `patois::embed_wx_translations!` embeds nothing without the profile, which Cargo gives build
    // scripts alone.
    println!("cargo:rustc-env=PROFILE={profile}");
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets OUT_DIR for build scripts"));
    for language in languages {
        let po = Path::new("po").join(format!("{language}.po"));
        let compiled = out.join(format!("{language}.mo"));
        let status = Command::new("msgfmt")
            .arg(&po)
            .arg("-o")
            .arg(&compiled)
            .status()
            .unwrap_or_else(|e| panic!("msgfmt: {e}"));
        assert!(
            status.success(),
            "msgfmt could not compile {}: its message is above",
            po.display()
        );
        let bytes = fs::read(&compiled).unwrap_or_else(|e| panic!("{}: {e}", compiled.display()));
        write_if_changed(&mo_path(language), &bytes);
    }
}

/// wxWidgets' stock strings (OK, Cancel...) are translated by its own catalogues, `wxstd`. The
/// macro reads them under `$WXDRAGON_SYS_BUILD_DIR/share/locale`, where wxdragon-sys installs
/// wxWidgets' catalogues as they are, with wxWidgets' own key names (`Ctrl+Majuscule+S`). That
/// folder is shared by every worktree, so nothing is written there: wxWidgets' source, which
/// `WXWIDGETS_DIR` names, ships them compiled as `locale/<lang>.mo`, and each shipped language's is
/// staged under `OUT_DIR`, its key names replaced by Namplivi's (`with_namplivi_key_names`). The
/// crate's compilation gets `WXDRAGON_SYS_BUILD_DIR` pointing there, which overrides the Cargo
/// configuration's for that compilation alone. A language without one stops the build, rather
/// than leave its buttons in English unnoticed.
fn stage_wx_catalogues(languages: &[String]) {
    println!("cargo:rerun-if-env-changed=WXWIDGETS_DIR");
    println!("cargo:rerun-if-changed=src/chord.rs");
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets OUT_DIR for build scripts"));
    let source = env::var("WXWIDGETS_DIR").unwrap_or_else(|_| {
        panic!(
            "WXWIDGETS_DIR is not set: .cargo/config.toml sets it for debug builds, \
             scripts/build_release.cmd for release ones"
        )
    });
    let build_dir = out.join("wxstd");
    println!(
        "cargo:rustc-env=WXDRAGON_SYS_BUILD_DIR={}",
        build_dir.display()
    );
    let staged = build_dir.join("share/locale");
    let key_table = wx_key_table(Path::new(&source));
    for language in languages {
        let from = Path::new(&source)
            .join("locale")
            .join(format!("{language}.mo"));
        println!("cargo:rerun-if-changed={}", from.display());
        if !from.is_file() {
            panic!(
                "wxWidgets' catalogue for {language}, {}: not found; its stock strings would stay \
                 in English",
                from.display()
            );
        }
        let bytes =
            with_namplivi_key_names(&from, &out.join(format!("{language}.mo")), &key_table, &out);
        write_if_changed(
            &staged.join(language).join("LC_MESSAGES").join("wxstd.mo"),
            &bytes,
        );
    }
}

// The chord module itself, so that the key names below are the ones a chord writes. Its
// `crate::text::t` is this script's `text::t`, which reads the catalogue being staged; its `fill`
// is the crate's own.
#[allow(dead_code)]
#[path = "src/chord.rs"]
mod chord;

#[allow(dead_code)]
#[path = "src/platform.rs"]
mod platform;

#[path = "src/text/fill.rs"]
mod fill;

mod text {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CATALOGUE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    }

    /// From now on [`t`] translates through `catalogue`, msgid to msgstr.
    pub fn read_from(catalogue: HashMap<String, String>) {
        CATALOGUE.set(catalogue);
    }

    /// As gettext does at run time: a msgid without a translation stays as it is.
    pub fn t(msgid: &str) -> String {
        CATALOGUE.with_borrow(|c| c.get(msgid).cloned().unwrap_or_else(|| msgid.to_string()))
    }

    pub use super::fill::fill;
}

/// The context under which wxWidgets translates the names it writes in an accelerator's text.
const KEY_CONTEXT: &str = "keyboard key";

/// wxWidgets' catalogue `wx_mo`, with the msgstr of each key name it writes in a menu item's
/// accelerator text replaced by the name Namplivi's catalogue `namplivi_mo` gives the same key,
/// compiled anew by msgfmt. Without it, wxWidgets rewrites the English accelerator text of each
/// menu item with its own names (`Ctrl+Majuscule+S`), which are not those of the palette and the
/// help (`Ctrl+Maj+S`).
///
/// wxWidgets reads an accelerator by each name of `key_table`, in English and as the staged
/// catalogue translates it, ignoring case; the first that matches gives the key. So the build
/// stops when a name Namplivi gives equals, ignoring case, a name of `key_table` that belongs to
/// another key code, in English or as translated: by `wx_mo` for a name it translates and
/// Namplivi does not replace, by Namplivi for one it replaces. A name of the same key code, such
/// as `Escape` for the key wxWidgets writes `Esc`, is no clash.
fn with_namplivi_key_names(
    wx_mo: &Path,
    namplivi_mo: &Path,
    key_table: &[(String, String)],
    work: &Path,
) -> Vec<u8> {
    let stem = wx_mo
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("a catalogue named <lang>.mo");
    let wx_po = work.join(format!("wxstd-{stem}.po"));
    let namplivi_po = work.join(format!("namplivi-{stem}.po"));
    unformat(wx_mo, &wx_po);
    unformat(namplivi_mo, &namplivi_po);

    let namplivi = read_text(&namplivi_po);
    text::read_from(
        entries(&namplivi)
            .into_iter()
            .filter(|e| e.context.is_none() && !e.msgstr.is_empty())
            .map(|e| (e.msgid, e.msgstr))
            .collect(),
    );
    let names = chord::wx_key_names();

    let wx = read_text(&wx_po);
    let wx_entries = entries(&wx);
    let code_of = |msgid: &str| {
        key_table
            .iter()
            .find(|(_, name)| name == msgid)
            .map(|(code, _)| code.as_str())
    };
    let translated = |wx_name: &str| {
        names
            .iter()
            .find(|(msgid, _)| *msgid == wx_name)
            .map(|(_, name)| name.clone())
            .or_else(|| {
                wx_entries
                    .iter()
                    .find(|e| {
                        e.context.as_deref() == Some(KEY_CONTEXT)
                            && e.msgid == wx_name
                            && !e.msgstr.is_empty()
                    })
                    .map(|e| e.msgstr.clone())
            })
    };
    for (msgid, name) in &names {
        let code = code_of(msgid).unwrap_or_else(|| {
            panic!("wxWidgets' key table has no name {msgid:?}, which chord.rs says it writes")
        });
        let lower = name.to_lowercase();
        let clash = key_table.iter().find(|(other, wx_name)| {
            other != code
                && (wx_name.to_lowercase() == lower
                    || translated(wx_name).is_some_and(|t| t.to_lowercase() == lower))
        });
        if let Some((_, wx_name)) = clash {
            panic!(
                "{}: Namplivi names the key {msgid:?} {name:?}, which wxWidgets reads as the key \
                 {wx_name:?}",
                namplivi_mo.display(),
            );
        }
    }
    let replaced = |e: &Entry| {
        e.context.as_deref() == Some(KEY_CONTEXT)
            && names.iter().any(|(msgid, _)| e.msgid == *msgid)
    };
    let mut po: String = wx_entries
        .iter()
        .filter(|e| !replaced(e))
        .map(|e| format!("{}\n\n", e.text.trim_end()))
        .collect();
    for (msgid, name) in &names {
        po.push_str(&format!(
            "msgctxt {}\nmsgid {}\nmsgstr {}\n\n",
            quote(KEY_CONTEXT),
            quote(msgid),
            quote(name)
        ));
    }
    let edited_po = work.join(format!("wxstd-{stem}-keys.po"));
    let edited_mo = work.join(format!("wxstd-{stem}-keys.mo"));
    fs::write(&edited_po, po).unwrap_or_else(|e| panic!("{}: {e}", edited_po.display()));
    let status = Command::new("msgfmt")
        .arg(&edited_po)
        .arg("-o")
        .arg(&edited_mo)
        .status()
        .unwrap_or_else(|e| panic!("msgfmt: {e}"));
    assert!(
        status.success(),
        "msgfmt could not compile {}: its message is above",
        edited_po.display()
    );
    fs::read(&edited_mo).unwrap_or_else(|e| panic!("{}: {e}", edited_mo.display()))
}

/// The names by which wxWidgets reads a key in an accelerator, each with its key code: the
/// modifiers, each its own code, then every name and display name of the key table `wxKeyNames`
/// in its source, in the table's order.
fn wx_key_table(source: &Path) -> Vec<(String, String)> {
    let file = source.join("src/common/accelcmn.cpp");
    println!("cargo:rerun-if-changed={}", file.display());
    let code = read_text(&file);
    let table = code
        .split_once("wxKeyNames[] =")
        .and_then(|(_, rest)| rest.split_once("};"))
        .map(|(table, _)| table)
        .unwrap_or_else(|| panic!("{}: no table wxKeyNames", file.display()));
    let marker = format!("wxTRANSLATE_IN_CONTEXT({}, \"", quote(KEY_CONTEXT));
    let mut names: Vec<(String, String)> = ["Ctrl", "Alt", "Shift"]
        .into_iter()
        .map(|m| (m.to_string(), m.to_string()))
        .collect();
    for line in table.lines().map(str::trim) {
        let Some(row) = line.strip_prefix('{') else {
            continue;
        };
        let key_code = row.split(',').next().unwrap_or_default().trim();
        for part in row.split(marker.as_str()).skip(1) {
            let (name, _) = part
                .split_once('"')
                .unwrap_or_else(|| panic!("{}: unterminated name in {line}", file.display()));
            names.push((key_code.to_string(), name.to_string()));
        }
    }
    assert!(
        names.len() > 3,
        "{}: no key name read from wxKeyNames",
        file.display()
    );
    names
}

/// `mo` back to a catalogue's text, one line per string where it has no line break.
fn unformat(mo: &Path, po: &Path) {
    let status = Command::new("msgunfmt")
        .arg("--no-wrap")
        .arg(mo)
        .arg("-o")
        .arg(po)
        .status()
        .unwrap_or_else(|e| panic!("msgunfmt, which GNU gettext installs with msgfmt: {e}"));
    assert!(
        status.success(),
        "msgunfmt could not read {}: its message is above",
        mo.display()
    );
}

fn read_text(file: &Path) -> String {
    fs::read_to_string(file)
        .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
        .replace("\r\n", "\n")
}

/// One entry of a catalogue as msgunfmt writes it, its own text kept as it is.
struct Entry<'a> {
    text: &'a str,
    context: Option<String>,
    msgid: String,
    /// The singular form, for an entry with plurals.
    msgstr: String,
}

/// The entries of `po`, as msgunfmt writes it: a blank line between two entries, a string on
/// several lines continued by lines that open with a quote.
fn entries(po: &str) -> Vec<Entry<'_>> {
    po.split("\n\n")
        .filter(|text| !text.trim().is_empty())
        .map(|text| {
            let mut fields: Vec<(&str, String)> = Vec::new();
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                if line.starts_with('"') {
                    let (_, value) = fields
                        .last_mut()
                        .expect("a continued string follows a keyword");
                    value.push_str(&unquote(line));
                } else if let Some((keyword, value)) = line.split_once(' ') {
                    fields.push((keyword, unquote(value)));
                }
            }
            let field = |keyword: &str| {
                fields
                    .iter()
                    .find(|(k, _)| *k == keyword)
                    .map(|(_, v)| v.clone())
            };
            Entry {
                text,
                context: field("msgctxt"),
                msgid: field("msgid").unwrap_or_default(),
                msgstr: field("msgstr")
                    .or_else(|| field("msgstr[0]"))
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn unquote(quoted: &str) -> String {
    let inner = quoted
        .trim()
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or_else(|| panic!("not a quoted string: {quoted}"));
    let mut text = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some(other) => text.push(other),
            None => panic!("a string ending in a backslash: {quoted}"),
        }
    }
    text
}

fn quote(text: &str) -> String {
    let escaped = text
        .replace('\\', r"\\")
        .replace('"', "\\\"")
        .replace('\n', r"\n")
        .replace('\t', r"\t");
    format!("\"{escaped}\"")
}

fn main() {
    let languages = languages();
    let profile = env::var("PROFILE").expect("Cargo sets PROFILE for build scripts");
    compile_catalogues(&languages, &profile);
    if env::var_os("CARGO_FEATURE_WX").is_some() {
        stage_wx_catalogues(&languages);
    }
}
