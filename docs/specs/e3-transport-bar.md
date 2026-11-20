# E3: Bottom transport bar and in-app camera control

Workflow: production feature, full TDD (global rules Section 5) for every piece of logic separable from the window: transport state machine, key bindings, take listing, camera list parsing, the sensing-process supervisor, export option handling. Rendering verified by the screenshot mode on studio (Vulkan) and by the coordinator on the Mac (Metal); live cameras only by the user.

## Context

Read `PLAN.md` in full first (Decisions 2026-11-20, "Build phase" > "Contracts", the S1, E1, X1, E2 task notes). The user tried the E2 app design and decided (2026-11-20):
- Camera input, record and takes, timeline and export move into one bar at the bottom of the window, operated like a video editor or audio recorder: record, play, pause, stop buttons.
- The left panel keeps only Volume, Dancer, Simulation, Display (dot size, rest opacity, show dancer, reset view) and Settings.
- Cameras are chosen, started, stopped and calibrated inside the app, not with launcher flags.

The code to change is `engine/crates/sbf-app` (E2, merged). Do not change `sbf-core`, `sbf-export` or `sensing/`; if you need an API change there, stop and ask the coordinator.

## Target layout (agreed with the user)

```
+-------------------------------------------------------------+
| [Volume]   |                                                |
| [Dancer]   |              3D view                           |
| [Simul.]   |                                                |
| [Display]  |                                                |
+-------------------------------------------------------------+
| 00:12.4 |=======O------------------------------| 01:30.0    |
| Input: [Cameras v] A:[FaceTime v] B:[iPhone v] (o)LIVE 29fps|
| [REC] [|<] [<|] [>] [||] [STOP] [|>] [>|]  speed [-8..+8] 1x|
| Take: [2026-11-20 21:50 v] [Open]  | Export: [STL surf v][Go]|
+-------------------------------------------------------------+
```

Exact arrangement within the bar is yours as long as it stays a bottom bar with these groups, readable at 1280 px wide and on the MacBook's built-in display.

## Behaviour

1. **Timeline row.** Current time and duration. In Live while recording: the elapsed recording time grows and the bar fills. In Playback: a scrub bar over the take (drag to seek), with the playhead.
2. **Transport buttons**, with clear enabled/disabled states and a red, blinking or filled REC while recording:
   - REC: in Live, start recording; while recording it is the active state. Not available in Playback.
   - STOP: while recording, stop and save the take (as E2 does, to `takes/<UTC>.sbftake`) and show its path; in Playback, pause and return the playhead to the start.
   - PLAY / PAUSE (one toggling button or two): Playback only.
   - Go to start, step back one frame, step forward one frame, go to end.
   - Shuttle speed -8x to +8x including slow motion, with the current speed shown; J/K/L keys as in E2; Space toggles play/pause; R starts/stops recording (only when the 3D view or bar has focus, never while typing in a text field).
3. **Input group.** A source selector: Synthetic dancer, Cameras, External (any pose stream v0 sender on the listen address). For Cameras: A and B dropdowns filled from the sensing camera list (name, with uniqueID as tooltip; a Refresh button), Start and Stop, Calibrate. A status light and text: stopped / preparing / live / error, pair fps or packets per second, packet age, rejected count; on error, the reason and the last lines of the source log in a collapsible area. The listen address moves to Settings.
4. **Sensing process supervisor** (in the app, testable with stub scripts as `tests/launcher.sh` does):
   - The app finds the repository root from an environment variable set by the launcher (for example `SBF_ROOT`), falling back to the executable's path; it refuses with a clear message when `sensing/run-mac.sh` is not found.
   - Camera list: run `sensing/run-mac.sh --list-cameras` (it prepares the venv and builds the Swift helper on first use, which can take minutes: show "preparing" and do not block the UI), parse its `name<TAB>uniqueID` lines; malformed lines are skipped and counted.
   - Start: spawn `sensing/run-mac.sh --cam-a <uniqueID> --cam-b <uniqueID> --target <listen address>` in its own process group, log stdout and stderr to `engine/logs/sensing-<UTC>.log`, state `preparing` until an `Opened:` line (no time limit while preparing, a progress label every 10 s), then `live` after the first `fps_a=` line within 20 s; otherwise `error` with the log tail. Same camera for A and B is refused before spawning.
   - Stop, switching source, closing the window, and app exit always terminate the process group (TERM, then KILL after 2 s). No orphaned Python or capture processes (test with a stub that spawns a child).
   - Calibrate: requires `sensing/marks.json` (if missing, explain how to copy `sensing/marks-example.json` and edit it, with a button that copies it when absent, never overwriting); stops a running source first, then runs `sensing/run-mac.sh --cam-a ... --cam-b ... --marks sensing/marks.json --calibrate`, which opens the OpenCV click windows; shows its output (per-camera RMS and warnings) when it ends.
   - The previous launcher flags `--cam-a/--cam-b` keep working as a preselection (the app starts with those cameras selected and starts them), so a performance can start from one command.
