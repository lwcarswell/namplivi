//! Downloading a tone, whole or in part: the models of a tone as the service lists them, the
//! button that says what a download takes, the tone folder on the disk and the record it holds,
//! and the download itself, one file after another.
//!
//! Each tone folder holds a record, [`RECORD`], with the tone's identifier and, for each model
//! downloaded, its identifier and its file name: a tone folder is found by its tone's identifier,
//! whatever its name, so a tone renamed on TONE3000 keeps its folder.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::tones::{Architecture, PAGE_SIZE, Tone};
use super::{Error, Service, Session};
use crate::text::{fill, t};

/// The record of a tone folder.
pub const RECORD: &str = "tone3000.json";
/// The version of the record's format.
const RECORD_VERSION: u64 = 1;
/// The longest name, in characters, of a tone folder or of a model's file before its extension:
/// a whole path must stay under Windows' 260 characters.
pub const NAME_LIMIT: usize = 80;
/// What a file being downloaded is called until it is complete: its final name, then this.
pub const PART: &str = ".part";

/// A model of a tone, as `GET /models` gives it. What the service leaves out is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: u64,
    pub name: Option<String>,
    /// The NAM size: standard, lite, feather, nano or custom, as the service gives it.
    pub size: Option<String>,
    /// Where the file is downloaded from, with the session.
    pub url: String,
}

impl Model {
    pub fn from_value(value: &Value) -> Result<Model, Error> {
        let text = |name: &str| super::text_field(value, name);
        Ok(Model {
            id: value
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| super::missing("id"))?,
            name: text("name"),
            size: text("size"),
            url: text("model_url").ok_or_else(|| super::missing("model_url"))?,
        })
    }

    /// The extension of its file, as its address ends; `nam` when the address has none.
    fn extension(&self) -> String {
        let path = self.url.split(['?', '#']).next().unwrap_or_default();
        let last = path.rsplit('/').next().unwrap_or_default();
        match last.rsplit_once('.') {
            Some((stem, ext))
                if !stem.is_empty()
                    && !ext.is_empty()
                    && ext.len() <= 8
                    && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                ext.to_ascii_lowercase()
            }
            _ => "nam".to_string(),
        }
    }

    /// Its row in the list of the tone's models: its name and its size, and whether it is
    /// already on the disk. A model without a size is named alone.
    pub fn row(&self, present: bool) -> String {
        let name = self.name.clone().unwrap_or_else(|| t("unknown"));
        let row = match &self.size {
            // TRANSLATORS: A model of a tone: {0} is its name, {1} its NAM size, such as
            // "standard" or "lite", as TONE3000 gives it.
            Some(size) => fill(&t("{0}, {1}"), &[&name, size]),
            None => name,
        };
        if present {
            // TRANSLATORS: A model of a tone already in its folder on the disk: {0} is its row.
            fill(&t("{0}, already downloaded"), &[&row])
        } else {
            row
        }
    }
}

/// The path of page `page` of the models of `tone`, of `architecture` for a NAM tone.
pub fn models_path(tone: &Tone, architecture: Architecture, page: u32) -> String {
    let id = tone.id.to_string();
    let page = page.to_string();
    let page_size = PAGE_SIZE.to_string();
    let mut pairs = vec![
        ("tone_id", id.as_str()),
        ("page", &page),
        ("page_size", &page_size),
    ];
    // Without it the service never lists A2 models; an impulse response, or a tone of another
    // format, has none.
    if tone.format.as_deref().is_none_or(|f| f == "nam") {
        pairs.push(("architecture", architecture.key()));
    }
    format!("/models?{}", super::form_encode(&pairs))
}

/// What a tone's files are called in the texts of a download: models, or impulse responses for
/// a tone of impulse responses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Files {
    Models,
    ImpulseResponses,
}

impl Files {
    pub fn of(tone: &Tone) -> Files {
        if tone.is("ir") {
            Files::ImpulseResponses
        } else {
            Files::Models
        }
    }

    /// `models` or `irs`, as these files are called. Each is a whole sentence of the catalogues,
    /// so that a translation agrees with its noun.
    fn pick(self, models: String, irs: String) -> String {
        match self {
            Files::Models => models,
            Files::ImpulseResponses => irs,
        }
    }
}

