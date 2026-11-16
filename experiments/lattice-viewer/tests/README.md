# Viewer tests

Run `cargo test --release` from `experiments/lattice-viewer`. Rust idiom keeps small unit tests beside their modules in `src`; this is the exception to the dedicated test-folder default. `pose.rs` unit tests cover the pose stream v0 trust boundary, skeleton conversion, velocity handling and camera placement; `sim.rs` tests cover lattice rebuild counts. Tests use synthetic JSON and coordinates only. No camera frames or real personal data are stored. The screenshot protocol in the viewer README checks the renderer and fixed-step simulation.
