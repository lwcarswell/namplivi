//! The lexicon of pedalboard terms: each term fixed once per language, so that every batch of
//! strings, whenever it is written, says "block", "lane" or "bypassed" the same way. It is
//! enforced: in every catalogue, an entry whose English text holds a term as a whole word must
//! hold, in its translation, one of the forms the lexicon accepts for that language
//! (`every_catalogue_uses_the_lexicon`).
//!
//! The English forms are matched case-sensitively, so that a capitalised name ("Measure", the
//! button) is told from a common word ("measure"). The translated forms are matched as substrings
//! without case, so that one form covers its plural or feminine ("coupé" in "coupée"). A
//! mnemonic `&` inside a translated word hides it from the match, unless the term lists that
//! spelling with its `&` as a form of its own: Windows writes "Ay&uda" and "Aj&uda" for the Help
//! menu, whose first letter the File menu already takes.
//!
//! A new term goes into its area's list below, or a new list for a new area, with its forms in
//! every shipped language. A new language is one more entry in [`LANGUAGES`] and one more column
//! in every term; `scripts/po.py` reads this file and relies on that shape.

/// The shipped translations, by catalogue code (`po/<code>.po`), in the order of each term's
/// columns.
pub const LANGUAGES: [&str; 6] = ["fr", "de", "es", "it", "ja", "pt_BR"];

/// One term: its English forms, and the forms each translation accepts.
#[derive(Debug)]
pub struct Term {
    pub english: &'static [&'static str],
    /// One column per entry of [`LANGUAGES`], in its order. Compared without case.
    pub translations: [&'static [&'static str]; LANGUAGES.len()],
}

const fn term(
    english: &'static [&'static str],
    translations: [&'static [&'static str]; LANGUAGES.len()],
) -> Term {
    Term {
        english,
        translations,
    }
}

/// The chain and its structure.
static CHAIN: &[Term] = &[
    term(
        &["block", "blocks", "Block", "Blocks"],
        [
            &["bloc"],
            &["Block", "Blöcke", "B&lock"],
            &["bloque"],
            &["blocc"],
            &["ブロック"],
            &["bloco"],
        ],
    ),
    term(
        &["chain", "chains", "Chain"],
        [
            &["chaîne"],
            &["Kette"],
            &["cadena"],
            &["caten"],
            &["チェーン"],
            &["cadeia"],
        ],
    ),
    term(
        &["lane", "lanes", "Lane", "Lanes"],
        [
            &["voie"],
            &["Pfad"],
            &["vía"],
            &["percors"],
            &["レーン"],
            &["via"],
        ],
    ),
    term(
        &["section", "sections", "Section"],
        [
            &["section"],
            &["Abschnitt"],
            &["sección", "secciones"],
            &["sezion"],
            &["セクション"],
            &["seção", "seções"],
        ],
    ),
    term(
        &["parallel", "Parallel"],
        [
            &["parallèle"],
            &["parallel"],
            &["paralel"],
            &["parallel"],
            &["並列"],
            &["paralel"],
        ],
    ),
    term(
        &["bypass", "bypassed", "Bypass"],
        [
            &["contourner", "contourné"],
            &["Bypass"],
            &["omit"],
            &["bypass"],
            &["バイパス"],
            &["bypass"],
        ],
    ),
    term(
        &["selection", "Selection"],
        [
            &["sélection"],
            &["Auswahl"],
            &["selección"],
            &["selezion"],
            &["選択"],
            &["seleção"],
        ],
    ),
    term(
        &["clipboard", "Clipboard"],
        [
            &["presse-papiers"],
            &["Zwischenablage"],
            &["portapapeles"],
            &["appunti"],
            &["クリップボード"],
            &["área de transferência"],
        ],
    ),
    term(
        &["name", "names", "Name"],
        [
            &["nom"],
            &["Name"],
            &["nombre"],
            &["nome", "nomi"],
            &["名前"],
            &["nome"],
        ],
    ),
];

