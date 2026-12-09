//! The NAM model of a block: which file it plays, what that file says about itself, and the rule
//! that keeps a model at its own sample rate. Run at another rate, a model does not fail: it just
//! sounds slightly wrong, which nobody may notice. The chain runs at `CHAIN_SAMPLE_RATE` whatever
//! the device's rate, behind the engine's resampling boundary, so only that rate is admitted.
//!
//! Reading a `.nam` file is the application's business; what is decided from it lives here.

use crate::impulse::ImpulseResponseAsset;
use crate::text::{fill, t};

/// The rate every block of the chain runs at, whatever the device's.
pub const CHAIN_SAMPLE_RATE: u32 = 48_000;

/// The most sizes a model container may offer, as the engine accepts them.
pub const MAX_SIZES: usize = 16;

/// What a block remembers of its model: the file, its content's fingerprint, and the sample rate
/// the user agreed to try when the file does not say its own. The engine checks the fingerprint
/// again when it loads the file, so a file changed since it was chosen is refused.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelAsset {
    pub path: String,
    /// SHA-256 of the file's content, in lower-case hexadecimal.
    pub sha256: String,
    /// Only for a file that declares no sample rate, and only the rate the user agreed to.
    pub assumed_sample_rate: Option<u32>,
    /// The size chosen inside a container, always named for one; `None` for an ordinary model.
    /// The engine loads that size and never changes it while the sound plays.
    pub submodel: Option<u8>,
}

/// One size inside a container: what it costs, and what it declares, completed by what the
/// container declares for all of its sizes. The last size of a container is its largest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelSize {
    /// How many weights it has: what it costs to compute.
    pub weights: usize,
    pub sample_rate: Option<f64>,
    pub name: Option<String>,
    pub author: Option<String>,
    pub architecture: Option<String>,
    pub format_version: Option<String>,
    pub loudness_db: Option<f64>,
    pub input_level_dbu: Option<f64>,
    pub output_level_dbu: Option<f64>,
}

/// What a `.nam` file says about itself. What it does not say is `None`, shown as unknown, never
/// replaced by an assumed value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelInfo {
    pub path: String,
    pub sha256: String,
    pub sample_rate: Option<f64>,
    pub name: Option<String>,
    pub author: Option<String>,
    pub architecture: Option<String>,
    pub format_version: Option<String>,
    pub loudness_db: Option<f64>,
    pub input_level_dbu: Option<f64>,
    pub output_level_dbu: Option<f64>,
    /// Every size a container offers; empty for an ordinary model.
    pub sizes: Vec<ModelSize>,
    /// The size of a container these facts are those of; `None` for an ordinary model.
    pub submodel: Option<u8>,
}

/// Whether a model may play in the chain.
#[derive(Clone, Debug, PartialEq)]
pub enum Admission {
    /// The model may play: the asset the block takes.
    Admitted(ModelAsset),
    /// The file declares no rate and the user has not agreed to the chain's yet for this content.
    NeedsConsent { chain_rate: u32 },
    /// The file declares another rate than the chain's: refused.
    Refused { model_rate: f64 },
}

/// The file the user's agreements (`Consents`) are kept in, in the data folder
/// (`launch::data_folder`), so that they hold from one run to the next.
pub const CONSENTS_FILE_NAME: &str = "consents.txt";

/// The user's agreements to try a file of unknown rate, each for one content and one rate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consents {
    granted: Vec<(String, u32)>,
}

