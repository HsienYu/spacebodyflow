# App tests

Run `cargo test -p sbf-app` from `engine/` for the Rust integration suite, and `bash crates/sbf-app/tests/launcher.sh` for shell argument cases. `app_logic.rs` covers transport speed and jog boundaries, bounded simulation catch-up, UI export defaults and plain status labels, settings validation and persistence, playback failure, lattice snapshots, export options and destination errors from the E2 acceptance criteria. `launcher.sh` runs the Mac launcher with stubbed app, cargo, and sensing source to cover no-camera, paired cameras, missing values, and a 30-second preparation phase without needing macOS hardware.

The Rust suite uses synthetic core data and temporary files; no fixtures, camera, or GPU are required. New input boundaries need success, invalid, and collision cases.