5. **Take group.** A dropdown of the takes in `takes/` (newest first, with date, time and duration when readable), Open, and a "Live" entry or button returning to Live. A take that fails to load shows the core's error and leaves the app in Live.
6. **Export group.** Format dropdown (PLY, glTF, STL cubes, STL surface), an options popover or small expander with the E2 options (displaced only and threshold, cube edge, surface radius, iso, blocky) and the destination, and an Export button; progress and the result (counts, size, path) in the bar.
7. **3D view navigation** (user, 2026-11-20: the 3D view must zoom and rotate). E2 has left-drag orbit, right-drag pan and wheel zoom for a mouse; the user works on a MacBook trackpad, where right-drag is awkward and pinch does nothing. Make all of these work, with the navigation logic (camera state updates per gesture, clamping) unit-tested:
   - Mouse: left-drag orbit, right-drag or middle-drag pan, wheel zoom toward the view centre.
   - Trackpad: pinch to zoom (winit `PinchGesture`), two-finger scroll to orbit, Shift plus two-finger scroll to pan (PixelDelta scroll must no longer zoom when it is a trackpad scroll; decide the rule and test it), Ctrl or Option plus drag also pans.
   - Keyboard (when no text field has focus): arrow keys orbit, `+`/`-` zoom, `F` frames the whole volume.
   - On-screen view buttons in a corner of the 3D view: zoom in, zoom out, Front, Top, Side, Perspective reset; and a one-line hint of the gestures.
   - Gestures that start over the side panel or the bottom bar never move the camera; the zoom range allows seeing the whole 6 m volume and getting close to a single dot at 5 cm.
8. **Left panel** keeps Volume, Dancer (initial position, Free/Locked, Align, dancer position), Simulation, Display, Settings (including the listen address and Save/Reset). Remove the moved controls from it.

## Tests (red first)

Under `engine/crates/sbf-app/tests/` (extend the README): transport state machine (button enablement per state, REC/STOP/PLAY/PAUSE transitions, STOP semantics in each state, go-to-start/end, jog at the ends, shuttle and J/K/L, Space and R ignored while a text field has focus), take list ordering and unreadable files, camera list parsing (tabs in names, empty output, malformed lines), supervisor with stub scripts (slow preparation then success, failure before `Opened:`, no `fps_a=` within 20 s, stop kills the child and grandchild, app drop kills them, same camera refused), calibration preconditions (missing marks file, copy without overwrite). Adversarial: a camera name containing shell metacharacters is passed as an argument, never through a shell.

## Screenshots

Update the screenshot mode: (a) Live with Synthetic input and the bar, (b) recording in progress (REC active, elapsed time), (c) Playback mid-take with the scrub bar and transport, (d) Input group in the error state with a log tail (from a stub), (e) export result in the bar. Total under 5 MB.

## Constraints

- Ownership: only `engine/crates/sbf-app/**`, `engine/run-app-mac.sh`, `engine/.gitignore`, Cargo's lock changes. Do not edit `PLAN.md`, `docs/**`, `experiments/**`, `sensing/**`, other crates.
- Exact pins for any new dependency (prefer none).
- Every cargo command under `systemd-run --user --scope -p CPUQuota=300% ...` with `CARGO_BUILD_JOBS=4`. Measure fps with the release build only.
- No camera can be opened from studio or over SSH to the Mac; do not claim camera behaviour.
- English UI. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (in your report)

- Red summary lines for the new tests and the final `cargo test --workspace` summary lines (28 tests before you); complete output in `engine/crates/sbf-app/results/cargo-test.txt`; every failure quoted in full.
- Launcher and supervisor stub tests output.
- The screenshot list with what each shows.
- Release fps at 10 cm on studio after the change (must stay within 5 % of E2's 59 fps).
- Deviations, stated honestly.
