//! The rescue of unsaved changes: Namplivi leaves for an installation without asking about them,
//! since ship-shape ends the process [`super::QUIT_DELAY_MS`] after it asks, whatever the answer.
//! The chain goes into a file of the data folder instead, with the path of its project file, and
//! the next start opens it again, modified.
//!
//! The chain is written as a project's document, its asset paths whole: the data folder is no
//! project's folder. Reading validates it in full, as a project's.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::chain::NodeId;
use crate::project::{self, MAX_BYTES, Project, ProjectError};
use crate::text::{fill, t};

/// The rescue, in the data folder.
pub const FILE_NAME: &str = "rescue.json";

/// A rescue that could not be read, kept aside in the data folder rather than removed.
pub const DAMAGED_NAME: &str = "rescue.damaged.json";

/// What a departure for an installation leaves behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rescue {
    pub project: Project,
    /// The project file the chain was opened from or saved to, if any: never written by the
    /// rescue.
    pub origin: Option<PathBuf>,
}

/// The rescue's document.
pub fn to_json(rescue: &Rescue) -> Vec<u8> {
    let document = json!({
        "origin": rescue.origin.as_ref().map(|p| p.display().to_string()),
        "project": project::to_value(&rescue.project, None),
    });
    let mut bytes = serde_json::to_vec_pretty(&document).expect("a JSON value always writes");
    bytes.push(b'\n');
    bytes
}

/// Reads a rescue from `bytes`, validated in full; a relative asset path, which Namplivi never
/// writes there, is taken from `folder`.
pub fn parse(bytes: &[u8], folder: &Path) -> Result<Rescue, ProjectError> {
    let damaged = |reason: String| ProjectError::Damaged(format!("rescue: {reason}"));
    if bytes.len() > MAX_BYTES {
        return Err(ProjectError::TooLarge);
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|e| damaged(e.to_string()))?;
    let map = root
        .as_object()
        .ok_or_else(|| damaged("expected an object".to_string()))?;
    if let Some(unknown) = map
        .keys()
        .find(|k| !["origin", "project"].contains(&k.as_str()))
    {
        return Err(damaged(format!("unknown property {unknown:?}")));
    }
    let origin = match map.get("origin") {
        Some(Value::Null) => None,
        Some(Value::String(path)) if Path::new(path).is_absolute() => Some(PathBuf::from(path)),
        Some(_) => return Err(damaged("origin: expected a whole path or null".to_string())),
        None => return Err(damaged("missing property \"origin\"".to_string())),
    };
    let project = map
        .get("project")
        .ok_or_else(|| damaged("missing property \"project\"".to_string()))?;
    let project = project::from_value(project, folder)?;
    Ok(Rescue { project, origin })
}

/// Writes the rescue at `path`, through a temporary file beside it.
pub fn write(path: &Path, rescue: &Rescue) -> Result<(), ProjectError> {
    let error = |e: std::io::Error| ProjectError::Write(e.to_string());
    let bytes = to_json(rescue);
    if bytes.len() > MAX_BYTES {
        return Err(ProjectError::TooLarge);
    }
    let temporary = path.with_extension(format!("{}.tmp", NodeId::new()));
    project::write_through(&temporary, &bytes, |temporary| {
        std::fs::rename(temporary, path)
    })
    .map_err(error)
}

/// The rescue at `path`, read and validated; none when there is no file.
pub fn read(path: &Path) -> Option<Result<Rescue, ProjectError>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(Err(ProjectError::Read(e.to_string()))),
    };
    // Bounded by what is read, whatever size the file system reports.
    let mut bytes = Vec::new();
    if let Err(e) = file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes) {
        return Some(Err(ProjectError::Read(e.to_string())));
    }
    Some(parse(&bytes, path.parent().unwrap_or(Path::new(""))))
}

/// Moves a rescue that could not be read beside it, as [`DAMAGED_NAME`], replacing the one an
/// earlier start set aside: where it is now.
pub fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let aside = path.with_file_name(DAMAGED_NAME);
    std::fs::rename(path, &aside)?;
    Ok(aside)
}

