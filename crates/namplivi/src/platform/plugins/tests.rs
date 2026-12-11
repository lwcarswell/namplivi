use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{BundleCopy, Change, Format, Skip, carrying_bundle, install_all};

/// A fresh folder of its own for one test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("namplivi-plugins-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A plugin bundle at `path` whose executable holds `executable` and whose signature seal holds
/// `seal`, with the same Info.plist and resources whatever they are.
fn plugin(path: &Path, executable: &str, seal: &str) {
    let contents = path.join("Contents");
    write(&contents.join("Info.plist"), "<plist>Namplivi 1.0</plist>");
    write(&contents.join("MacOS").join("Namplivi"), executable);
    write(&contents.join("_CodeSignature").join("CodeResources"), seal);
    write(&contents.join("Resources").join("LICENSE"), "GPLv3");
}

/// `Namplivi.app` under `root`, carrying both plugins built from `executable` and `seal`.
fn application(root: &Path, executable: &str, seal: &str) -> PathBuf {
    let bundle = root.join("Applications").join("Namplivi.app");
    write(
        &bundle.join("Contents").join("MacOS").join("namplivi"),
        "app",
    );
    for format in Format::ALL {
        plugin(
            &bundle
                .join("Contents")
                .join("PlugIns")
                .join(format.bundle()),
            executable,
            seal,
        );
    }
    bundle
}

