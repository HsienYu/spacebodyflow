# S2: Tracking area and multi-person sensing

Workflow: hybrid verification (global rules Section 7). Everything that can be separated from the cameras goes through full TDD (Section 5): area geometry, cross-camera matching, triangulation per person, track ids, the single-mode pick, message building. The camera path is verified by the user on the Mac with a manual protocol you write before implementing.

## Context

Read `PLAN.md` in full first: Decisions (2026-11-21 "Tracking area and people"), "Build phase" > "Contracts" (Pose stream v1, Tracking area, Sensing launch flags, the v0 one-camera rule), and the S1 task note. Then `sensing/README.md`, `sensing/core.py`, `sensing/main.py`, `tests/sensing/`, `tests/manual/two-camera.md`.

Today each camera runs MediaPipe Pose Landmarker with `num_poses=1` (`sensing/main.py`, `landmarks()` takes `pose_landmarks[0]`), the `Pairer` pairs frames by time, `JointTracker` triangulates per joint with the one-camera fallback (ray at the last triangulated distance for up to 0.5 s, conf halved), and `PoseSender` sends pose stream v0. With two people in view, each camera can pick a different person and the triangulated skeleton is wrong. The user decided (2026-11-21): track only inside the taped area; Single or Multi (up to 4); Single tracks the first person in until they leave.

## Target

1. **Detection**: per camera, detect up to `max + 2` poses (so people outside the area are seen and rejected instead of taking a slot); Single detects up to 3. Keep each person's 2D landmarks and confidences.
2. **Cross-camera matching**: decide which person in camera A is which person in camera B, by geometric consistency between the two calibrated views (for example triangulation residual or epipolar distance summed over reliable joints), as a global assignment with a rejection threshold. A pairing that is geometrically inconsistent is rejected, never forced. State your method and threshold and why.
3. **Per-person triangulation** with the existing per-joint rules, including the one-camera fallback per person (a person seen by one camera keeps their track and uses their own last distances).
4. **Tracking area** exactly as in the Contracts: convex hull of the `y = 0` marks in `marks.json`, `--area-margin`, floor point from the ankles else the pelvis, enter inside, leave beyond 0.10 m or after 1.0 s lost.
5. **Track ids**: stable across frames (associate by 3D position with a maximum plausible speed), never reused within a session, survive a short one-camera stretch.
6. **Modes**: `--people single|multi`, `--max-people N` (1 to 4, default 4). Single: earliest-entered person still inside; hand-over to the next earliest when they leave. Multi: up to N inside, ordered by entry time when more than N are inside (later entrants wait).
7. **Output**: pose stream v1, one datagram per frame, as the Contracts; `detected` and `outside` counts. Add a `--stream-version 0` flag that sends v0 from the Single pick, so an older engine still works.
8. **Log line** once a second: add `people`, `outside`, `id_switches`, `unmatched_a`, `unmatched_b` to the existing `fps_a=...` line (keep the existing fields and order; the app's supervisor waits for `fps_a=`).
9. `sensing/README.md`: the flags, the area rule, and how to read the log fields.

## Tests (red first, all synthetic, run on studio)

Build 3D skeletons, project them through two synthetic calibrations (the existing test helpers or new ones in `tests/sensing/`), add pixel noise and misses, and test:
- Area: convex hull from marks (non-convex input, collinear points, fewer than 3 floor marks refused), margin, inside/outside, hysteresis at the edge (a person standing on the line does not flicker in and out over 100 frames of noise).
- Matching: two and four people matched correctly with noise; a deliberately wrong pairing rejected by the threshold; a person visible in only one camera not matched to someone else.
- Tracks: two people crossing paths in both views keep their ids; a person occluded in one camera for 0.4 s keeps the id and uses the one-camera fallback; a track lost for more than 1.0 s ends and a returning person gets a new id; ids are never reused.
- Single pick: first-in kept when a second person walks nearer the centre; hand-over when the first leaves; nobody inside gives `people: []`.
- Multi: more than N inside gives the N earliest; outsiders counted in `outside`.
- Message: v1 schema (validate against the Contracts, finite numbers, ids u32), `--stream-version 0` gives a valid v0 message.
- Adversarial: NaN or infinite landmarks, a marks file with all floor marks collinear, `--max-people 0` or `9` refused with a message, an absurd jump (a person teleporting 5 m in one frame) does not keep the old id.

## Manual protocol (write it before implementing)

`tests/manual/multi-person.md` for the user on the Mac with the taped area and two cameras, in the style of `tests/manual/two-camera.md`: Single with one person, with a second person standing outside then walking in (first-in kept), hand-over when the first leaves; Multi with 2, 3 and 4 people; one person walking out across the tape and back; two people standing in line with the camera baseline (the hard case). Record for each: pair fps (report the number for Single and for 2, 3, 4 people; no pass/fail threshold yet, the user decides after seeing it), id switches, lost tracks, enter/leave latency at the tape, and log excerpts.

## Constraints

- Ownership: `sensing/**` (keep the calibration paths working unchanged), `tests/sensing/**`, `tests/manual/multi-person.md`. Do not edit `PLAN.md`, `docs/**`, `engine/**`, `experiments/**`.
- Pin any new Python dependency exactly in the requirements (prefer none; SciPy's `linear_sum_assignment` is acceptable if already present, otherwise a small exact assignment for at most 6 x 6 is enough).
- No camera can be opened on studio or over SSH to the Mac; do not claim camera behaviour. The Swift helper is unchanged.
- English only. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (in your report)

- Red lines, then the final `tests/sensing` pytest summary (24 passed before you); complete output saved in `tests/sensing/results/` or the path the README names; every failure quoted in full.
- A synthetic end-to-end run: a recorded sequence of 4 synthetic people (two crossing, one leaving and returning, one outside) through the full pipeline to UDP, with the received v1 messages checked; state frames per second of the pure-Python path on studio.
- The manual protocol file.
- Deviations, stated honestly.