/// What a block does to the sound.
static SOUND: &[Term] = &[
    term(
        &["model", "models", "Model", "Models"],
        [
            &["modèle"],
            &["Modell"],
            &["modelo"],
            &["modell"],
            &["モデル"],
            &["modelo"],
        ],
    ),
    term(
        &["impulse response", "impulse responses", "Impulse response"],
        [
            &["réponse impulsionnelle", "réponses impulsionnelles"],
            &["Impulsantwort"],
            &["respuesta al impulso", "respuestas al impulso"],
            &["risposta all’impulso", "risposte all’impulso"],
            &["インパルスレスポンス"],
            &["resposta ao impulso", "respostas ao impulso"],
        ],
    ),
    term(
        &["gain", "Gain"],
        [
            &["gain"],
            &["Gain"],
            &["ganancia"],
            &["guadagn"],
            &["ゲイン"],
            &["ganho"],
        ],
    ),
    term(
        &["level", "levels"],
        [
            &["niveau"],
            &["Pegel", "Ebene"],
            &["nivel"],
            &["livell"],
            &["レベル"],
            &["nível", "níveis"],
        ],
    ),
    term(
        &["input", "inputs", "Input"],
        [
            &["entrée"],
            &["Eingang", "Eingänge"],
            &["entrada"],
            &["ingress"],
            &["入力"],
            &["entrada"],
        ],
    ),
    term(
        &["output", "outputs", "Output"],
        [
            &["sortie"],
            &["Ausgang", "Ausgänge"],
            &["salida"],
            &["uscit"],
            &["出力"],
            &["saída"],
        ],
    ),
    term(
        &["channel", "channels", "Channel"],
        [
            &["canal", "canaux"],
            &["Kanal", "Kanäle"],
            &["canal"],
            &["canal"],
            &["チャンネル"],
            &["canal", "canais"],
        ],
    ),
    term(
        &["mute", "muted", "Mute"],
        [
            &["couper", "coupé", "coupure"],
            &["stumm"],
            &["silenci"],
            &["silenzia"],
            &["ミュート"],
            &["silenci"],
        ],
    ),
    term(
        &["response", "responses", "Response"],
        [
            &["réponse"],
            &["Antwort"],
            &["respuesta"],
            &["rispost"],
            &["レスポンス"],
            &["resposta"],
        ],
    ),
    term(
        &["weights", "weight"],
        [
            &["poids"],
            &["Gewicht"],
            &["peso"],
            &["pesi", "peso"],
            &["重み"],
            &["peso"],
        ],
    ),
    term(
        &["size", "sizes", "Size"],
        [
            &["taille"],
            &["Größe"],
            &["tamaño"],
            &["dimension"],
            &["サイズ"],
            &["tamanho"],
        ],
    ),
    term(
        &["metadata", "Metadata"],
        [
            &["métadonnée"],
            &["Metadaten"],
            &["metadato"],
            &["metadat"],
            &["メタデータ"],
            &["metadado"],
        ],
    ),
    term(
        &["parameter", "parameters", "Parameter", "Parameters"],
        [
            &["paramètre"],
            &["Parameter"],
            &["parámetro"],
            &["parametr"],
            &["パラメーター"],
            &["parâmetro"],
        ],
    ),
    term(
        &["value", "values", "Value", "Values"],
        [
            &["valeur"],
            &["Wert"],
            &["valor"],
            &["valor"],
            &["値"],
            &["valor"],
        ],
    ),
    term(
        &["decibel", "decibels"],
        [
            &["décibel"],
            &["Dezibel"],
            &["decibelio"],
            &["decibel"],
            &["デシベル"],
            &["decibel", "decibéis"],
        ],
    ),
    term(
        &["guitar", "Guitar"],
        [
            &["guitare"],
            &["Gitarre"],
            &["guitarra"],
            &["chitarr"],
            &["ギター"],
            &["guitarra"],
        ],
    ),
    term(
        &["gate", "Gate"],
        [
            &["gate"],
            &["Gate"],
            &["puerta"],
            &["gate"],
            &["ゲート"],
            &["gate"],
        ],
    ),
    term(
        &["threshold", "Threshold"],
        [
            &["seuil"],
            &["Schwelle"],
            &["umbral"],
            &["sogli"],
            &["スレッショルド"],
            &["limiar"],
        ],
    ),
    term(
        &["ratio", "Ratio"],
        [
            &["ratio"],
            &["Ratio"],
            &["ratio"],
            &["rapport"],
            &["レシオ"],
            &["ratio"],
        ],
    ),
    term(
        &["compressor", "Compressor"],
        [
            &["compresseur"],
            &["Kompressor"],
            &["compresor"],
            &["compressor"],
            &["コンプレッサー"],
            &["compressor"],
        ],
    ),
    term(
        &["reverb", "Reverb"],
        [
            &["réverbération"],
            &["Hall"],
            &["reverberación"],
            &["riverber"],
            &["リバーブ"],
            &["reverb"],
        ],
    ),
];