/// What the download button says, from the boxes of the tone's models, `checked`, and which of
/// them are already on the disk, `present`, in the same order.
pub fn button_text(
    title: Option<&str>,
    files: Files,
    checked: &[bool],
    present: &[bool],
) -> String {
    let title = title.map_or_else(|| t("this tone"), str::to_string);
    let total = checked.len();
    let chosen = checked.iter().filter(|c| **c).count();
    let missing: Vec<bool> = (0..total)
        .map(|i| !present.get(i).copied().unwrap_or(false))
        .collect();
    let (n, total) = (chosen.to_string(), total.to_string());
    if chosen == 0 {
        files.pick(t("No model chosen"), t("No impulse response chosen"))
    } else if chosen == checked.len() {
        match chosen {
            1 => files.pick(
                fill(&t("Download the model of {0}"), &[&title]),
                fill(&t("Download the impulse response of {0}"), &[&title]),
            ),
            _ => files.pick(
                fill(&t("Download the {0} models of {1}"), &[&n, &title]),
                fill(
                    &t("Download the {0} impulse responses of {1}"),
                    &[&n, &title],
                ),
            ),
        }
    } else if checked == missing.as_slice() {
        match chosen {
            1 => files.pick(
                fill(&t("Download the new model of {0}"), &[&title]),
                fill(&t("Download the new impulse response of {0}"), &[&title]),
            ),
            _ => files.pick(
                fill(&t("Download the {0} new models of {1}"), &[&n, &title]),
                fill(
                    &t("Download the {0} new impulse responses of {1}"),
                    &[&n, &title],
                ),
            ),
        }
    } else {
        match chosen {
            1 => files.pick(
                fill(&t("Download 1 model out of {0} of {1}"), &[&total, &title]),
                fill(
                    &t("Download 1 impulse response out of {0} of {1}"),
                    &[&total, &title],
                ),
            ),
            _ => files.pick(
                fill(
                    &t("Download {0} models out of {1} of {2}"),
                    &[&n, &total, &title],
                ),
                fill(
                    &t("Download {0} impulse responses out of {1} of {2}"),
                    &[&n, &total, &title],
                ),
            ),
        }
    }
}

/// What the download under way says of its progress: the file `n` of `total`.
pub fn progress_text(files: Files, n: usize, total: usize) -> String {
    let (n, total) = (n.to_string(), total.to_string());
    files.pick(
        fill(&t("Model {0} of {1}"), &[&n, &total]),
        fill(&t("Impulse response {0} of {1}"), &[&n, &total]),
    )
}

/// What a row of the list of tones adds for a tone on the disk: `present` of its models are
/// there, of the `count` it offers.
pub fn downloaded_text(present: usize, count: Option<u64>, files: Files) -> Option<String> {
    let n = present.to_string();
    match (present, count) {
        (0, _) => None,
        (n, Some(count)) if n as u64 >= count => Some(t("downloaded")),
        (1, Some(count)) => Some(files.pick(
            fill(&t("1 model out of {0} downloaded"), &[&count.to_string()]),
            fill(
                &t("1 impulse response out of {0} downloaded"),
                &[&count.to_string()],
            ),
        )),
        (_, Some(count)) => Some(files.pick(
            fill(
                &t("{0} models out of {1} downloaded"),
                &[&n, &count.to_string()],
            ),
            fill(
                &t("{0} impulse responses out of {1} downloaded"),
                &[&n, &count.to_string()],
            ),
        )),
        (1, None) => Some(files.pick(t("1 model downloaded"), t("1 impulse response downloaded"))),
        (_, None) => Some(files.pick(
            fill(&t("{0} models downloaded"), &[&n]),
            fill(&t("{0} impulse responses downloaded"), &[&n]),
        )),
    }
}

/// `name` made fit for a file or a folder of Windows: no character Windows forbids, no control
/// character, no space or dot at its end, no device name, at most `limit` characters. Empty when
/// nothing of it is left.
pub fn clean(name: &str, limit: usize) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut out = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((cut, _)) = out.char_indices().nth(limit) {
        out.truncate(cut);
    }
    let out = out.trim_end_matches([' ', '.']).to_string();
    let stem = out.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    let device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || match upper.as_bytes() {
            [a, b, c, digit] => {
                [b"COM", b"LPT"].contains(&&[*a, *b, *c]) && (b'1'..=b'9').contains(digit)
            }
            _ => false,
        };
    if device { format!("{out}_") } else { out }
}