/// Said once the next start has opened the rescue.
pub fn restored_text() -> String {
    t("The unsaved changes from before the update are restored.")
}

/// Shown when the next start refuses the rescue.
pub fn refused_text(error: &ProjectError) -> String {
    fill(
        &t("The unsaved changes from before the update could not be restored: {0}"),
        &[&error.text()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Document;

    const PROJECT: &[u8] = include_bytes!("../../tests/fixtures/project.json");

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("namplivi-rescue-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A chain with a section, its lanes, settings and assets in another folder than the data
    /// folder.
    fn chain() -> Project {
        project::parse(PROJECT, &chains()).unwrap()
    }

    /// The project's folder, on this system.
    fn chains() -> PathBuf {
        std::env::temp_dir().join("Guitar").join("Chains")
    }

    #[test]
    fn a_rescue_reads_back_as_written_with_its_origin_and_its_identifiers() {
        let dir = scratch("round-trip");
        let path = dir.join(FILE_NAME);
        let origin = chains().join("Soirée.namplivi");
        // On macOS a backslash is a character of the model's name, which must come back as it is.
        let model_path = chains().join(r"models\Clean amp.nam");
        let project = project::parse(
            &String::from_utf8_lossy(PROJECT)
                .replacen(
                    "\"models/Clean amp.nam\"",
                    &serde_json::to_string(&model_path.display().to_string()).unwrap(),
                    1,
                )
                .into_bytes(),
            &chains(),
        )
        .unwrap();
        let written = Rescue {
            project,
            origin: Some(origin.clone()),
        };
        write(&path, &written).unwrap();

        let read = read(&path).expect("a rescue").expect("a valid rescue");
        assert_eq!(read.origin, Some(origin));
        assert_eq!(read.project, written.project);
        let ids = |p: &Project| -> Vec<String> {
            p.chain.roots().iter().map(|n| n.id.to_string()).collect()
        };
        assert_eq!(
            ids(&read.project),
            [
                "2f1c6a0e-8b7d-4c3a-9e21-5d4f6a7b8c90",
                "dfdde14c-4051-4e12-9363-fb8c06856a5a"
            ]
        );
        let model = read.project.chain.roots()[0].model.as_ref().unwrap();
        assert_eq!(model.path, model_path.display().to_string());
        // Nothing but the rescue in the data folder: no temporary file left.
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rescue_without_a_project_file_reads_back_without_one() {
        let dir = scratch("no-origin");
        let path = dir.join(FILE_NAME);
        let written = Rescue {
            project: chain(),
            origin: None,
        };
        write(&path, &written).unwrap();
        assert_eq!(read(&path), Some(Ok(written)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_rescue_file_is_no_rescue() {
        let dir = scratch("absent");
        assert_eq!(read(&dir.join(FILE_NAME)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_rescue_is_refused_and_set_aside_whole() {
        let dir = scratch("damaged");
        let path = dir.join(FILE_NAME);
        write(
            &path,
            &Rescue {
                project: chain(),
                origin: None,
            },
        )
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let half = &bytes[..bytes.len() / 2];
        std::fs::write(&path, half).unwrap();

        assert!(matches!(read(&path), Some(Err(ProjectError::Damaged(_)))));
        let aside = set_aside(&path).unwrap();
        assert_eq!(aside, dir.join(DAMAGED_NAME));
        assert!(!path.exists());
        assert_eq!(std::fs::read(&aside).unwrap(), half);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_file_is_no_rescue() {
        assert!(matches!(
            parse(PROJECT, Path::new(r"C:\data")),
            Err(ProjectError::Damaged(_))
        ));
    }

    #[test]
    fn a_restored_chain_is_modified_until_saved() {
        let project = chain();
        let origin = PathBuf::from(r"D:\Guitar\Chains\Soirée.namplivi");
        let mut document = Document::restored(Some(origin.clone()));
        assert_eq!(document.path(), Some(origin.as_path()));
        assert!(document.is_modified(&project));
        assert!(Document::restored(None).is_modified(&Project::default()));
        document.saved(origin, project.clone());
        assert!(!document.is_modified(&project));
    }
}
