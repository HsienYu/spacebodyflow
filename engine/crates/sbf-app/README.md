# SpaceBodyFlow app

`sbf-app` is a Rust desktop window for the SpaceBodyFlow lattice engine. It shows the live lattice and dancer, edits volume and simulation settings, records and opens takes, plays them with J/K/L transport, and exports the current lattice without the dancer.

## Setup and run

From `engine/`, run `cargo run --release -p sbf-app`. On macOS, use `./run-app-mac.sh`; pass `--cam-a NAME --cam-b NAME` to start the stereo sensing source as well. Camera selection uses names or unique IDs from `../sensing/run-mac.sh --list-cameras`. The app starts in synthetic mode for use without cameras. The source listens at `127.0.0.1:9600` by default.

## Files

`settings.json` in the working directory restores settings at launch. Recordings go to `takes/`, exports to `exports/`, and Mac sensing logs to `logs/`; these are gitignored. An existing export destination is refused. The export panel shows spacing-based defaults for displaced-dot threshold, cube edge, and surface radius; unchanged fields use the export crate defaults. You can supply an explicit export path in the panel. The initial position is numeric; floor clicking is not implemented.

## Test and verification

Run `cargo test --workspace` from `engine/` and `bash crates/sbf-app/tests/launcher.sh`. Run `target/debug/sbf-app --screenshot crates/sbf-app/results/screenshots` for headless Vulkan screenshots of the actual controls. The scripted sequence covers Live in Free and Locked placement with every section expanded, Playback at mid-take with Timeline open, and Export after a real PLY export. The app needs an active desktop compositor for an interactive Vulkan window; an Xvfb surface is insufficient on the studio host. Camera behavior and Mac Metal rendering require separate on-device verification.

## Timing

The app runs at most two simulation steps per display frame and drops accumulated time beyond that to keep the controls responsive. When simulation falls behind real time, it shows the achieved simulation-time ratio. A take recorded while behind real time plays back faster than the real performance because take time is step count divided by 60.

## Deployment

The Mac launcher builds release quietly, allows up to 10 minutes for sensing preparation and camera open, then waits up to 20 seconds for the first `fps_a=` line, and stops that source when the app exits. It prints the source log tail and camera-listing command if startup fails.