impl Consents {
    /// The agreements kept in `path`, one `<sha256> <rate>` line each; none when there is no
    /// file yet. A file with any line that is not one is refused whole, with the reason for the
    /// log: an agreement read wrong would let a model play at a rate the user never accepted.
    pub fn read(path: &std::path::Path) -> Result<Consents, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Consents::default());
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let mut consents = Consents::default();
        for (number, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let agreement = match line.split_whitespace().collect::<Vec<_>>()[..] {
                [hash, rate] if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) => {
                    rate.parse::<u32>().ok().map(|rate| (hash, rate))
                }
                _ => None,
            };
            let Some((hash, rate)) = agreement else {
                return Err(format!(
                    "{}: line {} is not an agreement: {line}",
                    path.display(),
                    number + 1
                ));
            };
            consents.grant(hash, rate);
        }
        Ok(consents)
    }

    /// Writes the agreements to `path`, creating its folder. The file is replaced whole, through
    /// a file beside it, so that a run stopped while writing leaves the previous agreements.
    pub fn write(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text: String = self
            .granted
            .iter()
            .map(|(hash, rate)| format!("{hash} {rate}\n"))
            .collect();
        let mut beside = path.as_os_str().to_owned();
        beside.push(".new");
        std::fs::write(&beside, text)?;
        std::fs::rename(&beside, path)
    }

    pub fn grant(&mut self, sha256: &str, rate: u32) {
        if !self.has(sha256, rate) {
            self.granted.push((sha256.to_lowercase(), rate));
        }
    }

    pub fn has(&self, sha256: &str, rate: u32) -> bool {
        self.granted
            .iter()
            .any(|(hash, granted)| *granted == rate && hash.eq_ignore_ascii_case(sha256))
    }
}

impl ModelInfo {
    /// Whether this model may play in the chain, at `CHAIN_SAMPLE_RATE`.
    pub fn admit(&self, consents: &Consents) -> Admission {
        let chain_rate = CHAIN_SAMPLE_RATE;
        let asset = |assumed| ModelAsset {
            path: self.path.clone(),
            sha256: self.sha256.clone(),
            assumed_sample_rate: assumed,
            submodel: self.submodel,
        };
        match self.sample_rate {
            Some(rate) if rate == f64::from(chain_rate) => Admission::Admitted(asset(None)),
            Some(model_rate) => Admission::Refused { model_rate },
            None if consents.has(&self.sha256, chain_rate) => {
                Admission::Admitted(asset(Some(chain_rate)))
            }
            None => Admission::NeedsConsent { chain_rate },
        }
    }

    /// The details the model browser shows, one fact per line; what the file does not say reads
    /// "Unknown".
    pub fn details(&self) -> String {
        let unknown = || t("Unknown");
        let text = |value: &Option<String>| value.clone().unwrap_or_else(unknown);
        let number = |value: Option<f64>, unit: &str| {
            value.map_or_else(unknown, |v| format!("{} {unit}", decimal(v)))
        };
        let size = self.size_label();
        fill(
            &t(
                "File: {0}\nName: {1}\nAuthor: {2}\nArchitecture: {3}\nFormat version: {4}\nSize: {5}\nExpected sample rate: {6}\nDeclared loudness: {7}\nDeclared input level: {8}\nDeclared output level: {9}\nSHA-256 fingerprint: {10}",
            ),
            &[
                &self.path,
                &text(&self.name),
                &text(&self.author),
                &text(&self.architecture),
                &text(&self.format_version),
                &size,
                &number(self.sample_rate, "Hz"),
                &number(self.loudness_db, "dB"),
                &number(self.input_level_dbu, "dBu"),
                &number(self.output_level_dbu, "dBu"),
                &self.sha256,
            ],
        )
    }

    /// The size the browser offers first: the one these facts are those of, else the largest.
    /// `None` for an ordinary model.
    pub fn default_size(&self) -> Option<usize> {
        let last = self.sizes.len().checked_sub(1)?;
        Some(self.submodel.map_or(last, usize::from).min(last))
    }

