//! The plugins a released `Namplivi.app` carries in `Contents/PlugIns`, installed at launch in the
//! user's plug-in folders: an update replaces the application bundle alone, and the plugins it
//! carries follow it there. A development bundle carries none and installs nothing.
//!
//! The decisions are plain file-system code, tested on every system; the copy, the exchange of two
//! folders and the preference the plugin reads are macOS calls.

use std::sync::mpsc::Receiver;

#[cfg(any(test, target_os = "macos"))]
use std::io;
#[cfg(any(test, target_os = "macos"))]
use std::path::{Path, PathBuf};

/// One of the two formats of the plugin the application carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Vst3,
    AudioUnit,
}

impl Format {
    #[cfg(any(test, target_os = "macos"))]
    const ALL: [Format; 2] = [Format::Vst3, Format::AudioUnit];

    /// Its name as hosts show it, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Format::Vst3 => "VST3",
            Format::AudioUnit => "Audio Unit",
        }
    }

    /// The bundle's name, inside `Contents/PlugIns` and in the user's folder.
    #[cfg(any(test, target_os = "macos"))]
    fn bundle(self) -> &'static str {
        match self {
            Format::Vst3 => "Namplivi.vst3",
            Format::AudioUnit => "Namplivi.component",
        }
    }

    /// The user's plug-in folder of this format, relative to the home folder: one the user can
    /// write without an administrator's password.
    #[cfg(any(test, target_os = "macos"))]
    fn folder(self) -> &'static str {
        match self {
            Format::Vst3 => "Library/Audio/Plug-Ins/VST3",
            Format::AudioUnit => "Library/Audio/Plug-Ins/Components",
        }
    }
}

/// What the installation did that the window reports: a failure is said, the rest goes to the
/// Journal. A plugin already the same as the one carried reports nothing.
// Built by the macOS installation and the tests alone; the window reads it on every system.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The plugin was absent and is now installed.
    Installed(Format),
    /// An installed plugin that differed is replaced by the one carried.
    Updated(Format),
    /// The plugin could not be installed, and the reason; what was installed before stays.
    Failed(Format, String),
    /// The application's path, where the plugin looks for it first, could not be recorded.
    PathNotRecorded,
}

/// Starts the installation on a thread of its own, so that the window never waits for it, and
/// returns where its outcomes arrive. `None` where there is nothing to install: outside macOS.
#[cfg(not(target_os = "macos"))]
pub fn install_carried_plugins() -> Option<Receiver<Vec<Outcome>>> {
    None
}

#[cfg(target_os = "macos")]
pub fn install_carried_plugins() -> Option<Receiver<Vec<Outcome>>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("Namplivi plugins".to_string())
        .spawn(move || {
            let _ = sender.send(install_from_running_application());
        });
    if let Err(error) = spawned {
        crate::app_log::write(
            namplivi_core::log::LogKind::Error,
            &format!("plugins: no thread for their installation: {error}"),
        );
        return None;
    }
    Some(receiver)
}