/// The name of a tone's folder: "Creator - Title", cleaned.
pub fn folder_name(tone: &Tone) -> String {
    let name = match (&tone.creator, &tone.title) {
        (Some(creator), Some(title)) => format!("{creator} - {title}"),
        (None, Some(title)) => title.clone(),
        (Some(creator), None) => format!("{creator} - {}", tone.id),
        (None, None) => format!("TONE3000 {}", tone.id),
    };
    let cleaned = clean(&name, NAME_LIMIT);
    if cleaned.is_empty() {
        format!("TONE3000 {}", tone.id)
    } else {
        cleaned
    }
}

/// `stem` with `extension`, or the first of `stem (2)`, `stem (3)`… that `taken` does not hold.
/// `taken` holds lowercase names: Windows does not tell names apart by case.
fn unique(stem: &str, extension: Option<&str>, taken: &HashSet<String>) -> String {
    let with = |stem: &str| match extension {
        Some(ext) => format!("{stem}.{ext}"),
        None => stem.to_string(),
    };
    let mut name = with(stem);
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = with(&format!("{stem} ({n})"));
        n += 1;
    }
    name
}

/// A model downloaded, as the record keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub id: u64,
    /// Its file's name in the tone folder.
    pub file: String,
}

/// The record of a tone folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub tone: u64,
    pub models: Vec<Kept>,
}

impl Record {
    /// `None` when the text is not a record of this format. A model whose file name would leave
    /// the folder is dropped.
    pub fn parse(text: &str) -> Option<Record> {
        let value: Value = serde_json::from_str(text).ok()?;
        if value.get("version")?.as_u64()? != RECORD_VERSION {
            return None;
        }
        let models = value
            .get("models")?
            .as_array()?
            .iter()
            .filter_map(|m| {
                let file = m.get("file")?.as_str()?;
                let id = m.get("id")?.as_u64()?;
                let plain = !file.is_empty()
                    && Path::new(file).file_name().and_then(|f| f.to_str()) == Some(file)
                    && file != ".."
                    // A separator on Windows, where the record may have been written: refused
                    // everywhere, so that a record is believed the same on every system.
                    && !file.contains('\\');
                plain.then(|| Kept {
                    id,
                    file: file.to_string(),
                })
            })
            .collect();
        Some(Record {
            tone: value.get("tone_id")?.as_u64()?,
            models,
        })
    }

    pub fn to_text(&self) -> String {
        let models: Vec<Value> = self
            .models
            .iter()
            .map(|m| json!({ "id": m.id, "file": m.file }))
            .collect();
        let value = json!({
            "version": RECORD_VERSION,
            "tone_id": self.tone,
            "models": models,
        });
        serde_json::to_string_pretty(&value).unwrap_or_default()
    }
}

/// A tone folder on the disk, with its record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToneFolder {
    pub path: PathBuf,
    pub record: Record,
}

impl ToneFolder {
    /// Every tone folder directly under `root`. A folder without a readable record is not one.
    pub fn all(root: &Path) -> Vec<ToneFolder> {
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let text = std::fs::read_to_string(e.path().join(RECORD)).ok()?;
                Some(ToneFolder {
                    path: e.path(),
                    record: Record::parse(&text)?,
                })
            })
            .collect()
    }

    /// The folder of the tone `tone` under `root`, whatever its name.
    pub fn find(root: &Path, tone: u64) -> Option<ToneFolder> {
        ToneFolder::all(root)
            .into_iter()
            .find(|f| f.record.tone == tone)
    }

    /// The folder of `tone` under `root`, made when there is none, under the tone's name, with
    /// "(2)", "(3)"… when another folder already has it.
    pub fn open(root: &Path, tone: &Tone) -> std::io::Result<ToneFolder> {
        if let Some(found) = ToneFolder::find(root, tone.id) {
            return Ok(found);
        }
        std::fs::create_dir_all(root)?;
        let taken = names_in(root);
        let path = root.join(unique(&folder_name(tone), None, &taken));
        std::fs::create_dir(&path)?;
        let folder = ToneFolder {
            path,
            record: Record {
                tone: tone.id,
                models: Vec::new(),
            },
        };
        folder.save()?;
        Ok(folder)
    }

    /// The folder's name, as the user finds it.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The models of the record whose file is still there.
    pub fn present(&self) -> HashSet<u64> {
        self.record
            .models
            .iter()
            .filter(|m| self.path.join(&m.file).is_file())
            .map(|m| m.id)
            .collect()
    }

    /// The file `model` goes to: its file already, or a new name of its own.
    fn file_for(&self, model: &Model) -> String {
        if let Some(kept) = self.record.models.iter().find(|m| m.id == model.id) {
            return kept.file.clone();
        }
        let mut taken = names_in(&self.path);
        taken.extend(self.record.models.iter().map(|m| m.file.to_lowercase()));
        let stem = clean(
            &model
                .name
                .clone()
                .unwrap_or_else(|| format!("model {}", model.id)),
            NAME_LIMIT,
        );
        let stem = if stem.is_empty() {
            format!("model {}", model.id)
        } else {
            stem
        };
        unique(&stem, Some(&model.extension()), &taken)
    }

    /// Writes the record, which replaces the former one only once complete.
    fn save(&self) -> std::io::Result<()> {
        let temporary = self.path.join(format!("{RECORD}{PART}"));
        std::fs::write(&temporary, self.record.to_text())?;
        std::fs::rename(&temporary, self.path.join(RECORD))
    }

    fn keep(&mut self, model: &Model, file: &str) -> std::io::Result<()> {
        self.record.models.retain(|m| m.id != model.id);
        self.record.models.push(Kept {
            id: model.id,
            file: file.to_string(),
        });
        self.save()
    }
}

