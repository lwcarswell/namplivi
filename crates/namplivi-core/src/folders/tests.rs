use super::*;

/// An empty folder of its own for one test, standing in for the user's documents.
fn documents(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("namplivi-folders-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn made(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    path.to_path_buf()
}

#[test]
fn the_users_folders_are_in_documents_namplivi_unless_set() {
    let docs = Path::new("D:/Profile/Documents");
    let defaults = UserFolders::read(&Settings::default(), docs);
    assert_eq!(defaults.projects, docs.join("Namplivi").join("Projects"));
    assert_eq!(defaults.models, docs.join("Namplivi").join("Models"));
    assert_eq!(
        defaults.impulse_responses,
        docs.join("Namplivi").join("Impulse responses")
    );

    let mut settings = Settings::default();
    UserFolders {
        models: PathBuf::from("D:/NAM"),
        impulse_responses: PathBuf::from("D:/IR"),
        projects: PathBuf::from("ignored"),
    }
    .write_to(&mut settings, docs);
    let read = UserFolders::read(&Settings::parse(&settings.to_text()), docs);
    assert_eq!(read.models, PathBuf::from("D:/NAM"));
    assert_eq!(read.impulse_responses, PathBuf::from("D:/IR"));
    assert_eq!(read.projects, docs.join("Namplivi").join("Projects"));

    // Set back to the default, a folder follows the documents again.
    defaults.write_to(&mut settings, docs);
    let moved = Path::new("E:/Documents");
    assert_eq!(
        UserFolders::read(&settings, moved),
        UserFolders::in_documents(moved)
    );
}

#[test]
fn each_dialog_starts_in_the_files_own_folder_first() {
    let docs = documents("own");
    let folders = UserFolders::in_documents(&docs);
    let own = made(&docs.join("own"));
    let last = made(&docs.join("last"));
    for kind in [Kind::Model, Kind::ImpulseResponse, Kind::Project] {
        let mut settings = Settings::default();
        remember(&mut settings, kind, &last);
        assert_eq!(
            start(&settings, &folders, kind, Some(&own)),
            own,
            "{kind:?}"
        );
    }
}

#[test]
fn without_its_own_folder_a_dialog_starts_in_the_last_folder_of_its_kind() {
    let docs = documents("last");
    let folders = UserFolders::in_documents(&docs);
    let model = made(&docs.join("last model"));
    let impulse = made(&docs.join("last impulse"));
    let project = made(&docs.join("last project"));
    let mut settings = Settings::default();
    remember(&mut settings, Kind::Model, &model);
    remember(&mut settings, Kind::ImpulseResponse, &impulse);
    remember(&mut settings, Kind::Project, &project);
    // Kept in the settings file, so from one launch to the next.
    let settings = Settings::parse(&settings.to_text());
    assert_eq!(start(&settings, &folders, Kind::Model, None), model);
    assert_eq!(
        start(&settings, &folders, Kind::ImpulseResponse, None),
        impulse
    );
    assert_eq!(start(&settings, &folders, Kind::Project, None), project);

    // Forgotten, as when the user sets the folder of that kind.
    let mut settings = settings;
    forget(&mut settings, Kind::Model);
    assert_eq!(
        start(&settings, &folders, Kind::Model, None),
        docs.join("Namplivi").join("Models")
    );
}

#[test]
fn with_nothing_remembered_a_dialog_starts_in_the_users_folder_of_its_kind_made_if_missing() {
    let docs = documents("default");
    let folders = UserFolders::in_documents(&docs);
    let settings = Settings::default();
    let expected = [
        (Kind::Model, docs.join("Namplivi").join("Models")),
        (
            Kind::ImpulseResponse,
            docs.join("Namplivi").join("Impulse responses"),
        ),
        (Kind::Project, docs.join("Namplivi").join("Projects")),
    ];
    for (kind, folder) in expected {
        assert!(!folder.exists());
        assert_eq!(start(&settings, &folders, kind, None), folder, "{kind:?}");
        assert!(folder.is_dir(), "{kind:?} made");
    }
    // The models folder the user set, not the default one.
    let set = docs.join("set models");
    let mut settings = Settings::default();
    UserFolders {
        models: set.clone(),
        ..folders.clone()
    }
    .write_to(&mut settings, &docs);
    let folders = UserFolders::read(&settings, &docs);
    assert_eq!(start(&settings, &folders, Kind::Model, None), set);
}

#[test]
fn a_remembered_folder_gone_is_passed_over_for_the_next_choice() {
    let docs = documents("gone");
    let folders = UserFolders::in_documents(&docs);
    let gone_own = docs.join("gone own");
    let last = made(&docs.join("last"));
    let mut settings = Settings::default();
    remember(&mut settings, Kind::Project, &last);
    assert_eq!(
        start(&settings, &folders, Kind::Project, Some(&gone_own)),
        last
    );
    std::fs::remove_dir_all(&last).unwrap();
    assert_eq!(
        start(&settings, &folders, Kind::Project, Some(&gone_own)),
        docs.join("Namplivi").join("Projects")
    );
}

#[test]
fn a_remembered_models_folder_gone_gives_the_users_models_folder() {
    let docs = documents("gone-models");
    let folders = UserFolders::in_documents(&docs);
    let read = made(&docs.join("read"));
    let mut settings = Settings::default();
    remember(&mut settings, Kind::Model, &read);
    assert_eq!(start(&settings, &folders, Kind::Model, None), read);
    std::fs::remove_dir_all(&read).unwrap();
    assert_eq!(
        start(&settings, &folders, Kind::Model, None),
        docs.join("Namplivi").join("Models")
    );
}
