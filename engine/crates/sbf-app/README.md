# SpaceBodyFlow app

`sbf-app` is the Rust desktop window for the SpaceBodyFlow lattice engine. Its left panel edits Volume, Dancer placement, Simulation, Display, and Settings. The bottom bar holds the timeline, input, transport, take, and export controls.

## Setup and run

From `engine/`, run `cargo run --release -p sbf-app`. On macOS, use `./run-app-mac.sh`. The launcher sets `SBF_ROOT` so the app can find `sensing/run-mac.sh`; it accepts `--cam-a NAME --cam-b NAME` as optional preselection and starts that pair inside the app. Without flags, the app starts with a synthetic dancer. Camera and external pose input use the listen address in Settings, default `127.0.0.1:9600`. The app reports a missing sensing script in the bar instead of blocking the window.

Choose Cameras in Input and press Refresh to list devices. First use prepares the Python environment and builds the Swift capture helper in the background, which may take minutes. Pick different cameras for A and B, then Start or Calibrate. Calibration needs `sensing/marks.json` with measured floor coordinates; the bar offers a button to copy `sensing/marks-example.json` when absent and never overwrites an existing file. The source log is under `engine/logs/`. Stop, switching input, and app exit terminate its process group.

Use REC to start a take and STOP to save it. In Playback, PLAY/PAUSE toggles, STOP returns to the start, the timeline scrubs, and the jog buttons step one frame. J/K/L shuttle reverse, pause, and forward; Space toggles playback; R starts or stops recording while a text field is not focused. The speed slider spans -8x to +8x. Mouse drag orbits, right or middle drag pans, wheel zooms. On a trackpad, hold Shift and use two finger scroll to orbit or pinch to zoom; hold Shift and Option while scrolling to pan. Scroll and pinch without Shift leave the view still. Ctrl or Option plus drag pans. Arrow keys orbit, +/- zoom, and F frames the volume. Onscreen view buttons provide fixed angles and zoom.

## Files and export

`settings.json` in the working directory restores settings at launch. Recordings go to `takes/`, exports to `exports/`, and sensing logs to `logs/`; these are gitignored. Takes are listed newest first with a UTC date/time and duration when readable. A corrupt take stays visible as unreadable, and opening it shows the core error while leaving the app in Live. Export supports PLY, glTF, STL cubes, and smooth or blocky STL surface. The options expander has displaced-only selection, threshold, cube edge, surface radius, iso level, and destination. An existing export destination is refused. The bar shows progress and output counts, size, and path.

## Test and verification

Run `cargo test --workspace` from `engine/` and `bash crates/sbf-app/tests/launcher.sh`. Run `target/debug/sbf-app --screenshot crates/sbf-app/results/screenshots-e3` for five headless Vulkan screenshots: synthetic Live, recording, Playback at mid-take, a stubbed input error and log tail, and an export result. The screenshots use 20 cm spacing to keep output small; interactive performance is measured separately at 10 cm in release mode. The Rust tests use synthetic core data and stub scripts, without cameras. Mac Metal rendering and live camera operation require on-device verification.

## Timing

The app runs at most two simulation steps per display frame and drops accumulated time beyond that to keep controls responsive. When simulation falls behind real time, the UI shows the achieved simulation-time ratio. A take recorded while behind real time plays back faster than the real performance because take time is step count divided by 60.
