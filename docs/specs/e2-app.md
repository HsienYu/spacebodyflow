# E2: The spacebodyflow app (`sbf-app`)

Workflow: production feature. Full TDD (global rules Section 5) for every piece of logic that can be separated from the window: UI state and transport logic, settings edits and their validation, the live/playback switch, the Engine-or-Timeline-to-Snapshot conversion, export option handling and file naming, launcher argument handling. The rendering and the interactive window are verified by a screenshot mode (studio Vulkan, coordinator also on the Mac with Metal) and by the user on the Mac (hybrid, Section 7).

## Context

Read `PLAN.md` in full first: Requirements, Decisions (2026-11-17, 2026-11-20), "Build phase" > "Contracts" and the task notes for S1, E1, X1. The contracts are binding; if one is unworkable, stop and ask the coordinator.

Merged on main and yours to build on (do not modify them; if you need an API change, stop and ask):
- `engine/crates/sbf-core`: settings, lattice and sim, pose input and placement (`Free`/`Locked`/Align), recording (`Take`), `Timeline` (seek, jog, speed, play/pause). API list: `engine/crates/sbf-core/results/report.md` and `README.md`.
- `engine/crates/sbf-export`: `Snapshot`, `Selection`, PLY, glb, STL cubes, STL surface with `SurfaceStyle::Smooth` (default) or `Blocky`. API: `engine/crates/sbf-export/results/report.md` and `smooth-followup.md`.
- `sensing/`: the two-camera source; it sends pose stream v0 room space to `127.0.0.1:9600`; launcher `sensing/run-mac.sh` (see `sensing/README.md`).

Reference for window, rendering and egui (copy what you need, never depend on `experiments/`): `experiments/lattice-viewer/src/main.rs`, `render.rs` (winit 0.30, wgpu 30, egui 0.37 with the `default_fonts` feature, which is required or panel text does not render), its screenshot mode, and `run-viewer-mac.sh` (the macOS `/bin/bash` 3.2 fixes: empty arrays under `set -u` need `${a[@]+"${a[@]}"}`; the requirements SHA-256 stamp; the "wait for the source's start line, else print its log tail and stop" pattern).

## Target

A binary crate `engine/crates/sbf-app`: one window, a 3D view and side panels, English UI.

1. **3D view.** The dot lattice (instanced points as in the viewer; dot size, rest-dot opacity, colour by displacement), the volume box, a floor marker at the dancer's initial position, the dancer as bone capsules or lines from the current influencers (hidden in export, shown in the view; toggle), orbit, pan and zoom with a reset button.
2. **Volume panel.** W, H, D (metres) and spacing, with Apply (rebuilds the lattice; refused while recording, with the reason shown). Shows the dot count and refuses above the core's cap.
3. **Dancer panel.** Initial position x, z (numeric fields, and set by clicking the floor in the view if you can do it cleanly); `Free` / `Locked`; an Align button; status: input source name, `space`, packets per second, age of the last packet, rejected-packet count with the last reason, the dancer's current volume position. When the stream is `camera` space, `Free` is disabled with the core's reason as a tooltip or label.
4. **Input panel.** Listen address (default `127.0.0.1:9600`, Apply restarts the receiver), and a Synthetic dancer toggle for working without cameras.
5. **Simulation panel.** Bounce / persist and their parameters, with ranges matching the core's validation.
6. **Record and takes.** Record / Stop. A stopped take is saved automatically to `takes/<UTC timestamp>.sbftake` beside the app's working directory (gitignored), and the path is shown. Open take (file dialog or a path field plus a recent-takes list). While a take is open the app is in Playback; a clear control returns to Live.
7. **Timeline (Playback).** Scrub bar with the current time and duration; play/pause; jog one step back or forward (buttons and keys); shuttle with a signed speed from -8x to +8x including slow motion (a slider plus the J/K/L convention: J reverse, K pause, L forward, repeated presses step the speed). The view shows the take's state at the current time, including the dancer from the recorded influencers.
8. **Export.** Exports the current state, Live or Playback, without the dancer. Format: PLY, glTF (.glb), STL cubes, STL closed surface (Smooth default, Blocky option). Selection: all dots or displaced dots with threshold. Cube edge, surface radius and iso level with the export crate's defaults. Destination: `exports/<take or live>-<time>-<format>.<ext>` by default (gitignored), editable. Show the counts (dots, vertices, triangles), the surface grid cell size when reported, the file size and any error. Export must not stall the window: run it off the UI thread and show progress or a busy state.
9. **Settings persistence.** Save and load the core `Settings` JSON (last used settings restored at start; a Reset to defaults button).
10. **Performance and logging.** Log fps, sim step time and render time once a second; the UI stays interactive at 10 cm on the M3 Max (target >= 55 fps, as the spike viewer reached 57).
11. **Screenshot mode** for verification without a person: `--screenshot <dir>` renders a scripted sequence with the synthetic dancer and writes PNGs: Live with each panel open, Free and Locked, a recorded take sought to its middle, and the Export panel after a real export to a temp directory (the export result shown in the panel). Exit non-zero on any error.
12. **Mac launcher** `engine/run-app-mac.sh`: builds the app in release and starts it. With `--cam-a <name or uniqueID> --cam-b <...>` it also starts `sensing/run-mac.sh` with those cameras in the background, logs it to a gitignored file, waits up to 20 s for the source's start line, and if the source exits first prints the log tail and how to list cameras, without starting the app. Without camera flags it starts the app alone (synthetic or any external source). Must work under macOS `/bin/bash` 3.2 with `set -u`. Quiet output: no cargo noise on success.