    /// The same file, its facts those of the size at `index`; `None` when it has no such size.
    pub fn at_size(&self, index: usize) -> Option<ModelInfo> {
        let size = self.sizes.get(index)?;
        Some(ModelInfo {
            path: self.path.clone(),
            sha256: self.sha256.clone(),
            sample_rate: size.sample_rate,
            name: size.name.clone(),
            author: size.author.clone(),
            architecture: size.architecture.clone(),
            format_version: size.format_version.clone(),
            loudness_db: size.loudness_db,
            input_level_dbu: size.input_level_dbu,
            output_level_dbu: size.output_level_dbu,
            sizes: self.sizes.clone(),
            submodel: Some(u8::try_from(index).ok()?),
        })
    }

    /// The size these facts are those of, as the browser's size list names it.
    pub fn size_label(&self) -> String {
        match self.default_size() {
            Some(index) => {
                let count = self.sizes.len();
                let template = if index + 1 == count {
                    t("Size {0} of {1} — the largest, {2} weights")
                } else {
                    t("Size {0} of {1} — reduced, {2} weights")
                };
                fill(
                    &template,
                    &[
                        &(index + 1).to_string(),
                        &count.to_string(),
                        &grouped(self.sizes[index].weights),
                    ],
                )
            }
            None => t("Single size"),
        }
    }
}

/// A whole number with its thousands grouped as the interface's language writes them.
fn grouped(value: usize) -> String {
    let digits = value.to_string();
    let head = digits.len() % 3;
    let mut groups = Vec::new();
    if head > 0 {
        groups.push(&digits[..head]);
    }
    groups.extend((head..digits.len()).step_by(3).map(|i| &digits[i..i + 3]));
    groups
        .into_iter()
        .map(str::to_string)
        // TRANSLATORS: A whole number's thousands: {0} is what comes before, {1} the next three
        // digits. Write the thousands separator of the language.
        .reduce(|whole, group| fill(&t("{0},{1}"), &[&whole, &group]))
        .unwrap_or_default()
}

/// `value` as the interface's language writes a number: 48000, 44100, -18,5 in French.
pub fn decimal(value: f64) -> String {
    let written = format!("{value}");
    match written.split_once('.') {
        // TRANSLATORS: A decimal number: {0} is the whole part, {1} the fraction. Write the decimal
        // separator of the language.
        Some((whole, fraction)) => fill(&t("{0}.{1}"), &[whole, fraction]),
        None => written,
    }
}

/// What the application says once a model is chosen for a block; `sizes` is how many its file
/// offers, the chosen one said when there is a choice.
pub fn chosen_text(
    file_name: &str,
    asset: &ModelAsset,
    declared: Option<f64>,
    sizes: usize,
) -> String {
    let rate = match (declared, asset.assumed_sample_rate) {
        (Some(rate), _) => fill(&t("Declared sample rate: {0} Hz."), &[&decimal(rate)]),
        (None, Some(rate)) => fill(&t("Assumed sample rate: {0} Hz."), &[&rate.to_string()]),
        (None, None) => String::new(),
    };
    let mut text = fill(&t("Model set on the block: {0}. {1}"), &[file_name, &rate])
        .trim_end()
        .to_string();
    if let Some(size) = asset.submodel.filter(|_| sizes > 1) {
        text.push(' ');
        text.push_str(&fill(
            &t("Size {0} of {1}."),
            &[&(usize::from(size) + 1).to_string(), &sizes.to_string()],
        ));
    }
    text
}

/// The question asked before a file of unknown rate is tried at `rate`.
pub fn consent_question(rate: u32) -> String {
    fill(
        &t(
            "This model does not declare its sample rate. Try it at {0} Hz? This agreement is remembered only for this content and this sample rate.",
        ),
        &[&rate.to_string()],
    )
}

/// Why a model of another rate than the chain's is refused.
pub fn refusal_text(model_rate: f64) -> String {
    fill(
        &t(
            "This model declares {0} Hz. It is not loaded: the chain runs at {1} Hz and a model never plays at another sample rate than its own.",
        ),
        &[&decimal(model_rate), &CHAIN_SAMPLE_RATE.to_string()],
    )
}

