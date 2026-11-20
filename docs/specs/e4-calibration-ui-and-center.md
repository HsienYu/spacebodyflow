# E4: In-app calibration and "Set center" from the dancer

Workflow: production feature, full TDD (global rules Section 5) for all logic separable from the window and the cameras; camera behaviour verified only by the user on the Mac (hybrid, Section 7).

## Context

Read `PLAN.md` in full first (Decisions 2026-11-20, "Build phase" > "Contracts", the S1, E1, E2, E3 task notes). User decisions (2026-11-20, after trying the app):
- Calibration must have its own interface inside the app, not OpenCV pop-up windows.
- The dancer walks to the middle of the space, and the operator initialises the centre from where the dancer stands.

Today: `sensing/main.py --calibrate` opens one OpenCV window per camera, the user clicks the taped marks in file order, and `sensing/core.py` `calibrate()` (tested) writes `sensing/runs/calibration/<sha256(uniqueID)[:16]>.json`. The app's Calibrate button (E3) just runs that. Placement: `sbf-core` `PoseTracker::align` sets `room_to_volume` so the current pelvis lands on the initial position; it is also done automatically on the first room-space pose after connecting, and it is not persisted.

## Target

### A. Calibration screen in the app

A Calibration mode (a button in the Input group opens it; it replaces the 3D view while open, or a large modal; Back returns):
1. **Two live previews**, camera A and camera B side by side, from the cameras selected in the Input group. A running sensing source is stopped first (with a notice). The app reads frames by running the existing Swift helper `sensing/camera-capture --id <uniqueID>` directly (raw frame protocol: little-endian u32 width, height, stride, then BGRA rows; see `sensing/main.py` `Capture`), uploads them as egui textures, at a reduced preview rate if needed. Build the helper first if missing by running `sensing/run-mac.sh --list-cameras` (it builds it), with the "preparing" state as in E3.
2. **Marks table**: the marks from `sensing/marks.json` (create from `sensing/marks-example.json` if absent, never overwrite), editable in the app: index, x, y, z in metres, add, delete, reorder, Save. Validation as in `sensing/core.py` `_check_marks` (at least 4 floor marks with y = 0, mark 0 at the origin, no duplicates, not collinear), shown inline before any calibration can run.
3. **Clicking**: the next mark to click is highlighted in the table and named on the preview ("Click mark 3 (x 2.00, z 2.00)"); click on a preview places that camera's point; points are drawn numbered; drag to adjust; Undo, Clear for each camera; a mark may be marked "not visible" for one camera only if at least the minimum remains. Zoom the preview (scroll or a magnifier) for precise clicks.
4. **Solve**: when both cameras have their points, Calibrate runs the existing, tested Python calibration on the clicks, non-interactively, so there is one implementation. Add to `sensing/` a CLI path, for example `sensing/run-mac.sh --calibrate-from-clicks <clicks.json>`, which reads marks, per-camera uniqueID, name, image size and clicks, calls `core.calibrate`, writes the same calibration files, and prints one JSON result line per camera (rms_px, per-mark errors, worst mark, fov). TDD it in `tests/sensing/` (malformed clicks file, count mismatch, unknown camera, success writes the same file `main.py --calibrate` would).
5. **Result**: per camera RMS with a colour (green under 3 px, amber 3 to 5, red above 5), per-mark error, the worst mark highlighted on the preview, and the reprojected marks drawn over the live image so the user sees the fit. Accept saves (already written by the CLI; Accept just closes), Redo clears the clicks.
6. The old OpenCV path (`sensing/run-mac.sh --calibrate`) keeps working for the terminal.

### B. Set center from the dancer

1. A **Set center** button, prominent in the bottom bar's Input group (and in the Dancer panel), enabled only with a live room-space stream.
2. Pressing it starts a countdown (default 3 s, settable 0 to 10 s, shown large over the 3D view) so a dancer working alone can walk to the middle; then it samples the pelvis for 1 s and averages (x, z). If the pelvis moved more than 0.10 m (max horizontal deviation from the mean) or fewer than 10 samples arrived, it refuses with the reason and offers Retry.
3. On success it sets the placement offset so that this point maps to the dancer's initial position (default the volume centre), exactly as `align` does, but from the averaged sample.
4. **Persist it**: the offset survives restarts and source restarts. Contract change, coordinator-approved: `Settings` gains `room_to_volume_m: Option<[f32; 3]>` (versioned JSON, old files load with `None`); when it is `Some`, the engine uses it and does NOT auto-align on the first pose; when it is `None`, the E1 behaviour (auto-align on the first room-space pose) stays. "Clear center" sets it back to `None`. A recorded take stores the offset in its settings, so playback is unchanged. Update `sbf-core` and its tests for this, red first (load an old settings file; persisted offset used after a new `PoseTracker`; auto-align skipped when set; clear restores auto-align; take round-trip keeps it).
5. Show the stored centre state in the Dancer panel: "Center set 2026-11-20 22:40 (pelvis 1.02, 0.98 in room)" or "Center: automatic (first pose)".

## Tests (red first)

- `sbf-app`: frame-protocol reader (valid frame, truncated header, absurd sizes, short body), click model (order, highlight next, undo, clear, not-visible rules, drag), marks table edits and validation messages, calibration result parsing (one JSON line per camera, malformed line, non-zero exit with stderr), Set-center sampler (countdown, too few samples, too much movement, success average), process cleanup of the two preview helpers on Back, on window close and on drop (stub helpers, as in E3).
- `sbf-core`: the persisted offset items in B.4.
- `tests/sensing/`: the `--calibrate-from-clicks` path in A.4.
- Adversarial: a marks file with NaN or a huge value is refused, a clicks file naming a uniqueID that is not one of the selected cameras is refused, a camera name with shell metacharacters stays one argument.

## Screenshots

Extend the screenshot mode with stub frames (synthetic images with drawn marks, no real camera): (a) calibration with clicks half done, (b) result with RMS colours and reprojected marks, (c) Set center countdown, (d) Dancer panel with a stored centre. Under 5 MB in total, in `engine/crates/sbf-app/results/screenshots-e4/`.

## Constraints

- Ownership: `engine/crates/sbf-app/**`, `engine/crates/sbf-core/**` (only for B.4), `engine/run-app-mac.sh`, `engine/.gitignore`, Cargo's lock changes, `sensing/main.py`, `sensing/core.py` (only additions for A.4), `sensing/run-mac.sh`, `sensing/README.md`, `tests/sensing/**`. Do not edit `PLAN.md`, `docs/**`, `experiments/**`, `sbf-export`.
- Exact pins for new dependencies (prefer none; egui textures are enough for previews).
- Every cargo command under `systemd-run --user --scope -p CPUQuota=300% ...` with `CARGO_BUILD_JOBS=4`; fps with the release build only; 10 cm release fps stays within 5 % of 59.
- No camera can be opened from studio or over SSH to the Mac; do not claim camera behaviour. `swiftc` is not on studio.
- English UI. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (in your report)

- Red summary lines and the final `cargo test --workspace` summary lines, and the `tests/sensing` pytest summary (17 before plus the E3 follow-up's), complete outputs saved under the crates' `results/`; every failure quoted in full.
- The screenshot list with what each shows.
- Release fps at 10 cm on studio.
- Deviations, stated honestly.