/// How many models of each tone are on the disk under `root`, by tone identifier.
pub fn on_disk(root: &Path) -> HashMap<u64, usize> {
    ToneFolder::all(root)
        .into_iter()
        .map(|f| (f.record.tone, f.present().len()))
        .collect()
}

/// The names under `folder`, in lowercase.
fn names_in(folder: &Path) -> HashSet<String> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

/// What a download came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The tone folder's name.
    pub folder: String,
    pub done: usize,
    /// The models that failed, each with its reason.
    pub failed: Vec<(Model, Error)>,
    pub cancelled: bool,
    /// The service refused the session: the models after it were not tried.
    pub ended: bool,
    pub files: Files,
}

impl Summary {
    /// What the end of the download says.
    pub fn text(&self) -> String {
        let (done, folder) = (self.done.to_string(), self.folder.as_str());
        let failed = self.failed.len().to_string();
        let files = self.files;
        if self.cancelled {
            match self.done {
                0 => files.pick(
                    t("Download cancelled. No model downloaded."),
                    t("Download cancelled. No impulse response downloaded."),
                ),
                1 => files.pick(
                    fill(
                        &t("Download cancelled. 1 model downloaded into {0}."),
                        &[folder],
                    ),
                    fill(
                        &t("Download cancelled. 1 impulse response downloaded into {0}."),
                        &[folder],
                    ),
                ),
                _ => files.pick(
                    fill(
                        &t("Download cancelled. {0} models downloaded into {1}."),
                        &[&done, folder],
                    ),
                    fill(
                        &t("Download cancelled. {0} impulse responses downloaded into {1}."),
                        &[&done, folder],
                    ),
                ),
            }
        } else if self.failed.is_empty() {
            match self.done {
                1 => files.pick(
                    fill(&t("1 model downloaded into {0}."), &[folder]),
                    fill(&t("1 impulse response downloaded into {0}."), &[folder]),
                ),
                _ => files.pick(
                    fill(&t("{0} models downloaded into {1}."), &[&done, folder]),
                    fill(
                        &t("{0} impulse responses downloaded into {1}."),
                        &[&done, folder],
                    ),
                ),
            }
        } else {
            match self.done {
                0 => files.pick(
                    fill(&t("No model downloaded, {0} failed."), &[&failed]),
                    fill(
                        &t("No impulse response downloaded, {0} failed."),
                        &[&failed],
                    ),
                ),
                1 => files.pick(
                    fill(&t("1 model downloaded, {0} failed."), &[&failed]),
                    fill(&t("1 impulse response downloaded, {0} failed."), &[&failed]),
                ),
                _ => files.pick(
                    fill(&t("{0} models downloaded, {1} failed."), &[&done, &failed]),
                    fill(
                        &t("{0} impulse responses downloaded, {1} failed."),
                        &[&done, &failed],
                    ),
                ),
            }
        }
    }
}

/// How much of a file is read at once; a cancel is seen between two reads.
const CHUNK: usize = 64 * 1024;

