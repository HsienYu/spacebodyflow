//! Export folder chosen with a native folder picker, persisted in the data folder.
use sbf_app::export_folder::{
    ExportFolderSettings, folder_picker_command, parse_picker_result, resolve_export_dir,
};
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sbf-export-folder-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn settings_round_trip_and_missing_file_is_default() {
    let dir = temp("round");
    let file = dir.join("export.json");
    assert_eq!(
        ExportFolderSettings::load(&file).unwrap(),
        ExportFolderSettings::default()
    );
    let s = ExportFolderSettings {
        folder: Some(dir.join("out")),
    };
    s.save(&file).unwrap();
    assert_eq!(ExportFolderSettings::load(&file).unwrap(), s);
    assert!(!dir.join("export.tmp").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_refuse_relative_parent_and_garbage() {
    let dir = temp("bad");
    let file = dir.join("export.json");
    for bad in [
        r#"{"folder":"relative/out"}"#,
        r#"{"folder":"/tmp/../etc"}"#,
        "not json",
    ] {
        std::fs::write(&file, bad).unwrap();
        assert!(ExportFolderSettings::load(&file).is_err(), "{bad} accepted");
    }
    let s = ExportFolderSettings {
        folder: Some(PathBuf::from("relative")),
    };
    assert!(s.save(&file).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resolve_uses_default_or_existing_chosen_folder() {
    let dir = temp("resolve");
    let default = dir.join("exports");
    assert_eq!(resolve_export_dir(None, &default).unwrap(), default);
    let chosen = dir.join("chosen");
    std::fs::create_dir_all(&chosen).unwrap();
    assert_eq!(resolve_export_dir(Some(&chosen), &default).unwrap(), chosen);
    // A chosen folder that disappeared (unplugged drive) is an error, never silently recreated.
    let gone = dir.join("gone");
    let err = resolve_export_dir(Some(&gone), &default).unwrap_err();
    assert!(err.contains("not found"), "{err}");
    assert!(!gone.exists());
    // A file is not a folder.
    let file = dir.join("file.stl");
    std::fs::write(&file, b"x").unwrap();
    assert!(resolve_export_dir(Some(&file), &default).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mac_picker_passes_start_folder_as_argument_not_script_text() {
    let start = Path::new("/Users/x/My \"Exports\" & stuff");
    let cmd = folder_picker_command(true, start);
    assert_eq!(cmd.get_program(), "osascript");
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args.last().unwrap(), &start.display().to_string());
    // The path never appears inside a -e script line.
    for (i, a) in args.iter().enumerate() {
        if i > 0 && args[i - 1] == "-e" {
            assert!(
                !a.contains("Exports"),
                "start folder interpolated into script: {a}"
            );
        }
    }
    assert!(args.iter().any(|a| a.contains("choose folder")));
}

#[test]
fn linux_picker_uses_zenity_directory_mode() {
    let cmd = folder_picker_command(false, Path::new("/home/x/out"));
    assert_eq!(cmd.get_program(), "zenity");
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(args.contains(&"--directory".to_string()));
    assert!(args.contains(&"--filename=/home/x/out/".to_string()));
}

#[test]
fn picker_output_parsing() {
    assert_eq!(
        parse_picker_result(true, "/Users/x/Desktop/\n", "").unwrap(),
        Some(PathBuf::from("/Users/x/Desktop/"))
    );
    // osascript cancel: exit 1 with error -128; zenity cancel: exit 1, nothing printed.
    assert_eq!(
        parse_picker_result(false, "", "execution error: User canceled. (-128)\n").unwrap(),
        None
    );
    assert_eq!(parse_picker_result(false, "", "").unwrap(), None);
    // Hostile or broken output is refused.
    assert!(parse_picker_result(true, "relative/dir\n", "").is_err());
    assert!(parse_picker_result(true, "/a/../b\n", "").is_err());
    assert!(parse_picker_result(true, "\n", "").is_err());
    assert!(parse_picker_result(true, "/a\n/b\n", "").is_err());
    let err = parse_picker_result(false, "", "some other failure").unwrap_err();
    assert!(err.contains("some other failure"));
}

#[test]
fn typed_folder_gets_the_automatic_file_name_inside_it() {
    use sbf_app::{ExportDestination, Format};
    let dir = temp("typed");
    let target = dir.join("Desktop");
    std::fs::create_dir_all(&target).unwrap();
    let mut field = ExportDestination::default();
    for typed in [
        target.display().to_string(),
        format!("{}/", target.display()),
    ] {
        field.user_typed(&typed);
        let p = field.resolve(&dir, "take", 2.0, Format::StlCubes).unwrap();
        assert_eq!(p.parent().unwrap(), target, "{typed} -> {}", p.display());
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("take-") && name.ends_with(".stl"),
            "{name}"
        );
    }
    // A trailing slash on a folder that does not exist is refused, not turned into ".stl".
    field.user_typed(&format!("{}/", dir.join("missing").display()));
    assert!(field.resolve(&dir, "take", 2.0, Format::StlCubes).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