fn installed(home: &Path, format: Format) -> PathBuf {
    home.join(format.folder()).join(format.bundle())
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// The names in the plug-in folder of `format`, sorted: a staged copy left behind shows here.
fn names(home: &Path, format: Format) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(home.join(format.folder()))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

/// The system's two operations, by the standard library, with failures on demand and a count of
/// the copies made.
#[derive(Default)]
struct System {
    copies: Cell<u32>,
    copy_fails: bool,
    exchange_fails: bool,
}

impl BundleCopy for System {
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.copies.set(self.copies.get() + 1);
        if self.copy_fails {
            // A copy that stops half-way, as a full disk would stop it.
            fs::create_dir_all(to.join("Contents"))?;
            fs::write(to.join("Contents").join("Info.plist"), "<plist>")?;
            return Err(io::Error::other("No space left on device"));
        }
        copy_tree(from, to)
    }

    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()> {
        if self.exchange_fails {
            return Err(io::Error::other("exchange refused"));
        }
        let aside = a.with_extension("aside");
        fs::rename(a, &aside)?;
        fs::rename(b, a)?;
        fs::rename(&aside, b)
    }
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[test]
fn absent_plugins_are_installed_in_the_users_folders() {
    let folder = Folder::new("absent");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    let system = System::default();
    let changes = install_all(&bundle, &home, &system);
    assert_eq!(
        changes,
        [
            (Format::Vst3, Ok(Change::Installed)),
            (Format::AudioUnit, Ok(Change::Installed)),
        ]
    );
    for format in Format::ALL {
        let plugin = installed(&home, format);
        assert_eq!(
            read(&plugin.join("Contents").join("MacOS").join("Namplivi")),
            "build 2"
        );
        assert_eq!(
            read(&plugin.join("Contents").join("Resources").join("LICENSE")),
            "GPLv3"
        );
        assert_eq!(names(&home, format), [format.bundle()]);
    }
    assert_eq!(
        home.join("Library/Audio/Plug-Ins/VST3/Namplivi.vst3"),
        installed(&home, Format::Vst3)
    );
    assert_eq!(
        home.join("Library/Audio/Plug-Ins/Components/Namplivi.component"),
        installed(&home, Format::AudioUnit)
    );
}

#[test]
fn identical_plugins_are_left_alone() {
    let folder = Folder::new("identical");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    for format in Format::ALL {
        plugin(&installed(&home, format), "build 2", "seal 2");
        // A file the comparison does not read: the seal stands for it.
        write(
            &installed(&home, format).join("Contents/Resources/note.txt"),
            "left here",
        );
    }
    let system = System::default();
    let changes = install_all(&bundle, &home, &system);
    assert_eq!(
        changes,
        [
            (Format::Vst3, Ok(Change::Unchanged)),
            (Format::AudioUnit, Ok(Change::Unchanged)),
        ]
    );
    assert_eq!(system.copies.get(), 0);
    for format in Format::ALL {
        assert_eq!(
            read(&installed(&home, format).join("Contents/Resources/note.txt")),
            "left here"
        );
    }
}

#[test]
fn a_plugin_that_differs_by_its_executable_or_its_seal_is_replaced() {
    let cases = [
        ("executable", "build 1", "seal 2"),
        ("seal", "build 2", "seal 1"),
    ];
    for (name, executable, seal) in cases {
        let folder = Folder::new(&format!("differs-{name}"));
        let bundle = application(&folder.0, "build 2", "seal 2");
        let home = folder.0.join("home");
        for format in Format::ALL {
            plugin(&installed(&home, format), executable, seal);
            write(
                &installed(&home, format).join("Contents/Resources/old.txt"),
                "old",
            );
        }
        let changes = install_all(&bundle, &home, &System::default());
        assert_eq!(
            changes,
            [
                (Format::Vst3, Ok(Change::Updated)),
                (Format::AudioUnit, Ok(Change::Updated)),
            ],
            "{name}"
        );
        for format in Format::ALL {
            let plugin = installed(&home, format);
            assert_eq!(read(&plugin.join("Contents/MacOS/Namplivi")), "build 2");
            assert_eq!(
                read(&plugin.join("Contents/_CodeSignature/CodeResources")),
                "seal 2"
            );
            // The old bundle is gone whole, not overwritten file by file.
            assert!(
                !plugin.join("Contents/Resources/old.txt").exists(),
                "{name}"
            );
            assert_eq!(names(&home, format), [format.bundle()], "{name}");
        }
    }
}

#[test]
fn an_installed_plugin_with_an_executable_more_or_less_is_replaced() {
    let folder = Folder::new("more-executables");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    for format in Format::ALL {
        plugin(&installed(&home, format), "build 2", "seal 2");
    }
    write(
        &installed(&home, Format::Vst3).join("Contents/MacOS/Other"),
        "x",
    );
    fs::remove_file(
        installed(&home, Format::AudioUnit).join("Contents/_CodeSignature/CodeResources"),
    )
    .unwrap();
    let changes = install_all(&bundle, &home, &System::default());
    assert_eq!(
        changes,
        [
            (Format::Vst3, Ok(Change::Updated)),
            (Format::AudioUnit, Ok(Change::Updated)),
        ]
    );
    assert!(
        !installed(&home, Format::Vst3)
            .join("Contents/MacOS/Other")
            .exists()
    );
}

#[test]
fn a_copy_that_fails_leaves_the_installed_plugin_as_it_was() {
    let folder = Folder::new("copy-fails");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    plugin(&installed(&home, Format::Vst3), "build 1", "seal 1");
    let system = System {
        copy_fails: true,
        ..System::default()
    };
    let changes = install_all(&bundle, &home, &system);
    let reason = "No space left on device".to_string();
    assert_eq!(
        changes,
        [
            (Format::Vst3, Err(reason.clone())),
            (Format::AudioUnit, Err(reason)),
        ]
    );
    assert_eq!(
        read(&installed(&home, Format::Vst3).join("Contents/MacOS/Namplivi")),
        "build 1"
    );
    assert_eq!(names(&home, Format::Vst3), ["Namplivi.vst3"]);
    // Absent before, absent after: no half-copied plugin for a host to find.
    assert!(names(&home, Format::AudioUnit).is_empty());
}

#[test]
fn an_exchange_that_fails_leaves_the_installed_plugin_as_it_was() {
    let folder = Folder::new("exchange-fails");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    for format in Format::ALL {
        plugin(&installed(&home, format), "build 1", "seal 1");
    }
    let system = System {
        exchange_fails: true,
        ..System::default()
    };
    let changes = install_all(&bundle, &home, &system);
    assert!(
        changes.iter().all(|(_, change)| change.is_err()),
        "{changes:?}"
    );
    for format in Format::ALL {
        assert_eq!(
            read(&installed(&home, format).join("Contents/MacOS/Namplivi")),
            "build 1"
        );
        assert_eq!(names(&home, format), [format.bundle()]);
    }
}

#[test]
fn a_copy_left_half_way_by_an_earlier_run_is_replaced() {
    let folder = Folder::new("left-half-way");
    let bundle = application(&folder.0, "build 2", "seal 2");
    let home = folder.0.join("home");
    for format in Format::ALL {
        write(
            &home
                .join(format.folder())
                .join(format!(".{}.new", format.bundle()))
                .join("Contents/Info.plist"),
            "<plist>",
        );
    }
    let changes = install_all(&bundle, &home, &System::default());
    assert!(
        changes
            .iter()
            .all(|(_, change)| change == &Ok(Change::Installed)),
        "{changes:?}"
    );
    for format in Format::ALL {
        assert_eq!(names(&home, format), [format.bundle()]);
    }
}

#[test]
fn an_application_on_a_read_only_volume_installs_nothing() {
    assert_eq!(
        carrying_bundle(
            Path::new("/Volumes/Namplivi/Namplivi.app/Contents/MacOS/namplivi"),
            |_| true
        ),
        Err(Skip::ReadOnlyVolume)
    );
}

#[test]
fn an_application_on_a_writable_external_volume_is_not_refused_for_its_volume() {
    assert_eq!(
        carrying_bundle(
            Path::new("/Volumes/Data/Applications/Namplivi.app/Contents/MacOS/namplivi"),
            |_| false
        ),
        Err(Skip::NoPlugins)
    );
}

#[test]
fn a_translocated_application_installs_nothing() {
    assert_eq!(
        carrying_bundle(
            Path::new(
                "/private/var/folders/x1/abc/T/AppTranslocation/0A1B2C3D/d/Namplivi.app/Contents/MacOS/namplivi"
            ),
            |_| false
        ),
        Err(Skip::Translocated)
    );
}

#[test]
fn an_application_outside_a_bundle_or_without_plugins_installs_nothing() {
    let folder = Folder::new("development");
    assert_eq!(
        carrying_bundle(&folder.0.join("target/debug/namplivi"), |_| false),
        Err(Skip::NotABundle)
    );
    // scripts/bundle_macos.sh's bundle: no PlugIns folder.
    let development = folder.0.join("target/debug/Namplivi.app");
    let executable = development.join("Contents/MacOS/namplivi");
    write(&executable, "app");
    assert_eq!(
        carrying_bundle(&executable, |_| false),
        Err(Skip::NoPlugins)
    );
    // One plugin alone is no release either.
    plugin(
        &development.join("Contents/PlugIns/Namplivi.vst3"),
        "build",
        "seal",
    );
    assert_eq!(
        carrying_bundle(&executable, |_| false),
        Err(Skip::NoPlugins)
    );
}

#[test]
fn an_installed_application_carrying_both_plugins_installs_them() {
    let folder = Folder::new("release");
    let bundle = application(&folder.0, "build", "seal");
    assert_eq!(
        carrying_bundle(&bundle.join("Contents/MacOS/namplivi"), |_| false),
        Ok(bundle)
    );
}