/// The audio device, the engine and their measures.
static AUDIO: &[Term] = &[
    term(
        &["sample rate", "Sample rate"],
        [
            &["fréquence"],
            &["Abtastrate"],
            &["frecuencia de muestreo"],
            &["frequenza di campionamento"],
            &["サンプルレート"],
            &["taxa de amostragem"],
        ],
    ),
    term(
        &["latency"],
        [
            &["latence"],
            &["Latenz"],
            &["latencia"],
            &["latenz"],
            &["レイテンシー"],
            &["latência"],
        ],
    ),
    term(
        &["engine", "Engine"],
        [
            &["moteur"],
            &["Engine"],
            &["motor"],
            &["motor"],
            &["エンジン"],
            &["motor"],
        ],
    ),
    term(
        &["device", "devices", "Device"],
        [
            &["périphérique"],
            &["Gerät"],
            &["dispositivo"],
            &["dispositiv"],
            &["デバイス"],
            &["dispositivo"],
        ],
    ),
    term(
        &["meter"],
        [
            &["relevé"],
            &["Messanzeige"],
            &["medidor"],
            &["misuratore"],
            &["メーター"],
            &["medidor"],
        ],
    ),
    term(
        &["Measure"],
        [
            &["relever"],
            &["messen"],
            &["medir"],
            &["misura"],
            &["測定"],
            &["medir"],
        ],
    ),
    term(
        &["configuration", "Configuration"],
        [
            &["configuration"],
            &["Konfiguration"],
            &["configuración"],
            &["configurazion"],
            &["構成"],
            &["configuração"],
        ],
    ),
    term(
        &["period", "periods", "Period"],
        [
            &["période"],
            &["Periode"],
            &["período"],
            &["period"],
            &["周期"],
            &["período"],
        ],
    ),
    term(
        &["samples"],
        [
            &["échantillon"],
            &["Sample"],
            &["muestra"],
            &["campion"],
            &["サンプル"],
            &["amostra"],
        ],
    ),
    term(
        &["second", "seconds"],
        [
            &["seconde"],
            &["Sekunde"],
            &["segundo"],
            &["second"],
            &["秒"],
            &["segundo"],
        ],
    ),
    term(
        &["peak", "Peak"],
        [
            &["crête"],
            &["Spitze"],
            &["pico"],
            &["picco", "picchi"],
            &["ピーク"],
            &["pico"],
        ],
    ),
    term(
        &["magnitude"],
        [
            &["module"],
            &["Betrag"],
            &["magnitud"],
            &["modulo"],
            &["絶対値"],
            &["magnitude"],
        ],
    ),
];

/// The windows around the chain, and the files it reads and saves.
static WORKSPACE: &[Term] = &[
    term(
        &["tab", "tabs"],
        [
            &["onglet"],
            &["Tab"],
            &["pestaña"],
            &["scheda", "schede"],
            &["タブ"],
            &["aba"],
        ],
    ),
    term(
        &["journal", "Journal"],
        [
            &["journal"],
            &["Protokoll"],
            &["registro"],
            &["registro"],
            &["ジャーナル"],
            &["diário"],
        ],
    ),
    term(
        &["palette"],
        [
            &["palette"],
            &["Palette"],
            &["paleta"],
            &["palette"],
            &["パレット"],
            &["paleta"],
        ],
    ),
    term(
        &["project", "Project"],
        [
            &["projet"],
            &["Projekt"],
            &["proyecto"],
            &["progett"],
            &["プロジェクト"],
            &["projeto"],
        ],
    ),
    term(
        &["file", "files", "File"],
        [
            &["fichier"],
            &["Datei"],
            &["archivo"],
            &["file"],
            &["ファイル"],
            &["arquivo"],
        ],
    ),
    term(
        &["folder", "folders", "Folder"],
        [
            &["dossier"],
            &["Ordner"],
            &["carpeta"],
            &["cartell"],
            &["フォルダー"],
            &["pasta"],
        ],
    ),
    term(
        &["format", "formats", "Format"],
        [
            &["format"],
            &["Format"],
            &["formato"],
            &["format"],
            &["形式"],
            &["formato"],
        ],
    ),
    term(
        &["version", "versions", "Version"],
        [
            &["version"],
            &["Version"],
            &["versión", "versiones"],
            &["version"],
            &["バージョン"],
            &["versão", "versões"],
        ],
    ),
    // The model browser, and the web browser TONE3000's sign-in opens, which Spanish and Italian
    // name otherwise.
    term(
        &["browser", "Browser"],
        [
            &["navigateur"],
            &["Browser"],
            &["explorador", "navegador"],
            &["esplora", "browser"],
            &["ブラウザー"],
            &["navegador"],
        ],
    ),
];