#[cfg(target_os = "macos")]
fn install_from_running_application() -> Vec<Outcome> {
    use crate::app_log::write;
    use namplivi_core::log::LogKind;

    let executable = match std::env::current_exe().and_then(std::fs::canonicalize) {
        Ok(path) => path,
        Err(error) => {
            write(
                LogKind::Error,
                &format!("plugins: the running executable is unknown: {error}"),
            );
            return Vec::new();
        }
    };
    let bundle = match carrying_bundle(&executable, super::mac::on_read_only_volume) {
        Ok(bundle) => bundle,
        Err(skip) => {
            write(
                LogKind::Landmark,
                &format!("plugins: none installed, {}", skip.reason()),
            );
            return Vec::new();
        }
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        write(LogKind::Error, "plugins: no HOME folder to install them in");
        return Vec::new();
    };
    let mut outcomes = Vec::new();
    for (format, change) in install_all(&bundle, &home, &super::mac::BundleFiles) {
        let name = format.name();
        match change {
            Ok(Change::Unchanged) => {
                write(
                    LogKind::Landmark,
                    &format!("plugins: {name} already installed"),
                );
            }
            Ok(change) => {
                let installed = change == Change::Installed;
                let done = if installed { "installed" } else { "updated" };
                write(LogKind::Landmark, &format!("plugins: {name} {done}"));
                if format == Format::AudioUnit {
                    // Hosts list a new Audio Unit only once the user's registrar has read the
                    // Components folder again, which it does when it starts.
                    super::mac::restart_audio_component_registrar();
                }
                outcomes.push(if installed {
                    Outcome::Installed(format)
                } else {
                    Outcome::Updated(format)
                });
            }
            Err(reason) => {
                write(
                    LogKind::Error,
                    &format!("plugins: {name} not installed: {reason}"),
                );
                outcomes.push(Outcome::Failed(format, reason));
            }
        }
    }
    let path = bundle.to_string_lossy();
    if super::mac::recorded_application_path().as_deref() != Some(path.as_ref()) {
        if super::mac::record_application_path(&path) {
            write(
                LogKind::Landmark,
                &format!("plugins: application path {path} recorded"),
            );
        } else {
            write(
                LogKind::Error,
                &format!("plugins: application path {path} not recorded"),
            );
            outcomes.push(Outcome::PathNotRecorded);
        }
    }
    outcomes
}

/// Why the running application installs no plugin.
#[cfg(any(test, target_os = "macos"))]
#[derive(Debug, PartialEq, Eq)]
enum Skip {
    /// The executable is not in an application bundle's `Contents/MacOS`.
    NotABundle,
    /// The bundle does not carry both plugins: a development build.
    NoPlugins,
    /// The bundle runs from a read-only volume, as a mounted disk image is: its path does not
    /// outlive it. An application kept on a writable external disk installs its plugins.
    ReadOnlyVolume,
    /// macOS runs a copy of the bundle from a random folder of its own (App Translocation), whose
    /// path does not outlive the session.
    Translocated,
}

#[cfg(any(test, target_os = "macos"))]
impl Skip {
    #[cfg(target_os = "macos")]
    fn reason(&self) -> &'static str {
        match self {
            Skip::NotABundle => "the application runs outside an application bundle",
            Skip::NoPlugins => "the application bundle carries no plugins",
            Skip::ReadOnlyVolume => "the application runs from a read-only volume",
            Skip::Translocated => "macOS runs the application from a translocated copy",
        }
    }
}

