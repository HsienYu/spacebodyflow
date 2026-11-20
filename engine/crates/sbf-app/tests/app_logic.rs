use sbf_app::{
    AppState, ExportOptions, Format, Shuttle, default_export_path, export_to_path, load_settings,
    save_settings, snapshot_from_lattice,
};
use sbf_core::{Engine, Timeline, pose::Space, settings::Settings};

#[test]
fn transport_sequences_and_edges() {
    let mut s = Shuttle::default();
    s.key('j');
    assert_eq!(s.speed(), -1.0);
    s.key('j');
    assert_eq!(s.speed(), -2.0);
    s.key('l');
    assert_eq!(s.speed(), 1.0);
    s.key('k');
    assert_eq!(s.speed(), 0.0);
    for _ in 0..20 {
        s.key('l');
    }
    assert_eq!(s.speed(), 8.0);
    assert_eq!(s.jog_target(0, -1, 10), 0);
    assert_eq!(s.jog_target(10, 1, 10), 10);
}
#[test]
fn volume_and_camera_guards() {
    let mut a = AppState::new(Settings::default()).unwrap();
    a.engine.start_recording().unwrap();
    let mut v = a.engine.settings().clone();
    v.spacing_m = 0.2;
    assert!(a.apply_settings(v).unwrap_err().contains("recording"));
    assert!(
        a.free_allowed(Some(Space::Camera))
            .unwrap_err()
            .contains("Locked")
    );
}
#[test]
fn playback_open_failure_stays_live() {
    let mut a = AppState::new(Settings::default()).unwrap();
    let err = a.open_take_bytes(b"bad take").unwrap_err();
    assert!(!err.is_empty());
    assert!(a.timeline.is_none());
}
#[test]
fn snapshots_match_live_and_playback_without_dancer() {
    let mut a = AppState::new(Settings::default()).unwrap();
    a.engine.start_recording().unwrap();
    a.engine.step_synthetic(0.1);
    let s = snapshot_from_lattice(a.engine.lattice(), a.engine.settings());
    assert_eq!(s.rest.len(), a.engine.lattice().rest().len());
    assert_eq!(s.position, a.engine.lattice().positions());
    assert_eq!(s.velocity, a.engine.lattice().velocities());
    let take = a.engine.stop_recording().unwrap();
    let mut t = Timeline::new(take).unwrap();
    t.seek_step(1).unwrap();
    let p = snapshot_from_lattice(t.lattice(), &t.take().settings);
    assert_eq!(p.position, t.lattice().positions());
}
#[test]
fn export_names_options_and_errors() {
    let dir = std::env::temp_dir().join(format!("sbf-app-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = default_export_path(&dir, "live", 1.5, Format::Ply);
    assert!(p.to_string_lossy().contains("live-1.500-ply.ply"));
    let mut e = ExportOptions::default();
    e.threshold_m = Some(-1.0);
    assert!(e.validate().is_err());
    let s = snapshot_from_lattice(
        Engine::new(Settings::default()).unwrap().lattice(),
        &Settings::default(),
    );
    let missing = dir.join("missing/out.ply");
    assert!(export_to_path(&s, &ExportOptions::default(), &missing).is_err());
    std::fs::write(&p, b"old").unwrap();
    assert!(export_to_path(&s, &ExportOptions::default(), &p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), b"old");
}
#[test]
fn settings_roundtrip_and_corruption_message() {
    let dir = std::env::temp_dir().join(format!("sbf-settings-{}.json", std::process::id()));
    let s = Settings::default();
    save_settings(&dir, &s).unwrap();
    assert_eq!(load_settings(&dir).0, s);
    std::fs::write(&dir, "bad").unwrap();
    let (restored, message) = load_settings(&dir);
    assert_eq!(restored, Settings::default());
    assert!(message.unwrap().contains("defaults"));
}

#[test]
fn step_budget_caps_catch_up_and_drops_excess() {
    let b = sbf_app::step_budget(0.0, 0.1);
    assert_eq!(b.steps, 2);
    assert!(b.dropped_time);
    assert!(b.remaining_seconds < sbf_core::settings::FIXED_DT);
    let b = sbf_app::step_budget(0.0, 0.008);
    assert_eq!(b.steps, 0);
    assert!(!b.dropped_time);
    let b = sbf_app::step_budget(b.remaining_seconds, 0.009);
    assert_eq!(b.steps, 1);
}
