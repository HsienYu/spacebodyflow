# S1: Two-camera sensing source

Workflow: hybrid (global rules Section 7). Calibration, frame pairing and triangulation are pure logic under full TDD (Section 5: red first, then green). The camera path is verified only by the user on the Mac with the manual protocol you write. Nothing on studio, and nothing over SSH to the Mac, can open a camera (macOS denies camera access to SSH sessions), so do not claim any camera, fps or accuracy result.

## Context

spacebodyflow tracks one dancer and turns the body into forces on a 3D dot lattice (Rust engine, separate task). Read `PLAN.md` in full first: the Requirements, the Decisions (2026-11-17 and 2026-11-20), "Shared contract: pose stream v0", the pose-spike findings, and "Build phase" > "Contracts". The contracts there are binding; if one is unworkable, stop and ask the coordinator instead of changing it.

The monocular spike in `experiments/pose-spike/` (MediaPipe source `mediapipe/main.py`, floor calibration `mediapipe/calibration.py`, launcher `run-mac.sh`) is your reference. Copy what you need into `sensing/` and bring it under tests; never import from or edit `experiments/`.

## Target

A production Python source, run on the user's Mac (Apple M3 Max, macOS 27.2.1, Python 3.11 at `/opt/homebrew/bin/python3.11`), that:

1. **Lists cameras and opens two by name.** Any two of: the MacBook built-in camera, an iPhone via Continuity Camera, an OBSBOT, a USB webcam. The user selects each by its AVFoundation localized name or uniqueID (`--cam-a "<name or uniqueID>" --cam-b ...`), and `--list-cameras` prints both for every video device. Invariant: the device opened is the one the user named, and the source prints the opened device's name and uniqueID at start so the user can confirm it. OpenCV indices on macOS are known to reorder between sessions and do not follow AVFoundation's discovery order (see PLAN pose-spike findings), so selection must not rely on a fixed index. The mechanism is yours (for example PyObjC AVFoundation capture by uniqueID, or a verified name-to-index mapping); say in the README why it satisfies the invariant and what the user must check on the Mac.
2. **Calibrates each camera from taped floor marks.** The user tapes N >= 4 marks (recommend 6 to 8, spread over the floor, every mark visible to both cameras) and gives their measured room coordinates in a marks file. Marks may also include points at a known height (for example tape on a wall or a stand: x, y, z), which make the two camera poses better constrained than a single plane; support them, recommend at least one in the protocol. Per camera: a live view where the user clicks the marks in file order (wait for exposure to settle; r resets, Enter confirms, Esc cancels), then intrinsics (focal estimate from the marks as the spike does, or a given FOV as fallback) and pose (PnP) in the room frame. Save a versioned JSON calibration (camera name and uniqueID, image size, intrinsics, rotation, translation, per-mark reprojection error) and reuse it on later runs while the cameras stay put. Print per-camera RMS reprojection error and warn above a threshold you justify.
3. **Estimates 2D pose per camera and triangulates.** MediaPipe Pose Landmarker (the spike's pinned full model and SHA-256 check) on each camera in parallel so two cameras do not halve the frame rate. Pair frames from the two cameras by arrival time (nearest within a tolerance you justify, about half a frame period); report pairing skew. Triangulate each joint from the two views (linear DLT, optionally refined) using normalized image coordinates and the calibration; reject points behind either camera or with a large reprojection residual. One-camera joints follow the PLAN contract (on that camera's ray at the distance of the last triangulated position if at most 0.5 s old, conf = 0.5 x confidence; else omitted).
4. **Sends pose stream v0** to `127.0.0.1:9600` by default (`--target`), `"source": "mediapipe-stereo"`, `"space": "room"`, joint names per the contract (COCO-17 union plus `pelvis`, `neck`, `head` where derivable: pelvis = hip midpoint, neck = shoulder midpoint).
5. **Logs** per-camera fps, pair rate, skew, processing latency and tracking loss once a second, and writes a run log under a gitignored `sensing/runs/`. No video or frames are ever written.