## Tests (red first)

Under `engine/crates/sbf-app/tests/` with a README per Section 5. Keep logic in modules the window code calls, so it is testable without a GPU: transport and shuttle state (J/K/L sequences, clamping at the ends, jog at the ends, speed list), the Live/Playback switch, Apply-volume refused while recording, Free disabled for camera space, export destination naming and collision handling (never overwrite silently), export option validation, Engine-or-Timeline to `Snapshot` conversion (lengths and values match the source state; the dancer is never in it), settings persistence round-trip and a corrupt settings file falling back to defaults with a visible message, and launcher argument handling (camera flags present or absent, a missing value refused). Adversarial: a take file that fails to load shows the core's error and leaves the app in Live; an export path in a missing or read-only directory gives an error, not a crash.

## Constraints

- Ownership: only `engine/crates/sbf-app/**`, `engine/run-app-mac.sh`, `engine/Cargo.lock` (Cargo's own changes), and `engine/.gitignore` (to add `takes/`, `exports/`, logs). Do not edit `PLAN.md`, `docs/**`, `experiments/**`, `sensing/**`, or the other crates.
- Exact version pins (`=x.y.z`), reusing the viewer's versions where they fit (wgpu 30.0.2, winit 0.30.13, egui 0.37.0 with `default_fonts`).
- Every cargo command runs under `systemd-run --user --scope -p CPUQuota=300% ...` with `CARGO_BUILD_JOBS=4` (the studio host powers off near 85 C).
- No camera can be opened from studio or over SSH to the Mac; do not claim live-camera behaviour. The Mac is reachable as `ssh mac` (checkout at the path of the `mac` git remote, `git remote get-url mac`) for building and for the screenshot mode only if it works without a display session; if it does not, say so, and the coordinator will check on the Mac.
- English only. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (put all of this in your report)

- The first red run's summary line, then the final `cargo test --workspace` summary lines (the workspace had 18 tests before you); complete output saved to `engine/crates/sbf-app/results/cargo-test.txt`; every failure quoted in full.
- The screenshot PNGs from studio under `engine/crates/sbf-app/results/screenshots/`, each listed with what it shows; keep the total under 5 MB.
- `bash -n engine/run-app-mac.sh` and, if you could run it on the Mac, its output.
- Measured fps at 10 cm and 5 cm where you could measure it, with the machine named.
- Deviations from this spec or from TDD, stated honestly.
