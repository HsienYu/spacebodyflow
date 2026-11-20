use sbf_app::{AppState, TransportAction, TransportKey, key_action, list_takes, parse_camera_list};
use sbf_core::settings::Settings;

#[test]
fn transport_record_stop_and_playback_controls() {
    let mut app = AppState::new(Settings::default()).unwrap();
    assert!(app.transport_enabled(TransportAction::Record));
    assert!(!app.transport_enabled(TransportAction::PlayPause));
    app.transport(TransportAction::Record).unwrap();
    assert!(app.recording);
    assert!(!app.transport_enabled(TransportAction::Record));
    app.engine.step_synthetic(0.0);
    let take = app.transport(TransportAction::Stop).unwrap().unwrap();
    assert!(!app.recording);
    app.timeline = Some(sbf_core::Timeline::new(take).unwrap());
    assert!(!app.transport_enabled(TransportAction::Record));
    assert!(app.transport_enabled(TransportAction::PlayPause));
    app.transport(TransportAction::PlayPause).unwrap();
    assert!(app.timeline.as_ref().unwrap().is_playing());
    app.transport(TransportAction::Stop).unwrap();
    let t = app.timeline.as_ref().unwrap();
    assert!(!t.is_playing());
    assert_eq!(t.step_index(), 0);
    app.transport(TransportAction::End).unwrap();
    assert_eq!(app.timeline.as_ref().unwrap().step_index(), 1);
    app.transport(TransportAction::StepForward).unwrap();
    assert_eq!(app.timeline.as_ref().unwrap().step_index(), 1);
    app.transport(TransportAction::Start).unwrap();
    app.transport(TransportAction::StepBack).unwrap();
    assert_eq!(app.timeline.as_ref().unwrap().step_index(), 0);
}

#[test]
fn keyboard_shortcuts_respect_text_focus() {
    assert_eq!(key_action(TransportKey::Space, true), None);
    assert_eq!(key_action(TransportKey::R, true), None);
    assert_eq!(
        key_action(TransportKey::Space, false),
        Some(TransportAction::PlayPause)
    );
    assert_eq!(
        key_action(TransportKey::R, false),
        Some(TransportAction::RecordToggle)
    );
}

#[test]
fn camera_listing_handles_tabs_and_bad_rows() {
    let (cameras, skipped) =
        parse_camera_list("Camera\twith tab\tID-1\nBad\n\tmissing\nFaceTime\tID-2\n");
    assert_eq!(skipped, 2);
    assert_eq!(cameras.len(), 2);
    assert_eq!(cameras[0].name, "Camera\twith tab");
    assert_eq!(cameras[0].id, "ID-1");
    assert_eq!(parse_camera_list("").0.len(), 0);
}

#[test]
fn takes_are_newest_first_and_bad_files_stay_visible() {
    let dir = std::env::temp_dir().join(format!("sbf-e3-takes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("20261120T210000Z.sbftake"), b"bad").unwrap();
    std::fs::write(dir.join("20261120T220000Z.sbftake"), b"bad").unwrap();
    let mut engine = sbf_core::Engine::new(Settings::default()).unwrap();
    engine.start_recording().unwrap();
    engine.step_synthetic(0.0);
    let take = engine.stop_recording().unwrap();
    take.save(std::fs::File::create(dir.join("20261120T230000Z.sbftake")).unwrap())
        .unwrap();
    let entries = list_takes(&dir).unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries[0].label.contains("23:00:00"));
    assert_eq!(entries[0].duration_seconds, Some(1.0 / 60.0));
    assert!(entries[1].label.contains("22:00:00"));
    assert!(entries[1].duration_seconds.is_none());
}