Also: a Mac launcher `sensing/run-mac.sh` (must work under macOS `/bin/bash` 3.2 with `set -u`: empty arrays need `${a[@]+"${a[@]}"}`) that creates the venv, installs exact pinned requirements only when `requirements.txt` changed (SHA-256 stamp, as the spike launchers do), verifies the model hash, and offers `--list-cameras`, `--calibrate`, and a run. If a camera fails to open, stop with the error and how to list cameras; never continue with one camera silently.

## Tests (red first)

Under `tests/sensing/` (pytest, pinned in a requirements file), with a README per global rules Section 5. Use synthetic cameras: known intrinsics and poses, project known 3D points, add noise.

- Calibration: recovers synthetic camera poses within a stated tolerance from 4, 6 and 8 floor marks, and with a height mark; rejects fewer than 4 marks, collinear marks, duplicate marks, and a click count that does not match the marks file; reports which mark has the largest error when one click is wrong (adversarial: two marks swapped).
- Triangulation: exact on noise-free synthetic views; error bound with pixel noise; rejects a point behind a camera; small-baseline case flagged; one-camera fallback follows the contract exactly (age 0.4 s used, 0.6 s omitted, conf halved).
- Pairing: nearest-match within tolerance, drops unmatched frames, handles one camera stalling, reports skew.
- Stream: messages validate against the v0 contract (version, space, joint names, units, conf range, monotonic frame counter); malformed calibration file and wrong version are refused with a clear message.
- Camera selection logic (the part testable without a camera): name and uniqueID matching, ambiguity (two devices with the same name) refused with a list, missing device refused.

## Manual protocol

Write `tests/manual/two-camera.md` before the implementation is final: tape layout with a diagram in text (for example a 2 x 2 m square plus centre and one height mark), measuring with a tape measure, camera placement (two cameras about 60 to 90 degrees apart, both seeing all marks and the whole dancer, OBSBOT tracking and zoom off), calibration steps, then measurements with budgets:
- pair rate >= 25 per second and processing latency p95 <= 60 ms;
- standing on each taped mark: median horizontal pelvis or ankle-midpoint error <= 10 cm;
- standing still 10 s: wrist and hip 3D jitter <= 3 cm;
- bone length (forearm, shin) standard deviation over a 30 s movement <= 3 cm;
- tracking loss < 5 %.
Use the existing `experiments/pose-spike/receiver` `summarize` tool where it fits (it reads pose stream v0 CSV) and say exactly which commands to run; if it cannot measure something (bone length), add the measurement to `sensing/` as a tested helper rather than editing `experiments/`.

## Constraints

- Ownership: you may create and edit only `sensing/**`, `tests/sensing/**`, `tests/manual/two-camera.md`, and the root `.gitignore` (only to add `sensing/runs/` and similar). Do not edit `PLAN.md`, `experiments/**`, `engine/**`, or other specs.
- Exact pins for every dependency. No real camera frames, video or personal data in the repo or test fixtures.
- Heavy commands run under `systemd-run --user --scope -p CPUQuota=600% <command>` (the studio host powers off near 85 C).
- English in code, UI, and docs. No emoji in markdown.
- Commit on your branch with messages that say why. Do not push.

## Acceptance (put all of this in your report)

- The red run's pytest summary line, then the final full `tests/sensing` summary line; complete output saved to `tests/sensing/results/pytest.txt` (and any failure quoted in full).
- A synthetic end-to-end check: two synthetic camera streams (projected from a known 3D skeleton moving through the room) through pairing, triangulation and the sender to a local UDP socket, with the measured joint error stated.
- `bash -n sensing/run-mac.sh` and a note on what you could not check (anything that needs a camera).
- Deviations from this spec or from TDD, stated honestly.