/// What a file the browser found says about itself: a model's metadata, or an impulse response's
/// sound.
#[derive(Clone, Debug, PartialEq)]
pub enum Facts {
    Model(ModelInfo),
    Response(ImpulseResponseAsset),
}

impl Facts {
    pub fn details(&self) -> String {
        match self {
            Facts::Model(info) => info.details(),
            Facts::Response(asset) => crate::impulse::details(asset),
        }
    }

    pub fn model(&self) -> Option<&ModelInfo> {
        match self {
            Facts::Model(info) => Some(info),
            Facts::Response(_) => None,
        }
    }

    pub fn path(&self) -> &str {
        match self {
            Facts::Model(info) => &info.path,
            Facts::Response(asset) => &asset.path,
        }
    }
}

/// One file the browser found: its path relative to the chosen folder, with the folders it sits
/// in, and what the file says, or why it could not be read.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogEntry {
    /// `Tone folder\model.nam`, as listed: the folder names belong to what is searched.
    pub relative: String,
    pub info: Result<Facts, String>,
}

impl CatalogEntry {
    /// The line the list shows.
    pub fn label(&self) -> String {
        match &self.info {
            Ok(_) => self.relative.clone(),
            Err(_) => fill(&t("{0} — unreadable file"), &[&self.relative]),
        }
    }

    /// The details pane's text.
    pub fn details(&self) -> String {
        match &self.info {
            Ok(info) => info.details(),
            Err(error) => fill(&t("Unreadable file\n{0}\n{1}"), &[&self.relative, error]),
        }
    }

    /// Whether `query` finds this entry: every word of it, ignoring case and accents, in the
    /// relative path (folder names included) or the details.
    pub fn matches(&self, query: &str) -> bool {
        let haystack = fold(&format!("{}\n{}", self.label(), self.details()));
        query
            .split_whitespace()
            .all(|word| haystack.contains(&fold(word)))
    }
}

/// Lower case, without the accents of the Latin letters listed here: what search compares.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' => 's',
            'ţ' | 'ť' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            other => other,
        })
        .collect()
}

/// The entries `query` finds, in catalogue order.
pub fn search<'a>(catalog: &'a [CatalogEntry], query: &str) -> Vec<&'a CatalogEntry> {
    catalog.iter().filter(|e| e.matches(query)).collect()
}

/// The line above the list: how many models match, or that there are none.
pub fn count_text(matches: usize) -> String {
    listed_text(matches, &t("Models: {0} results"))
}

/// The line above the list of impulse responses, as [`count_text`] says it of models.
pub fn response_count_text(matches: usize) -> String {
    listed_text(matches, &t("Impulse responses: {0} results"))
}

