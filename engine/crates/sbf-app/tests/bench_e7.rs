//! Release-only studio measurements for the E7 synthetic dancer budgets.
use sbf_app::{TrailOptions, TrailRange, TrailStyle, snapshot_from_lattice, trail_mesh};
use sbf_core::{Engine, settings::Settings};
use sbf_export::{
    Selection,
    fluid::{FluidOptions, fluid_mesh},
};
use std::{sync::atomic::AtomicUsize, time::Instant};

#[test]
#[ignore = "release-only performance measurement"]
fn local_e7_synthetic_budgets() {
    for spacing in [0.1, 0.05] {
        let mut settings = Settings::default();
        settings.spacing_m = spacing;
        let mut engine = Engine::new(settings.clone()).unwrap();
        let sim_start = Instant::now();
        for step in 0..120 {
            engine.step_synthetic(step as f32 / 60.0);
        }
        let sim_seconds = sim_start.elapsed().as_secs_f64();
        let snapshot = snapshot_from_lattice(engine.lattice(), engine.settings());
        let start = Instant::now();
        let mesh = fluid_mesh(&snapshot, Selection::default(), FluidOptions::default()).unwrap();
        println!(
            "A|spacing={spacing}|dots={}|triangles={}|mesh_seconds={:.3}|simulation_seconds={sim_seconds:.3}|estimate_error=0%",
            snapshot.rest.len(),
            mesh.triangles.len(),
            start.elapsed().as_secs_f64()
        );
    }
    let mut engine = Engine::new(Settings::default()).unwrap();
    engine.start_recording().unwrap();
    let sim_start = Instant::now();
    for step in 0..600 {
        engine.step_synthetic(step as f32 / 60.0);
    }
    let sim_seconds = sim_start.elapsed().as_secs_f64();
    let take = engine.stop_recording().unwrap();
    let range = TrailRange::new(0, 600, take.steps.len()).unwrap();
    let progress = AtomicUsize::new(0);
    let start = Instant::now();
    let built = trail_mesh(
        &take,
        range,
        Selection::default(),
        FluidOptions::default(),
        TrailOptions {
            style: TrailStyle::SweptVolume,
            ..Default::default()
        },
        None,
        &progress,
    )
    .unwrap();
    println!(
        "B|range=10s|samples={}|triangles={}|mesh_seconds={:.3}|recording_seconds={sim_seconds:.3}|progress={}",
        built.samples,
        built.mesh.triangles.len(),
        start.elapsed().as_secs_f64(),
        progress.load(std::sync::atomic::Ordering::Relaxed)
    );
}