impl Service {
    /// The models of `tone`, of `architecture` for a NAM tone, every page.
    pub fn models(
        &self,
        session: &Session,
        tone: &Tone,
        architecture: Architecture,
    ) -> Result<Vec<Model>, Error> {
        let mut models = Vec::new();
        let mut page = 1;
        loop {
            let value = self.get(session, &models_path(tone, architecture, page))?;
            let (items, total_pages) = match &value {
                Value::Array(items) => (items.clone(), 1),
                _ => (
                    value
                        .get("data")
                        .and_then(Value::as_array)
                        .cloned()
                        .ok_or_else(|| super::missing("data"))?,
                    value
                        .get("total_pages")
                        .and_then(Value::as_u64)
                        .unwrap_or(1),
                ),
            };
            for item in &items {
                models.push(Model::from_value(item)?);
            }
            if u64::from(page) >= total_pages || items.is_empty() {
                return Ok(models);
            }
            page += 1;
        }
    }

    /// Downloads `models` of `tone` into its folder under `root`, one file after another.
    /// `progress` hears the number of each file as it starts, from 1, and how many there are.
    /// `cancel` stops it: the file under way is deleted, those finished stay and are recorded.
    /// A file takes its final name only once complete; one already there is replaced.
    pub fn download(
        &self,
        session: &Session,
        root: &Path,
        tone: &Tone,
        models: &[Model],
        cancel: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Summary, Error> {
        let mut folder = ToneFolder::open(root, tone).map_err(|e| Error::Folder(e.to_string()))?;
        let mut summary = Summary {
            folder: folder.name(),
            done: 0,
            failed: Vec::new(),
            cancelled: false,
            ended: false,
            files: Files::of(tone),
        };
        for (i, model) in models.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                summary.cancelled = true;
                break;
            }
            progress(i + 1, models.len());
            let file = folder.file_for(model);
            let part = folder.path.join(format!("{file}{PART}"));
            let result = self
                .fetch(session, &model.url, &part, cancel)
                .and_then(|()| {
                    std::fs::rename(&part, folder.path.join(&file))
                        .and_then(|()| folder.keep(model, &file))
                        .map_err(|e| Error::Folder(e.to_string()))
                });
            match result {
                Ok(()) => summary.done += 1,
                Err(error) => {
                    let _ = std::fs::remove_file(&part);
                    match error {
                        Error::Cancelled => {
                            summary.cancelled = true;
                            break;
                        }
                        Error::SessionEnded => {
                            summary.ended = true;
                            summary.failed.push((model.clone(), error));
                            break;
                        }
                        error => summary.failed.push((model.clone(), error)),
                    }
                }
            }
        }
        Ok(summary)
    }

    /// The file at `url` written to `path`, with the session, refreshed as [`Service::get`] does.
    /// Only an address of the service is given the session. Its connection, its answer's head and
    /// each wait for more of it are bounded, its whole transfer is not.
    fn fetch(
        &self,
        session: &Session,
        url: &str,
        path: &Path,
        cancel: &AtomicBool,
    ) -> Result<(), Error> {
        let url = if url.starts_with('/') {
            format!("{}{url}", self.base)
        } else if url.starts_with(&format!("{}/", self.base)) {
            url.to_string()
        } else {
            return Err(Error::Unreadable("model_url outside TONE3000".into()));
        };
        let call = |access: &str| {
            self.agent
                .get(&url)
                .config()
                .timeout_global(None)
                .timeout_connect(Some(self.request_limit))
                .timeout_recv_response(Some(self.request_limit))
                .timeout_per_read(Some(self.idle_limit))
                .build()
                .header("Authorization", format!("Bearer {access}"))
                .call()
                .map_err(|e| Error::Network(e.to_string()))
        };
        let access = self.access(session)?;
        let mut response = call(&access)?;
        if response.status().as_u16() == 401 {
            response = call(&self.access_after_refusal(session, &access)?)?;
        }
        match response.status().as_u16() {
            200 => {}
            401 => return Err(Error::SessionEnded),
            status => {
                let body = response.body_mut().read_to_string().unwrap_or_default();
                return Err(super::refusal(&super::Answer { status, body }));
            }
        }
        let mut file = File::create(path).map_err(|e| Error::Folder(e.to_string()))?;
        let mut reader = response.body_mut().as_reader();
        let mut buffer = vec![0u8; CHUNK];
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|e| Error::Network(e.to_string()))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|e| Error::Folder(e.to_string()))?;
            if cancel.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
        }
        file.sync_all().map_err(|e| Error::Folder(e.to_string()))
    }
}

#[cfg(test)]
mod tests;