/// The application bundle `executable` runs from, when it carries both plugins and stays where
/// it is.
#[cfg(any(test, target_os = "macos"))]
fn carrying_bundle(executable: &Path, read_only: impl Fn(&Path) -> bool) -> Result<PathBuf, Skip> {
    let contents = executable
        .parent()
        .filter(|folder| folder.file_name().is_some_and(|name| name == "MacOS"))
        .and_then(Path::parent)
        .filter(|folder| folder.file_name().is_some_and(|name| name == "Contents"))
        .ok_or(Skip::NotABundle)?;
    let bundle = contents
        .parent()
        .filter(|folder| {
            folder
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .ok_or(Skip::NotABundle)?;
    if read_only(bundle) {
        return Err(Skip::ReadOnlyVolume);
    }
    if bundle
        .components()
        .any(|component| component.as_os_str() == "AppTranslocation")
    {
        return Err(Skip::Translocated);
    }
    let carried = contents.join("PlugIns");
    if !Format::ALL
        .iter()
        .all(|format| carried.join(format.bundle()).is_dir())
    {
        return Err(Skip::NoPlugins);
    }
    Ok(bundle.to_path_buf())
}

/// What the installation of one plugin changed.
#[cfg(any(test, target_os = "macos"))]
#[derive(Debug, PartialEq, Eq)]
enum Change {
    /// The installed plugin is the one carried.
    Unchanged,
    Installed,
    Updated,
}

/// The two file operations of an installation the system provides.
#[cfg(any(test, target_os = "macos"))]
pub(super) trait BundleCopy {
    /// Copies the bundle `from` to `to`, which does not exist, without the quarantine attribute:
    /// a plugin the application installs is no download of its own.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Exchanges the folders `a` and `b`, both present, in one step: no host ever finds neither.
    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()>;
}

/// Installs each plugin the bundle carries in the user's folders under `home`.
#[cfg(any(test, target_os = "macos"))]
fn install_all(
    bundle: &Path,
    home: &Path,
    system: &impl BundleCopy,
) -> Vec<(Format, Result<Change, String>)> {
    let carried = bundle.join("Contents").join("PlugIns");
    Format::ALL
        .iter()
        .map(|&format| {
            let change = install(
                &carried.join(format.bundle()),
                &home.join(format.folder()),
                format.bundle(),
                system,
            );
            (format, change)
        })
        .collect()
}

/// Installs the bundle `carried` as `folder/name` when it is absent there or differs. The copy is
/// made beside the installed one, then exchanged with it: a failure at any step leaves the
/// installed plugin as it was.
#[cfg(any(test, target_os = "macos"))]
fn install(
    carried: &Path,
    folder: &Path,
    name: &str,
    system: &impl BundleCopy,
) -> Result<Change, String> {
    let installed = folder.join(name);
    let present = std::fs::symlink_metadata(&installed).is_ok();
    if present && same_plugin(carried, &installed).map_err(|e| e.to_string())? {
        return Ok(Change::Unchanged);
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    // Its name is no plugin's to a host scanning the folder meanwhile. One left by an
    // installation that stopped half-way is replaced.
    let staged = folder.join(format!(".{name}.new"));
    remove_if_present(&staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    let placed = system.copy(carried, &staged).and_then(|()| {
        if present {
            system.exchange(&staged, &installed)
        } else {
            std::fs::rename(&staged, &installed)
        }
    });
    if let Err(error) = placed {
        let _ = remove_if_present(&staged);
        return Err(error.to_string());
    }
    if !present {
        return Ok(Change::Installed);
    }
    // The previous plugin, now under the staged name: a removal that fails leaves it hidden
    // there, and the next installation removes it.
    let _ = remove_if_present(&staged);
    Ok(Change::Updated)
}

#[cfg(any(test, target_os = "macos"))]
fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Whether the plugin `installed` is the one `carried`, by the files that make it what it is:
/// its `Info.plist`, the seal of its signature, which holds the hash of every other resource, and
/// its executables, which hold their own signature. No version string decides: a plugin's
/// version need not follow the application's. A file present in one and not the other differs.
/// An installed plugin that cannot be read differs; a carried one that cannot is an error.
#[cfg(any(test, target_os = "macos"))]
fn same_plugin(carried: &Path, installed: &Path) -> io::Result<bool> {
    let carried_files = identifying_files(carried)?;
    let Ok(installed_files) = identifying_files(installed) else {
        return Ok(false);
    };
    if carried_files != installed_files {
        return Ok(false);
    }
    for relative in &carried_files {
        let carried_bytes = std::fs::read(carried.join(relative))?;
        match std::fs::read(installed.join(relative)) {
            Ok(installed_bytes) if installed_bytes == carried_bytes => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// The files `same_plugin` compares that `bundle` holds, relative to it, in a stable order.
#[cfg(any(test, target_os = "macos"))]
fn identifying_files(bundle: &Path) -> io::Result<Vec<PathBuf>> {
    let contents = Path::new("Contents");
    if !bundle.join(contents).is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} holds no Contents folder", bundle.display()),
        ));
    }
    let mut files = Vec::new();
    for relative in [
        contents.join("Info.plist"),
        contents.join("_CodeSignature").join("CodeResources"),
    ] {
        if bundle.join(&relative).is_file() {
            files.push(relative);
        }
    }
    let executables = contents.join("MacOS");
    if bundle.join(&executables).is_dir() {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(bundle.join(&executables))? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                names.push(entry.file_name());
            }
        }
        names.sort();
        files.extend(names.into_iter().map(|name| executables.join(name)));
    }
    Ok(files)
}

#[cfg(test)]
mod tests;