/// The interface itself: its windows, its commands, and what it says.
static INTERFACE: &[Term] = &[
    term(
        &["application", "applications", "Application"],
        [
            &["application"],
            &["Anwendung"],
            &["aplicación", "aplicaciones"],
            &["applicazion"],
            &["アプリ"],
            &["aplicativo"],
        ],
    ),
    term(
        &["interface", "Interface"],
        [
            &["interface"],
            &["Oberfläche", "Interface"],
            &["interfaz", "interfaces"],
            &["interfacc"],
            &["インターフェイス"],
            &["interface"],
        ],
    ),
    term(
        &["window", "windows", "Window"],
        [
            &["fenêtre"],
            &["Fenster"],
            &["ventana"],
            &["finestr"],
            &["ウィンドウ"],
            &["janela"],
        ],
    ),
    term(
        &["pane", "panes", "Pane"],
        [
            &["volet"],
            &["Bereich"],
            &["panel"],
            &["riquadr"],
            &["ペイン"],
            &["painel", "painéis"],
        ],
    ),
    term(
        &["menu", "menus", "Menu"],
        [
            &["menu"],
            &["Menü"],
            &["menú"],
            &["menu"],
            &["メニュー"],
            &["menu"],
        ],
    ),
    term(
        &["list", "lists", "List"],
        [
            &["liste"],
            &["Liste"],
            &["lista"],
            &["elenc"],
            &["リスト"],
            &["lista"],
        ],
    ),
    term(
        &["command", "commands", "Command", "Commands"],
        [
            &["commande"],
            &["Befehl"],
            &["comando"],
            &["comand"],
            &["コマンド"],
            &["comando"],
        ],
    ),
    // The second form of each column is the signature's public key, which ship-shape names: the
    // whole phrase, so that it never passes for a keyboard key.
    term(
        &["key", "keys", "Key"],
        [
            &["touche", "clé publique"],
            &["Taste", "öffentlicher Schlüssel"],
            &["tecla", "clave pública"],
            &["tast", "chiave pubblica"],
            &["キー", "公開鍵"],
            &["tecla", "chave pública"],
        ],
    ),
    term(
        &["search", "Search"],
        [
            &["recherche"],
            &["Such"],
            &["búsqueda", "busca"],
            &["cerca"],
            &["検索"],
            &["pesquis"],
        ],
    ),
    term(
        &["help", "Help"],
        [
            &["aide"],
            &["Hilfe"],
            &["ayuda", "ay&uda"],
            &["guida"],
            &["ヘルプ"],
            &["ajuda", "aj&uda", "a&juda"],
        ],
    ),
    term(
        &["context", "Context"],
        [
            &["contexte"],
            &["Kontext"],
            &["contexto"],
            &["contest"],
            &["コンテキスト"],
            &["contexto"],
        ],
    ),
    term(
        &["language", "languages", "Language"],
        [
            &["langue"],
            &["Sprache"],
            &["idioma"],
            &["lingu"],
            &["言語"],
            &["idioma"],
        ],
    ),
    term(
        &[
            "announcement",
            "announcements",
            "Announcement",
            "Announcements",
        ],
        [
            &["annonce"],
            &["Ansage"],
            &["anuncio"],
            &["annunci"],
            &["アナウンス"],
            &["anúncio"],
        ],
    ),
    term(
        &["event", "events", "Event", "Events"],
        [
            &["événement"],
            &["Ereignis"],
            &["evento"],
            &["event"],
            &["イベント"],
            &["evento"],
        ],
    ),
    term(
        &["error", "errors", "Error"],
        [
            &["erreur"],
            &["Fehler"],
            &["error"],
            &["error"],
            &["エラー"],
            &["erro"],
        ],
    ),
    term(
        &["screen reader", "screen readers"],
        [
            &["lecteur d’écran"],
            &["Screenreader"],
            &["lector de pantalla", "lectores de pantalla"],
            &["screen reader"],
            &["スクリーンリーダー"],
            &["leitor de tela"],
        ],
    ),
];