fn listed_text(matches: usize, found: &str) -> String {
    if matches == 0 {
        t("No results. Change the search.")
    } else {
        fill(found, &[&matches.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    fn info(rate: Option<f64>) -> ModelInfo {
        ModelInfo {
            path: "C:\\models\\amp.nam".into(),
            sha256: "ab".repeat(32),
            sample_rate: rate,
            ..ModelInfo::default()
        }
    }

    #[test]
    fn a_48_khz_model_is_admitted_as_it_is() {
        assert_eq!(
            info(Some(48_000.0)).admit(&Consents::default()),
            Admission::Admitted(ModelAsset {
                path: "C:\\models\\amp.nam".into(),
                sha256: "ab".repeat(32),
                assumed_sample_rate: None,
                submodel: None,
            })
        );
    }

    #[test]
    fn a_model_of_any_other_known_rate_is_refused_even_with_consent() {
        let mut consents = Consents::default();
        consents.grant(&"ab".repeat(32), 44_100);
        consents.grant(&"ab".repeat(32), CHAIN_SAMPLE_RATE);
        for rate in [44_100.0, 88_200.0, 96_000.0] {
            assert_eq!(
                info(Some(rate)).admit(&consents),
                Admission::Refused { model_rate: rate }
            );
        }
    }

    #[test]
    fn an_unknown_rate_needs_consent_for_that_content_at_the_chains_rate() {
        let model = info(None);
        let mut consents = Consents::default();
        assert_eq!(
            model.admit(&consents),
            Admission::NeedsConsent {
                chain_rate: CHAIN_SAMPLE_RATE
            }
        );
        // An agreement given at another rate is not one for the chain's.
        consents.grant(&"AB".repeat(32), 44_100);
        assert!(matches!(
            model.admit(&consents),
            Admission::NeedsConsent { .. }
        ));
        consents.grant(&"AB".repeat(32), 48_000);
        let Admission::Admitted(asset) = model.admit(&consents) else {
            panic!("consented")
        };
        assert_eq!(asset.assumed_sample_rate, Some(48_000));
        let changed = ModelInfo {
            sha256: "cd".repeat(32),
            ..model
        };
        assert_eq!(
            changed.admit(&consents),
            Admission::NeedsConsent {
                chain_rate: CHAIN_SAMPLE_RATE
            }
        );
    }

    fn consents_file(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("namplivi-consents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("Namplivi").join(CONSENTS_FILE_NAME)
    }

    #[test]
    fn agreements_written_are_read_back_by_the_next_run() {
        let path = consents_file("round-trip");
        // No file yet: a first run, which has agreed to nothing.
        assert_eq!(Consents::read(&path), Ok(Consents::default()));
        let mut consents = Consents::default();
        consents.grant(&"AB".repeat(32), CHAIN_SAMPLE_RATE);
        consents.grant(&"cd".repeat(32), 44_100);
        consents.write(&path).expect("written, its folder created");

        let read = Consents::read(&path).expect("read back");
        assert!(read.has(&"ab".repeat(32), CHAIN_SAMPLE_RATE));
        assert!(read.has(&"cd".repeat(32), 44_100));
        assert!(!read.has(&"cd".repeat(32), CHAIN_SAMPLE_RATE));
        assert!(!read.has(&"ef".repeat(32), CHAIN_SAMPLE_RATE));
        // What the next run admits is what this one did: the content, not the path, decides.
        let elsewhere = ModelInfo {
            path: "D:\\copies\\renamed.nam".into(),
            ..info(None)
        };
        assert!(matches!(
            elsewhere.admit(&read),
            Admission::Admitted(ModelAsset {
                assumed_sample_rate: Some(CHAIN_SAMPLE_RATE),
                ..
            })
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn a_damaged_agreements_file_is_refused_whole_with_its_reason() {
        let path = consents_file("damaged");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let good = format!("{} 48000\n", "ab".repeat(32));
        for damaged in [
            format!("{good}{} 48000\n", "ab".repeat(31)),
            format!("{good}{} quarante-huit\n", "cd".repeat(32)),
            format!("{good}{}\n", "cd".repeat(32)),
            format!("{good}{} 48000 de trop\n", "zz".repeat(32)),
        ] {
            std::fs::write(&path, &damaged).unwrap();
            let error = Consents::read(&path).expect_err(&damaged);
            assert!(error.contains(&path.display().to_string()), "{error}");
        }
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(Consents::read(&path).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn the_refusal_says_the_chain_runs_at_48_khz() {
        assert_eq!(
            with_locale("en", || refusal_text(44_100.0)),
            "This model declares 44100 Hz. It is not loaded: the chain runs at 48000 Hz and a model never plays at another sample rate than its own."
        );
    }

    #[test]
    fn what_the_file_does_not_say_is_shown_unknown() {
        let details = with_locale("en", || {
            ModelInfo {
                name: Some("Plexi".into()),
                loudness_db: Some(-18.5),
                ..info(None)
            }
            .details()
        });
        assert!(details.contains("Name: Plexi\n"), "{details}");
        assert!(details.contains("Author: Unknown\n"), "{details}");
        assert!(
            details.contains("Expected sample rate: Unknown\n"),
            "{details}"
        );
        assert!(
            details.contains("Declared loudness: -18.5 dB\n"),
            "{details}"
        );
        assert!(
            details.contains("Declared input level: Unknown\n"),
            "{details}"
        );
        assert!(details.contains("Size: Single size\n"), "{details}");
        with_locale("fr", || {
            let details = ModelInfo {
                loudness_db: Some(-18.5),
                sample_rate: Some(48_000.0),
                ..info(None)
            }
            .details();
            assert!(details.contains("Auteur : Inconnu\n"), "{details}");
            assert!(details.contains("-18,5 dB"), "{details}");
            assert!(details.contains("48000 Hz"), "{details}");
        });
    }

    /// A container of two sizes read at its largest, as the file reader gives it.
    fn container() -> ModelInfo {
        let reduced = ModelSize {
            weights: 1234,
            sample_rate: Some(48_000.0),
            architecture: Some("WaveNet".into()),
            loudness_db: Some(-24.5),
            ..ModelSize::default()
        };
        let largest = ModelSize {
            weights: 12_345,
            sample_rate: Some(48_000.0),
            architecture: Some("WaveNet".into()),
            loudness_db: Some(-26.5),
            ..ModelSize::default()
        };
        ModelInfo {
            loudness_db: Some(-26.5),
            architecture: Some("WaveNet".into()),
            sizes: vec![reduced, largest],
            submodel: Some(1),
            ..info(Some(48_000.0))
        }
    }

    #[test]
    fn a_container_is_offered_at_its_largest_size_and_each_size_says_its_own_facts() {
        let model = container();
        assert_eq!(model.default_size(), Some(1));
        let reduced = model.at_size(0).expect("a size of the file");
        assert_eq!(reduced.submodel, Some(0));
        assert_eq!(reduced.loudness_db, Some(-24.5));
        assert_eq!(reduced.sizes.len(), 2);
        assert_eq!(model.at_size(1).unwrap().loudness_db, Some(-26.5));
        assert_eq!(model.at_size(2), None);
        let ordinary = info(Some(48_000.0));
        assert_eq!(ordinary.default_size(), None);
        assert_eq!(ordinary.at_size(0), None);
    }

    #[test]
    fn the_chosen_size_goes_into_the_blocks_asset() {
        let consents = Consents::default();
        let Admission::Admitted(asset) = container().at_size(0).unwrap().admit(&consents) else {
            panic!("admitted")
        };
        assert_eq!(asset.submodel, Some(0));
        let Admission::Admitted(asset) = container().admit(&consents) else {
            panic!("admitted")
        };
        assert_eq!(asset.submodel, Some(1));
        let Admission::Admitted(asset) = info(Some(48_000.0)).admit(&consents) else {
            panic!("admitted")
        };
        assert_eq!(asset.submodel, None);
    }

    #[test]
    fn a_size_is_named_by_its_rank_its_power_and_its_weights() {
        with_locale("en", || {
            let model = container();
            assert_eq!(
                model.size_label(),
                "Size 2 of 2 — the largest, 12,345 weights"
            );
            assert_eq!(
                model.at_size(0).unwrap().size_label(),
                "Size 1 of 2 — reduced, 1,234 weights"
            );
            assert!(
                model
                    .at_size(0)
                    .unwrap()
                    .details()
                    .contains("Size: Size 1 of 2 — reduced, 1,234 weights\n")
            );
            assert!(
                model
                    .at_size(0)
                    .unwrap()
                    .details()
                    .contains("Declared loudness: -24.5 dB\n")
            );
            assert_eq!(info(None).size_label(), "Single size");
        });
        with_locale("fr", || {
            assert_eq!(
                container().size_label(),
                "Taille 2 sur 2 — la plus puissante, 12\u{a0}345 poids"
            );
            assert_eq!(
                container().at_size(0).unwrap().size_label(),
                "Taille 1 sur 2 — allégée, 1\u{a0}234 poids"
            );
        });
    }

    #[test]
    fn the_chosen_size_is_said_with_the_model() {
        with_locale("en", || {
            let asset = ModelAsset {
                path: "c.nam".into(),
                sha256: String::new(),
                assumed_sample_rate: None,
                submodel: Some(0),
            };
            assert_eq!(
                chosen_text("c.nam", &asset, Some(48_000.0), 2),
                "Model set on the block: c.nam. Declared sample rate: 48000 Hz. Size 1 of 2."
            );
        });
    }

    fn entry(relative: &str, name: Option<&str>) -> CatalogEntry {
        CatalogEntry {
            relative: relative.into(),
            info: Ok(Facts::Model(ModelInfo {
                name: name.map(str::to_string),
                ..info(Some(48_000.0))
            })),
        }
    }

    #[test]
    fn search_finds_a_model_by_its_folder_name_its_metadata_every_word_any_accent() {
        with_locale(
            "en",
            search_finds_a_model_by_its_folder_name_its_metadata_every_word_any_accent_in_english,
        );
    }

    fn search_finds_a_model_by_its_folder_name_its_metadata_every_word_any_accent_in_english() {
        let catalog = [
            entry("Marshall Plexi\\crunch.nam", None),
            entry("Marshall Plexi\\lead.nam", None),
            entry("fender.nam", Some("Twin Réverb")),
            CatalogEntry {
                relative: "broken.nam".into(),
                info: Err("Missing required NAM fields.".into()),
            },
        ];
        let found = |query: &str| -> Vec<&str> {
            search(&catalog, query)
                .iter()
                .map(|e| e.relative.as_str())
                .collect()
        };
        assert_eq!(
            found("plexi"),
            ["Marshall Plexi\\crunch.nam", "Marshall Plexi\\lead.nam"]
        );
        assert_eq!(found("PLEXI lead"), ["Marshall Plexi\\lead.nam"]);
        assert_eq!(found("reverb twin"), ["fender.nam"]);
        assert_eq!(found("unreadable"), ["broken.nam"]);
        assert_eq!(found("").len(), 4);
        assert!(found("plexi twin").is_empty());
        assert_eq!(catalog[3].label(), "broken.nam — unreadable file");
    }

    #[test]
    fn the_count_line_says_none_or_how_many() {
        with_locale("en", the_count_line_says_none_or_how_many_in_english);
    }

    fn the_count_line_says_none_or_how_many_in_english() {
        assert_eq!(count_text(0), "No results. Change the search.");
        assert_eq!(count_text(3), "Models: 3 results");
        assert_eq!(count_text(1200), "Models: 1200 results");
        assert_eq!(response_count_text(2), "Impulse responses: 2 results");
    }

    #[test]
    fn the_chosen_model_is_said_with_its_rate_declared_or_assumed() {
        with_locale(
            "en",
            the_chosen_model_is_said_with_its_rate_declared_or_assumed_in_english,
        );
    }

    fn the_chosen_model_is_said_with_its_rate_declared_or_assumed_in_english() {
        let asset = ModelAsset {
            path: "x".into(),
            sha256: String::new(),
            assumed_sample_rate: None,
            submodel: None,
        };
        assert_eq!(
            chosen_text("amp.nam", &asset, Some(48_000.0), 0),
            "Model set on the block: amp.nam. Declared sample rate: 48000 Hz."
        );
        let assumed = ModelAsset {
            assumed_sample_rate: Some(44_100),
            ..asset
        };
        assert_eq!(
            chosen_text("amp.nam", &assumed, None, 0),
            "Model set on the block: amp.nam. Assumed sample rate: 44100 Hz."
        );
    }
}
