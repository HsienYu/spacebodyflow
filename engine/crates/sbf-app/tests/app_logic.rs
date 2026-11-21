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

#[test]
fn ui_default_displaced_export_uses_spacing_threshold() {
    let snapshot = sbf_export::Snapshot {
        volume_size_m: [1.0; 3],
        spacing_m: 0.2,
        rest: vec![[0.0, 0.0, 0.0]; 6],
        position: vec![
            [0.0, 0.0, 0.0],
            [0.01, 0.0, 0.0],
            [0.03, 0.0, 0.0],
            [0.05, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
        ],
        velocity: vec![[0.0; 3]; 6],
    };
    let (options, shown) = ExportOptions::ui_defaults(snapshot.spacing_m);
    assert!(options.displaced_only);
    assert_eq!(options.geometry, sbf_app::Geometry::Cubes);
    assert_eq!(options.threshold_m, None);
    assert!((shown.threshold_m - 0.02).abs() < 1e-6);
    assert!((shown.cube_edge_m - 0.05).abs() < 1e-6);
    assert!((shown.surface_radius_m - 0.3).abs() < 1e-6);
    let path =
        std::env::temp_dir().join(format!("sbf-default-displaced-{}.ply", std::process::id()));
    let (counts, _) = export_to_path(&snapshot, &options, &path).unwrap();
    assert_eq!(counts.dots, 2);
}

#[test]
fn status_labels_are_human_readable() {
    assert_eq!(sbf_app::input_space_label(Some(Space::Room)), "room");
    assert_eq!(sbf_app::input_space_label(None), "no input");
    assert_eq!(
        sbf_app::dancer_position_label(Some([4.1, 1.0, 3.6999998])),
        "x 4.10 m, y 1.00 m, z 3.70 m"
    );
    assert_eq!(sbf_app::dancer_position_label(None), "no dancer");
    assert_eq!(
        sbf_app::packet_age_label(Some(std::time::Duration::from_millis(1234))),
        "1.23 s"
    );
    assert_eq!(sbf_app::packet_age_label(None), "no packet");
}

#[test]
fn export_destination_tracks_only_typed_override_and_numbers_collisions() {
    use sbf_app::{ExportDestination, Format};
    let dir = std::env::temp_dir().join(format!("sbf-e6-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut field = ExportDestination::default();
    let first = field.resolve(&dir, "take", 0.0, Format::Ply).unwrap();
    std::fs::write(&first, b"untouched").unwrap();
    field.show_written(&first);
    let next = field.resolve(&dir, "take", 1.0, Format::Glb).unwrap();
    assert_eq!(next.extension().unwrap(), "glb");
    assert_ne!(next, first);
    field.user_typed("a.stl.ply");
    let corrected = field
        .resolve(&dir, "take", 1.0, Format::StlSurface)
        .unwrap();
    assert!(corrected.ends_with("a.stl"));
    std::fs::write(&corrected, b"keep").unwrap();
    let numbered = field
        .resolve(&dir, "take", 1.0, Format::StlSurface)
        .unwrap();
    assert!(numbered.ends_with("a-2.stl"));
    let snapshot = sbf_export::Snapshot {
        volume_size_m: [1.0; 3],
        spacing_m: 0.1,
        rest: vec![[0.0; 3]],
        position: vec![[0.02, 0.0, 0.0]],
        velocity: vec![[0.0; 3]],
    };
    let mut options = ExportOptions::default();
    options.format = Format::StlCubes;
    export_to_path(&snapshot, &options, &numbered).unwrap();
    assert_eq!(std::fs::read(&corrected).unwrap(), b"keep");
    field.show_written(&numbered);
    let switched = field.resolve(&dir, "take", 1.0, Format::Glb).unwrap();
    assert!(switched.ends_with("a.glb"));
    field.user_typed("../escape.ply");
    assert!(field.resolve(&dir, "take", 1.0, Format::Ply).is_err());
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(corrected).unwrap();
    std::fs::remove_file(numbered).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn reset_dots_requires_live_idle_and_open_snapshot_is_recorded() {
    use sbf_app::{AppState, TransportAction};
    let mut settings = sbf_core::settings::Settings::default();
    settings.volume_size_m = [1.0; 3];
    settings.spacing_m = 0.1;
    settings.initial_xz_m = [0.5; 2];
    settings.mode = sbf_core::settings::SimMode::Persist;
    let mut app = AppState::new(settings).unwrap();
    for n in 0..20 {
        app.engine.step_synthetic(n as f32 / 60.0);
    }
    app.transport(TransportAction::Record).unwrap();
    assert_eq!(
        app.engine.lattice().positions(),
        app.engine.lattice().rest()
    );
    assert!(app.reset_dots().unwrap_err().contains("recording"));
    for n in 0..20 {
        app.engine.step_synthetic(n as f32 / 60.0);
    }
    let mut take = app.transport(TransportAction::Stop).unwrap().unwrap();
    take.keyframes[0].dots[0].position[0] += 0.04;
    let mut bytes = Vec::new();
    take.save(&mut bytes).unwrap();
    app.open_take_bytes(&bytes).unwrap();
    assert!(app.reset_dots().unwrap_err().contains("Playback"));
    let snapshot = app.snapshot();
    assert_eq!(
        snapshot.position,
        take.keyframes[0]
            .dots
            .iter()
            .map(|d| d.position)
            .collect::<Vec<_>>()
    );
    let mut out = Vec::new();
    let counts = sbf_export::export_ply(
        &snapshot,
        sbf_export::Selection::Displaced {
            threshold_m: Some(0.01),
        },
        &mut out,
    )
    .unwrap();
    assert_eq!(counts.dots, 1);
    app.timeline = None;
    app.reset_dots().unwrap();
    assert_eq!(
        app.engine.lattice().positions(),
        app.engine.lattice().rest()
    );
}

#[test]
fn view_mode_and_export_status_name_the_state_and_file() {
    assert_eq!(sbf_app::view_mode_label(None, ""), "LIVE");
    let mut app = sbf_app::AppState::new(sbf_core::settings::Settings::default()).unwrap();
    app.engine.start_recording().unwrap();
    app.engine.step_synthetic(0.0);
    let take = app.engine.stop_recording().unwrap();
    let timeline = sbf_core::Timeline::new(take).unwrap();
    assert_eq!(
        sbf_app::view_mode_label(Some(&timeline), "/tmp/take.sbftake"),
        "PLAYBACK take 0.00 s"
    );
    let status = sbf_app::export_status(
        sbf_app::Format::Glb,
        sbf_export::ExportCounts {
            dots: 2,
            vertices: 48,
            triangles: 24,
            grid_cell_size_m: None,
        },
        1234,
        std::path::Path::new("/tmp/out.glb"),
    );
    assert!(status.contains("glb"));
    assert!(status.contains("2 dots"));
    assert!(status.contains("48 vertices"));
    assert!(status.contains("24 triangles"));
    assert!(status.contains("1234 bytes"));
    assert!(status.contains("/tmp/out.glb"));
}

#[test]
#[ignore = "requires a local take path in SBF_ORACLE_TAKE"]
fn local_oracle_surface_export() {
    let path = std::env::var("SBF_ORACLE_TAKE").unwrap();
    let bytes = std::fs::read(path).unwrap();
    let mut app = sbf_app::AppState::new(sbf_core::settings::Settings::default()).unwrap();
    app.open_take_bytes(&bytes).unwrap();
    app.timeline.as_mut().unwrap().seek_step(120).unwrap();
    let snap = app.snapshot();
    let output_dir =
        std::path::PathBuf::from("target/e6-oracle-exports").join(std::process::id().to_string());
    std::fs::create_dir_all(&output_dir).unwrap();
    println!("format geometry selection dots vertices triangles bytes result");
    for format in [
        sbf_app::Format::Ply,
        sbf_app::Format::Glb,
        sbf_app::Format::StlCubes,
        sbf_app::Format::StlSurface,
    ] {
        for geometry in [sbf_app::Geometry::Cubes, sbf_app::Geometry::Points] {
            if matches!(
                format,
                sbf_app::Format::StlCubes | sbf_app::Format::StlSurface
            ) && geometry == sbf_app::Geometry::Points
            {
                continue;
            }
            for displaced_only in [true, false] {
                for blocky in if format == sbf_app::Format::StlSurface {
                    vec![false, true]
                } else {
                    vec![false]
                } {
                    let mut options = sbf_app::ExportOptions::default();
                    options.format = format;
                    options.geometry = geometry;
                    options.displaced_only = displaced_only;
                    options.blocky = blocky;
                    let style = if format == sbf_app::Format::StlSurface {
                        if blocky { "blocky" } else { "smooth" }
                    } else {
                        "-"
                    };
                    let path = output_dir.join(format!(
                        "{}-{geometry:?}-{}-{style}.{}",
                        format.label(),
                        if displaced_only { "displaced" } else { "all" },
                        format.extension()
                    ));
                    let result = sbf_app::export_to_path(&snap, &options, &path);
                    match result {
                        Ok((c, size)) => {
                            if format == sbf_app::Format::StlSurface {
                                assert_oracle_stl_directed_edges(&std::fs::read(&path).unwrap());
                            }
                            println!(
                                "{:?} {:?} {} {} {} {} {} ok ({style})",
                                format,
                                geometry,
                                if displaced_only { "displaced" } else { "all" },
                                c.dots,
                                c.vertices,
                                c.triangles,
                                size
                            );
                        }
                        Err(e) => panic!(
                            "{:?} {:?} {} error: {e}",
                            format,
                            geometry,
                            if displaced_only { "displaced" } else { "all" }
                        ),
                    }
                }
            }
        }
    }
}

fn assert_oracle_stl_directed_edges(bytes: &[u8]) {
    use std::collections::HashMap;
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + count * 50);
    let mut edges: HashMap<([u32; 3], [u32; 3]), usize> = HashMap::new();
    for i in 0..count {
        let offset = 84 + i * 50 + 12;
        let points: [[u32; 3]; 3] = std::array::from_fn(|v| {
            std::array::from_fn(|a| {
                u32::from_le_bytes(
                    bytes[offset + v * 12 + a * 4..offset + v * 12 + a * 4 + 4]
                        .try_into()
                        .unwrap(),
                )
            })
        });
        assert_ne!(points[0], points[1]);
        assert_ne!(points[1], points[2]);
        assert_ne!(points[2], points[0]);
        for e in 0..3 {
            *edges.entry((points[e], points[(e + 1) % 3])).or_default() += 1;
        }
    }
    let unmatched = edges
        .iter()
        .filter(|((a, b), n)| **n != 1 || edges.get(&(*b, *a)) != Some(&1))
        .count();
    println!("STL directed-edge check: {count} triangles, {unmatched} unmatched directed edges");
    assert_eq!(unmatched, 0);
}
