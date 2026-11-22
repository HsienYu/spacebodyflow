use sbf_app::{
    RangeAction, TrailMarkers, TrailOptions, TrailRange, TrailStyle, export_trail_to_path,
    range_key_action, replay_sampled, trail_default_path, trail_mesh,
};
use sbf_core::{Engine, Timeline, settings::Settings};
use std::path::Path;

fn take() -> sbf_core::Take {
    let mut settings = Settings::default();
    settings.volume_size_m = [1.0; 3];
    settings.spacing_m = 0.2;
    settings.initial_xz_m = [0.5, 0.5];
    settings.keyframe_interval_steps = 20;
    let mut engine = Engine::new(settings).unwrap();
    engine.start_recording().unwrap();
    for step in 0..125 {
        engine.step_synthetic(step as f32 / 60.0);
    }
    engine.stop_recording().unwrap()
}
#[test]
fn trail_range_rejects_empty_reversed_and_outside_take() {
    assert!(TrailRange::new(0, 1, 0).is_err());
    assert!(TrailRange::new(10, 10, 125).is_err());
    assert!(TrailRange::new(11, 10, 125).is_err());
    assert!(TrailRange::new(0, 126, 125).is_err());
    assert_eq!(TrailRange::new(1, 125, 125).unwrap().out_step, 125);
}
#[test]
fn trail_replay_matches_seek_bitwise_without_changing_playhead() {
    let take = take();
    let mut playhead = Timeline::new(take.clone()).unwrap();
    playhead.seek_step(57).unwrap();
    let before = playhead.lattice().positions().to_vec();
    let range = TrailRange::new(13, 115, take.steps.len()).unwrap();
    let mut seen = Vec::new();
    replay_sampled(&take, range, 23, None, |step, lattice| {
        let mut independent = Timeline::new(take.clone()).unwrap();
        independent.seek_step(step).unwrap();
        assert_eq!(lattice.positions(), independent.lattice().positions());
        assert_eq!(lattice.velocities(), independent.lattice().velocities());
        seen.push(step);
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, vec![13, 36, 59, 82, 105, 115]);
    assert_eq!(playhead.step_index(), 57);
    assert_eq!(playhead.lattice().positions(), before);
}
#[test]
fn trail_markers_keys_and_naming_respect_focus_and_order() {
    assert_eq!(range_key_action('i', true), None);
    assert_eq!(range_key_action('O', true), None);
    assert_eq!(range_key_action('i', false), Some(RangeAction::SetIn));
    assert_eq!(range_key_action('O', false), Some(RangeAction::SetOut));
    let mut markers = TrailMarkers::default();
    assert!(markers.set_out(30, 125).is_ok());
    assert!(markers.set_in(30, 125).is_err());
    markers.set_in(10, 125).unwrap();
    assert_eq!(
        markers.range(125).unwrap(),
        TrailRange::new(10, 30, 125).unwrap()
    );
    markers.clear();
    // No range set: the whole take (2026-11-22, the user was stuck on "Set In first").
    assert_eq!(
        markers.range(125).unwrap(),
        TrailRange::new(0, 125, 125).unwrap()
    );
    assert_eq!(markers.describe(125), "Whole take 0.00 to 2.08 s");
    let path = trail_default_path(Path::new("/tmp"), "a take", 30, 210, "flow-lines", "glb");
    assert_eq!(
        path.file_name().unwrap(),
        "atake-0.500-3.500-trail-flow-lines.glb"
    );
}
#[test]
fn trail_builds_two_styles_and_cancel_leaves_no_partial_file() {
    use sbf_export::{Selection, fluid::FluidOptions};
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    let take = take();
    let range = TrailRange::new(10, 100, take.steps.len()).unwrap();
    let progress = AtomicUsize::new(0);
    let mut options = TrailOptions::default();
    options.sample_every_steps = 20;
    for style in [TrailStyle::SweptVolume, TrailStyle::FlowLines] {
        options.style = style;
        let built = trail_mesh(
            &take,
            range,
            Selection::All,
            FluidOptions::default(),
            options,
            None,
            &progress,
        )
        .unwrap();
        assert!(built.mesh.triangles.len() > 0);
        assert!(built.samples >= 5);
        assert_eq!(progress.load(std::sync::atomic::Ordering::Relaxed), 1000);
    }
    let cancelled = AtomicBool::new(true);
    let path = std::env::temp_dir().join(format!("sbf-e7-cancel-{}.stl", std::process::id()));
    assert!(
        export_trail_to_path(
            &take,
            range,
            Selection::All,
            FluidOptions::default(),
            options,
            "stl",
            &path,
            Some(&cancelled),
            &progress
        )
        .is_err()
    );
    assert!(!path.exists(), "cancelled export left a partial file");
    for bad in [f32::NAN, -1.0, f32::INFINITY, 1e30] {
        options.tube_radius_m = bad;
        assert!(
            trail_mesh(
                &take,
                range,
                Selection::All,
                FluidOptions::default(),
                options,
                None,
                &progress
            )
            .is_err()
        );
    }
}
#[test]
fn trail_repeated_range_produces_identical_stl_bytes() {
    use sbf_export::{
        Selection,
        fluid::{FluidOptions, write_fluid_stl},
    };
    use std::sync::atomic::AtomicUsize;
    let take = take();
    let range = TrailRange::new(10, 100, take.steps.len()).unwrap();
    for style in [TrailStyle::SweptVolume, TrailStyle::FlowLines] {
        let options = TrailOptions {
            style,
            sample_every_steps: 20,
            ..Default::default()
        };
        let mut bytes = Vec::new();
        for _ in 0..2 {
            let built = trail_mesh(
                &take,
                range,
                Selection::All,
                FluidOptions::default(),
                options,
                None,
                &AtomicUsize::new(0),
            )
            .unwrap();
            let mut stl = Vec::new();
            write_fluid_stl(&built.mesh, &mut stl).unwrap();
            bytes.push(stl);
        }
        assert_eq!(bytes[0], bytes[1]);
    }
}
#[test]
fn flow_line_selection_respects_displaced_only_threshold() {
    use sbf_export::{Selection, fluid::FluidOptions};
    use std::sync::atomic::AtomicUsize;
    let take = take();
    let range = TrailRange::new(10, 100, take.steps.len()).unwrap();
    let options = TrailOptions {
        style: TrailStyle::FlowLines,
        sample_every_steps: 20,
        path_threshold_m: 0.0,
        ..Default::default()
    };
    assert!(
        trail_mesh(
            &take,
            range,
            Selection::All,
            FluidOptions::default(),
            options,
            None,
            &AtomicUsize::new(0)
        )
        .is_ok()
    );
    assert!(
        trail_mesh(
            &take,
            range,
            Selection::Displaced {
                threshold_m: Some(10.0)
            },
            FluidOptions::default(),
            options,
            None,
            &AtomicUsize::new(0)
        )
        .is_err()
    );
}
#[test]
fn swept_range_excludes_preexisting_static_dot_and_keeps_range_mover() {
    use sbf_core::take::DotState;
    use sbf_export::{Selection, fluid::FluidOptions};
    use std::sync::atomic::AtomicUsize;
    let mut settings = Settings::default();
    settings.volume_size_m = [1.0; 3];
    settings.spacing_m = 0.2;
    settings.initial_xz_m = [0.5, 0.5];
    settings.keyframe_interval_steps = 1;
    let mut engine = Engine::new(settings).unwrap();
    let moving_index = engine.lattice().rest().len() - 1;
    engine.start_recording().unwrap();
    for _ in 0..3 {
        engine.step_with_pose(None).unwrap();
    }
    let mut take = engine.stop_recording().unwrap();
    let stale = DotState {
        index: 0,
        position: [-2.0, 0.0, 0.0],
        velocity: [0.0; 3],
    };
    let mover = DotState {
        index: moving_index as u32,
        position: [2.0, 1.0, 1.0],
        velocity: [0.0; 3],
    };
    take.keyframes[0].dots[0] = stale.clone();
    take.keyframes[1].dots = vec![stale.clone()];
    take.keyframes[2].dots = vec![stale.clone(), mover.clone()];
    take.keyframes[3].dots = vec![stale, mover];
    let range = TrailRange::new(1, 3, take.steps.len()).unwrap();
    for selection in [
        Selection::All,
        Selection::Displaced {
            threshold_m: Some(0.1),
        },
    ] {
        let built = trail_mesh(
            &take,
            range,
            selection,
            FluidOptions::default(),
            TrailOptions {
                style: TrailStyle::SweptVolume,
                sample_every_steps: 1,
                ..Default::default()
            },
            None,
            &AtomicUsize::new(0),
        )
        .unwrap();
        let min_x = built
            .mesh
            .triangles
            .iter()
            .flat_map(|t| t.iter())
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_x > 1.0,
            "pre-In static dot leaked into swept volume: min_x={min_x}"
        );
        assert!(built.mesh.source_dots > 0, "range mover was excluded");
    }
}
#[test]
fn trail_destinations_follow_style_format_and_collision_rules() {
    use sbf_app::{ExportDestination, Format};
    let dir = std::env::temp_dir().join(format!("sbf-e7-naming-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let range = TrailRange::new(30, 210, 300).unwrap();
    let destination = ExportDestination::default();
    let first = destination
        .resolve_trail(
            &dir,
            "a take",
            range,
            TrailStyle::SweptVolume,
            Format::TrailStl,
        )
        .unwrap();
    assert_eq!(
        first.file_name().unwrap(),
        "atake-0.500-3.500-trail-swept.stl"
    );
    std::fs::write(&first, b"untouched").unwrap();
    let second = destination
        .resolve_trail(
            &dir,
            "a take",
            range,
            TrailStyle::SweptVolume,
            Format::TrailStl,
        )
        .unwrap();
    assert_eq!(
        second.file_name().unwrap(),
        "atake-0.500-3.500-trail-swept-2.stl"
    );
    assert_eq!(std::fs::read(&first).unwrap(), b"untouched");
    let mut typed = ExportDestination::default();
    typed.user_typed("bad.stl.ply");
    assert_eq!(
        typed
            .resolve_trail(
                &dir,
                "ignored",
                range,
                TrailStyle::FlowLines,
                Format::TrailStl
            )
            .unwrap()
            .file_name()
            .unwrap(),
        "bad.stl"
    );
    assert!(
        typed
            .resolve_trail(
                &dir,
                "ignored",
                range,
                TrailStyle::FlowLines,
                Format::TrailGlb
            )
            .unwrap()
            .extension()
            .is_some_and(|v| v == "glb")
    );
    std::fs::remove_file(first).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
#[ignore = "release-only mid-range cancellation check"]
fn trail_cancel_halfway_leaves_no_file() {
    use sbf_export::{Selection, fluid::FluidOptions};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    let mut engine = Engine::new(Settings::default()).unwrap();
    engine.start_recording().unwrap();
    for step in 0..600 {
        engine.step_synthetic(step as f32 / 60.0);
    }
    let take = engine.stop_recording().unwrap();
    let range = TrailRange::new(0, 600, 600).unwrap();
    let path = std::env::temp_dir().join(format!("sbf-e7-mid-cancel-{}.stl", std::process::id()));
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(AtomicUsize::new(0));
    let worker_cancel = cancel.clone();
    let worker_progress = progress.clone();
    let worker_path = path.clone();
    let handle = std::thread::spawn(move || {
        export_trail_to_path(
            &take,
            range,
            Selection::default(),
            FluidOptions::default(),
            TrailOptions {
                sample_every_steps: 1,
                ..Default::default()
            },
            "stl",
            &worker_path,
            Some(&worker_cancel),
            &worker_progress,
        )
    });
    let start = std::time::Instant::now();
    while progress.load(Ordering::Relaxed) < 500 && start.elapsed().as_secs() < 20 {
        std::thread::yield_now();
    }
    assert!(
        progress.load(Ordering::Relaxed) >= 500,
        "export made no halfway progress"
    );
    cancel.store(true, Ordering::Relaxed);
    let result = handle.join().unwrap();
    assert!(
        result.is_err(),
        "halfway cancellation still exported a file"
    );
    assert!(!path.exists(), "halfway cancellation left a partial file");
}

#[test]
fn trail_range_defaults_to_take_ends_when_one_marker_is_missing() {
    let mut markers = TrailMarkers::default();
    markers.set_in(30, 240).unwrap();
    assert_eq!(
        markers.range(240).unwrap(),
        TrailRange::new(30, 240, 240).unwrap()
    );
    assert_eq!(markers.describe(240), "In 0.50 s to end 4.00 s");
    let mut markers = TrailMarkers::default();
    markers.set_out(90, 240).unwrap();
    assert_eq!(
        markers.range(240).unwrap(),
        TrailRange::new(0, 90, 240).unwrap()
    );
    assert_eq!(markers.describe(240), "Start 0.00 s to Out 1.50 s");
    markers.set_in(60, 240).unwrap();
    assert_eq!(markers.describe(240), "In 1.00 s to Out 1.50 s");
    // In at the very end with no Out leaves nothing to export: a clear error, no panic.
    let mut markers = TrailMarkers::default();
    markers.set_in(240, 240).unwrap();
    assert!(markers.range(240).is_err());
    // An empty take has no range at all.
    assert!(TrailMarkers::default().range(0).is_err());
}
