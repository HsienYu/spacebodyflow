use sbf_app::sensing::SensingSupervisor;
use sbf_app::storage::{
    DataStore, ImportCounts, config_path, external_open_command, import_old_takes, list_all_takes,
    migrate_settings, resolve_data_dir,
};
use std::{fs, path::PathBuf};

fn fixture() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "sbf-storage-e5-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn resolution_prefers_env_then_config_then_documents() {
    let home = fixture();
    let config = config_path(&home, Some(&home.join("xdg")), false);
    assert_eq!(config, home.join("xdg/spacebodyflow/config.json"));
    assert_eq!(
        resolve_data_dir(&home, &config, None).unwrap(),
        home.join("Documents/SpaceBodyFlow")
    );
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(
        &config,
        format!("{{\"data_dir\":\"{}\"}}", home.join("chosen").display()),
    )
    .unwrap();
    assert_eq!(
        resolve_data_dir(&home, &config, None).unwrap(),
        home.join("chosen")
    );
    assert_eq!(
        resolve_data_dir(&home, &config, Some(&home.join("override"))).unwrap(),
        home.join("override")
    );
    assert_eq!(
        config_path(&home, None, true),
        home.join("Library/Application Support/SpaceBodyFlow/config.json")
    );
}

#[test]
fn invalid_or_unwritable_paths_are_refused() {
    let home = fixture();
    let config = home.join("config.json");
    fs::write(&config, r#"{"data_dir":"relative"}"#).unwrap();
    assert!(
        resolve_data_dir(&home, &config, None)
            .unwrap_err()
            .contains("absolute")
    );
    fs::write(
        &config,
        format!("{{\"data_dir\":\"{}\"}}", home.join("a/../b").display()),
    )
    .unwrap();
    assert!(
        resolve_data_dir(&home, &config, None)
            .unwrap_err()
            .contains("..")
    );
    let file = home.join("file");
    fs::write(&file, b"no").unwrap();
    assert!(
        DataStore::open(file, config.clone(), false)
            .unwrap_err()
            .contains("directory")
    );
    fs::write(
        &config,
        format!("{{\"data_dir\":\"{}\"}}", home.join("file").display()),
    )
    .unwrap();
    assert!(
        DataStore::open(
            resolve_data_dir(&home, &config, None).unwrap(),
            config.clone(),
            false
        )
        .is_err()
    );
    assert!(DataStore::open(PathBuf::from("relative"), config.clone(), false).is_err());
    assert!(DataStore::open(home.join("a/../b"), config, false).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let readonly = home.join("readonly");
        fs::create_dir(&readonly).unwrap();
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o500)).unwrap();
        assert!(
            DataStore::open(readonly.clone(), home.join("other.json"), false)
                .unwrap_err()
                .contains("not writable")
        );
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn apply_persists_choice_and_paths_are_inside_data_folder() {
    let home = fixture();
    let config = home.join("config.json");
    let mut store =
        DataStore::open(home.join("Documents/SpaceBodyFlow"), config.clone(), false).unwrap();
    store.apply(home.join("new place")).unwrap();
    assert!(store.save_settings_if_missing(b"current settings").unwrap());
    assert!(!store.save_settings_if_missing(b"new settings").unwrap());
    assert_eq!(fs::read(store.settings()).unwrap(), b"current settings");
    assert_eq!(
        resolve_data_dir(&home, &config, None).unwrap(),
        home.join("new place")
    );
    assert_eq!(store.settings(), home.join("new place/settings.json"));
    assert_eq!(store.takes(), home.join("new place/takes"));
    assert_eq!(store.exports(), home.join("new place/exports"));
    assert_eq!(store.logs(), home.join("new place/logs"));
    assert_eq!(
        store.export_destination("custom.ply").unwrap(),
        home.join("new place/exports/custom.ply")
    );
    assert_eq!(
        store
            .export_destination(&home.join("outside.ply").display().to_string())
            .unwrap(),
        home.join("outside.ply")
    );
    assert!(
        store
            .export_destination("../outside.ply")
            .unwrap_err()
            .contains("..")
    );
    assert!(store.ensure_takes().unwrap().is_dir());
    assert!(store.ensure_exports().unwrap().is_dir());
    assert!(store.ensure_logs().unwrap().is_dir());
}

#[test]
fn migration_copies_settings_once_and_import_skips_duplicates() {
    let root = fixture();
    let data = fixture();
    fs::create_dir_all(root.join("engine/takes")).unwrap();
    fs::create_dir_all(root.join("takes")).unwrap();
    fs::create_dir_all(data.join("takes")).unwrap();
    fs::write(root.join("engine/settings.json"), b"first").unwrap();
    fs::write(root.join("settings.json"), b"second").unwrap();
    assert_eq!(
        migrate_settings(&root, &data).unwrap(),
        Some(root.join("engine/settings.json"))
    );
    fs::write(root.join("engine/settings.json"), b"changed").unwrap();
    assert_eq!(migrate_settings(&root, &data).unwrap(), None);
    assert_eq!(fs::read(data.join("settings.json")).unwrap(), b"first");
    fs::write(root.join("engine/takes/20260101T000000.sbftake"), b"old").unwrap();
    fs::write(root.join("takes/20260102T000000.sbftake"), b"newer").unwrap();
    fs::write(data.join("takes/20260101T000000.sbftake"), b"current").unwrap();
    let entries = list_all_takes(&data, &root).unwrap();
    assert!(entries.iter().any(|e| e.label.contains("Old location")
        && e.path == root.join("takes/20260102T000000.sbftake")));
    assert_eq!(
        import_old_takes(&root, &data).unwrap(),
        ImportCounts {
            copied: 1,
            skipped: 1
        }
    );
    assert_eq!(
        fs::read(data.join("takes/20260101T000000.sbftake")).unwrap(),
        b"current"
    );
    assert_eq!(
        fs::read(data.join("takes/20260102T000000.sbftake")).unwrap(),
        b"newer"
    );
}

#[test]
fn open_and_show_commands_keep_hostile_paths_as_single_arguments() {
    let path = PathBuf::from("/tmp/a space/$(touch bad);name.sbftake");
    let mac = external_open_command(&path, true, true);
    assert_eq!(mac.get_program(), "open");
    assert_eq!(
        mac.get_args().collect::<Vec<_>>(),
        vec![std::ffi::OsStr::new("-R"), path.as_os_str()]
    );
    let linux = external_open_command(&path, true, false);
    assert_eq!(linux.get_program(), "xdg-open");
    assert_eq!(
        linux.get_args().collect::<Vec<_>>(),
        vec![path.parent().unwrap().as_os_str()]
    );
    let folder = external_open_command(path.parent().unwrap(), false, true);
    assert_eq!(
        folder.get_args().collect::<Vec<_>>(),
        vec![path.parent().unwrap().as_os_str()]
    );
}

#[test]
fn sensing_source_logs_use_the_data_folder() {
    let root = fixture();
    fs::create_dir_all(root.join("sensing")).unwrap();
    let script = root.join("sensing/run-mac.sh");
    fs::write(&script, "#!/bin/sh\necho 'stub failed' >&2\nexit 2\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let data = DataStore::open(root.join("data"), root.join("config.json"), false).unwrap();
    let mut source = SensingSupervisor::with_log_dir(root.clone(), data.logs()).unwrap();
    source
        .start("camera A", "camera B", "127.0.0.1:9600")
        .unwrap();
    assert!(source.log_path().unwrap().starts_with(data.logs()));
    source.stop();
    assert!(!root.join("engine/logs").exists());
}