/// Every list of terms, one per area.
pub static AREAS: &[&[Term]] = &[CHAIN, SOUND, AUDIO, WORKSPACE, INTERFACE];

/// Every term.
pub fn terms() -> impl Iterator<Item = &'static Term> {
    AREAS.iter().flat_map(|area| area.iter())
}

/// Whether `text` holds `word` as a whole word, case-sensitively.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// What a translation of `english` into `language` breaks of the lexicon: the terms it holds in
/// English and misses in the translation. A language without a column breaks nothing.
pub fn breaches(english: &str, language: &str, translated: &str) -> Vec<&'static str> {
    let Some(column) = LANGUAGES.iter().position(|l| *l == language) else {
        return Vec::new();
    };
    let lower = translated.to_lowercase();
    terms()
        .filter_map(|term| {
            let word = term.english.iter().find(|w| has_word(english, w))?;
            let kept = term.translations[column]
                .iter()
                .any(|f| lower.contains(&f.to_lowercase()));
            (!kept).then_some(*word)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use patois_build::po::PoDocument;
    use std::path::Path;

    #[test]
    fn a_term_is_found_as_a_whole_word_and_with_its_case() {
        assert!(has_word("Lane delay", "Lane"));
        assert!(!has_word("Blocking", "Block"));
        assert!(!has_word("measure the level", "Measure"));
        assert!(has_word("choose Measure again.", "Measure"));
        assert!(has_word("Effective sample rate: {0} Hz.", "sample rate"));
    }

    #[test]
    fn a_translation_that_misses_a_term_breaches_the_lexicon() {
        assert!(breaches("Lane delay", "fr", "Retard de la voie").is_empty());
        assert_eq!(
            breaches("Mute this lane", "fr", "Couper cette piste"),
            ["lane"]
        );
        assert!(breaches("Output muted.", "fr", "Sortie coupée.").is_empty());
        assert!(breaches("Block copied.", "xx", "anything").is_empty());
    }

    #[test]
    fn every_term_has_every_language() {
        for term in terms() {
            assert!(!term.english.is_empty());
            for (language, forms) in LANGUAGES.iter().zip(&term.translations) {
                assert!(!forms.is_empty(), "{:?} in {language}", term.english);
            }
        }
    }

    #[test]
    fn every_catalogue_uses_the_lexicon() {
        let catalogues = Path::new(env!("CARGO_MANIFEST_DIR")).join("po");
        let mut problems = Vec::new();
        // Every catalogue present, so that a language added without its column is reported
        // rather than skipped.
        let mut found: Vec<String> = std::fs::read_dir(&catalogues)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "po"))
            .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        found.sort();
        for language in &found {
            if !LANGUAGES.contains(&language.as_str()) {
                problems.push(format!("{language}: no column in the lexicon"));
            }
        }
        for language in LANGUAGES {
            if !found.iter().any(|f| f == language) {
                problems.push(format!("{language}: a column without a catalogue"));
                continue;
            }
            let path = catalogues.join(format!("{language}.po"));
            let text = std::fs::read_to_string(&path).unwrap();
            for entry in PoDocument::parse(&text).entries {
                let translated = &entry.msgstr;
                if entry.msgid.is_empty() || translated.is_empty() {
                    continue;
                }
                for word in breaches(&entry.msgid, language, translated) {
                    problems.push(format!(
                        "{language}: {word:?} in {:?} -> {translated:?}",
                        entry.msgid
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
