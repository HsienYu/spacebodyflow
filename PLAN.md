# Plan: spacebodyflow

Workflow: Hybrid verification (Section 7) -- user classified it as hardware / real-time (2026-11-16). Develop on studio, test on the Mac.

## Requirements (user, 2026-11-16)

- Track a dancer's skeleton with a camera first; WiFi CSI sensing is the next stage.
- The software defines a 3D volume and the point-cloud resolution.
- Between play and stop it records the direction limbs move through the cloud and how they push the cloud's flow.
- Two cloud modes: bounce (adjustable sensitivity and restitution), and persist (points stay where a limb moved them).
- A timeline records start to end and supports jog/shuttle scrubbing to study body-cloud relations.
- Other visualisations besides the point cloud.
- The 3D state at any time point, without the dancer, exports as a 3D model.
- Standalone application, real-time capable for live performance.
- Language: to be chosen with the user.

## Decisions (user, 2026-11-17)

- Sensing, stage 1: one ordinary RGB camera. The user sets the dancer's initial position and the volume size; room position comes from that calibration plus the pose model (monocular gives no absolute depth by itself).
- Point cloud: a regular 3D lattice of dots filling the defined volume, no image texture. Default volume 6 x 6 x 6 m; density and recording length are user settings.
- One dancer.
- Core engine in Rust. Sensing is a separate, swappable source behind a versioned stream; later sources: WiFi CSI or mmWave (comparison given to the user 2026-11-17, not decided).
- Performance machine: undecided; testing on the Mac (Apple M3 Max, 36 GB, macOS 27.2.1).
- Export consumers: any of Blender, Rhino, Unreal, 3D print -- support PLY and glTF at least, OBJ likely.
- Frame rate 25-60 fps; latency as low as possible.
- UI language: English only (user, 2026-11-17); no zh_TW strings needed in the app.
- Toolchain note: Mac rustc 1.89.0, studio 1.98.1; pin with rust-toolchain.toml.

## Decisions (user, 2026-11-20)

- lattice-viewer judged usable by the user ("上次的測試可以使用蠻好的"); 5 cm interactive fps not reported.
- Stage-1 sensing: two RGB cameras with triangulation, replacing monocular (closes the multi-camera decision of 2026-11-17).
- Calibration: taped floor marks at measured distances, not a printed ChArUco board.
- Cameras: any two of the MacBook built-in camera, an iPhone (Continuity Camera), an OBSBOT, or a USB webcam; the user picks them in the software by name ("都有可能 要可以選擇"). OBSBOT auto-tracking and zoom must be off; cameras stay fixed after calibration.
- Next build: the app sets the volume size and the dancer's initial position, records a take on a timeline, and exports STL in addition to PLY and glTF.
- STL export offers both: (a) each dot as a small cube, size settable, all dots or only displaced ones (for Blender and Rhino); (b) a closed, watertight surface around the displaced dots (for 3D printing).
- The dancer must not stay locked to the centre of the volume: the dancer moves through the volume as they move in the room; locking stays available as an option (user, mid-turn 2026-11-20: "舞者目前是鎖定在中心 要可以解鎖").
- App layout (user, after the first E2 screenshots): camera input, record and takes, timeline and export belong in a bottom transport bar with record, play, pause and stop; cameras are selected and started inside the app; the 3D view must zoom and rotate.
- Calibration gets its own screen in the app; the dancer walks to the middle and the operator sets the centre from there (user, 2026-11-20). Contract change: the placement offset is persisted in `Settings` (`room_to_volume_m`); when set, no auto-align on the first pose.
- Trackpad navigation only while Shift is held (user, 2026-11-20): Shift + two-finger scroll orbits, Shift + pinch zooms, Shift + Option + two-finger scroll pans; without Shift the trackpad does not move the view. Mouse unchanged.
- No single-camera quick-test mode (user, 2026-11-21, "不需要"): the camera path stays two cameras with taped-mark calibration; the synthetic dancer covers testing without cameras.
- REC starts from a clean volume (user, 2026-11-21, after the first Mac trial): every dot returns to rest before recording, so a take holds only what happens while recording; a Reset dots button does the same in Live.
- The user previews exports in Finder / Quick Look (2026-11-21). Coordinator decision: PLY and glTF gain a Cubes geometry (default) that previews there; Points stays as an option for point-cloud tools.
- Export at a time point: already the playhead in Playback (told the user 2026-11-21). Fluid exports (user, 2026-11-21: "有變成流體修飾過的匯出選項嗎？變成一個流暢的3d形狀", chose both): (A) a smooth, closed fluid surface of the dots at one time, with Smoothness; (B) a motion trail over an In/Out range on the timeline (swept volume, or flow-line tubes). In-app Preview shape added so smoothness can be tuned without exporting.
- Tracking area and people (user, 2026-11-21: "動態追蹤只需要發生在校正框線內, 然後要可以切換追蹤單人或多人"; supersedes "One dancer" of 2026-11-17): motion tracking happens only inside the floor area enclosed by the taped calibration marks; people outside are ignored. A switch between Single and Multi. Single: the first person to enter is tracked until they leave, others ignored even if nearer the centre. Multi: up to 4 people at once (settable 1 to 4). Multi-person fps on the Mac is measured and reported first; the user sets the ceiling after seeing it.
- Classification (coordinator): engine features (volume, initial position, lattice sim, timeline, recording, export) are kept product work, so full TDD (Section 5) in a new crate, porting spike code through tests; two-camera sensing is hybrid (Section 7): calibration and triangulation math under tests, the camera path under a manual protocol.

## Tasks

- [done] Create repo on studio, private GitHub remote, and the Mac test checkout with push-to-checkout sync.
- [done] Goal captured (Requirements above).
- [done] Camera, scope and stack decided (Decisions above).
- [done] Spike scope agreed by the user (Spike phase below).
- [done] First manual protocol: `tests/manual/pose-latency.md`.

## Spike phase (Section 6 and 7; started 2026-11-17)

Time-box: about two working sessions per spike. At the end, report findings even if the question is only partly answered; do not expand scope silently. Findings are the deliverable; spike code is not promoted without TDD.

### Shared contract: pose stream v0 (coordinator-owned)

Every pose source sends one UDP datagram per frame to `127.0.0.1:9600` (configurable), UTF-8 JSON:

```json
{"v": 0, "source": "mediapipe|apple-vision|...", "frame": 123,
 "t_capture_ns": 0, "t_send_ns": 0,
 "space": "room|camera",
 "joints": [{"name": "left_wrist", "x": 0.0, "y": 0.0, "z": 0.0, "conf": 0.0}]}
```

- Times: the sender's monotonic clock in nanoseconds; `t_capture_ns` is the camera frame's capture time when the API gives it, otherwise the time the frame reached the process (say which in the source's notes).
- Units: metres. `room` space: origin at floor calibration point 0, x and z on the floor, y up (right-handed). `camera` space when floor calibration is not done.
- Joint names: lower_snake_case, the union of COCO-17 names plus `pelvis`, `neck`, `head` where the source has them. A source omits joints it does not produce.
- The engine turns joints into "influencers": capsules between connected joints with a radius and a velocity. Later sources (WiFi CSI, mmWave) may send influencers or points with velocity directly; that is stream v1, not now.

### Archived

Lattice model, findings (lattice-bench, pose-spike) and finished spike tasks: `docs/plan-archive/2026-11.md`.

### Tasks

- [todo] Findings and decisions: density ceiling, CPU vs GPU authoritative sim, pose path.

## Build phase (started 2026-11-20)

Engine work is kept product code: full TDD (Section 5). Two-camera sensing is hybrid (Section 7): calibration, pairing and triangulation math under tests; the camera path verified by the user on the Mac with `tests/manual/two-camera.md`. Nothing on studio, and nothing over SSH to the Mac, can open a camera, so no worker claims camera behaviour. Production code never depends on `experiments/`; spike code moves by copy, red then green. Specs: `docs/specs/`.

### Contracts (coordinator-owned)

- **Pose stream v0, unchanged**, plus: default UDP target and engine listen address `127.0.0.1:9600` for every source and the engine (the viewer's 9601 was a spike-only workaround). The two-camera source sends `"source": "mediapipe-stereo"`, `"space": "room"`. `conf` in [0, 1]: a joint triangulated from both cameras carries the lower of the two per-camera confidences; a joint seen by only one camera is placed on that camera's ray at the distance of its last triangulated position if that is at most 0.5 s old, with `conf` = 0.5 x the camera's confidence (so conf <= 0.5 marks a one-camera joint); otherwise it is omitted. `t_capture_ns` is the earlier of the two paired frames' arrival times.
- **Room frame** (defined by the taped marks): origin at mark 0 on the floor, x and z on the floor, y up, right-handed, metres.
- **Volume frame** (engine): origin at a floor corner of the volume, x in [0, W], y in [0, H], z in [0, D], y up, metres. Volume = room + `room_to_volume` offset (translation only in this phase; the tape x axis is the volume x axis).
- **Dancer placement** (engine):
  - `Free`: joints move with the dancer. `room_to_volume` is set by "Align": offset = initial position - current pelvis floor position (x, z; y offset 0). Default for `space: room` streams. Align happens on demand and automatically on the first pose after connect.
  - `Locked`: pelvis pinned to the initial position (x, z on the floor; pelvis height from the pose), limbs relative to it; the spike viewer's behaviour.
  - A `space: camera` stream can only be `Locked`; `Free` is refused with a visible reason.
  - Initial position: (x, z) in the volume frame, default the volume centre, settable.
  - Persisted centre (2026-11-20): `Settings.room_to_volume_m: Option<[f32; 3]>`, set by Set center (1 s pelvis average after a countdown, refused if the pelvis moved more than 0.10 m) or Align; when `Some`, it is used as is and auto-align on the first pose is skipped; `None` keeps the auto-align.
- **Snapshot** (the only input to export; defined in `sbf-export`, `sbf-core` converts into it): `volume_size_m: [f32; 3]`, `spacing_m: f32`, `rest`, `position`, `velocity`: `Vec<[f32; 3]>` of equal length, volume frame, metres and m/s. No dancer geometry.
- **Export units**: PLY and glTF in metres (glTF is metres by definition); STL in millimetres (slicers read STL as mm), with the scale factor tested.
- **Pose stream v1** (2026-11-21, for single and multi-person; v0 stays valid): one UDP datagram per frame (never one per person: the engine keeps only the latest datagram), UTF-8 JSON `{"v": 1, "source", "frame", "t_capture_ns", "t_send_ns", "space", "mode": "single|multi", "detected": n, "outside": n, "people": [{"id": u32, "joints": [...]}]}`. `joints` as v0. `people` holds only people inside the tracking area, at most the max; an empty list is valid (nobody inside: no influencers). `id` is stable for a track and never reused within a sensing session. `detected` = people seen this frame after cross-camera matching, `outside` = how many of them were rejected by the area. The engine accepts v0 (one person, id 0) and v1; any other `v` is refused as today.
- **Tracking area** (sensing implements, the app draws): the convex hull, on the floor, of the marks in `sensing/marks.json` with y = 0, in the room frame, grown by `--area-margin` metres (default 0). A person's floor point is the mean (x, z) of the two ankles when both are present, else the pelvis (x, z). Enter: floor point inside the area. Leave: floor point more than 0.10 m outside, or the track lost for more than 1.0 s. Single mode: the earliest-entered person still inside is the one sent; when they leave, the next earliest-entered inside takes over.
- **Sensing launch flags** (added): `--people single|multi` (default single) and `--max-people N` (1 to 4, default 4, ignored in single). The app passes them at Start; changing them restarts the source with a visible notice.
- **Engine with several people**: influencers from every person in the packet. Multi mode requires `Free`; `Locked` is refused with a visible reason (same pattern as camera space). Set center and the first-pose auto-align need exactly one person in the packet, else they refuse with the reason. Takes store the people; the take format version is bumped and every older take still loads (the stored `Packet` is bincode, so the old layout needs a legacy path).
- **Engine layout**: Cargo workspace `engine/` (members `crates/*`, toolchain 1.98.1). `crates/sbf-core` (volume, lattice, sim, pose input, placement, recording, timeline), `crates/sbf-export` (PLY, glTF, STL), later `crates/sbf-app` (window and UI). Each worker owns only its crate; the coordinator resolves `engine/Cargo.lock` at merge.

### Tasks

- [todo] S1 two-camera sensing (`sensing/`, `tests/sensing/`, `tests/manual/two-camera.md`): spec `docs/specs/s1-two-camera-sensing.md`. Code merged 2026-11-20 (9631e43): 17 synthetic tests rerun green by the coordinator; the Swift capture helper builds on the Mac and lists the built-in camera, the iPhone (Continuity) and virtual cameras by name and uniqueID (deprecated `devices(for:)` API, works on macOS 27.2.1). Stays [todo] until the user runs the manual protocol. Worker deviations: red run was a collection error; the UDP end-to-end and bone-analysis tests were written after their code; `tests/sensing/README.md` is thinner than Section 5 asks. Pipe capture: AVFoundation drops late frames while the pipe is full, so a frame can be about one period old when read; latency is measured from arrival in Python and excludes that.
- [done] E1 engine core (`engine/crates/sbf-core`): spec `docs/specs/e1-engine-core.md`. Merged 2026-11-20 (b0aeeb4): 8 integration tests rerun green by the coordinator (300 % quota). Budgets: 10-minute take at 10 cm 149 MiB, seek 76 ms (budget 200 MB / 250 ms); at 5 cm 1.08 GiB, seek 321 ms, live step 8.0 ms. Keyframe every 60 steps (1 s); sparse threshold exactly zero for bit-identical seeks; dot cap 2,000,000. Deviations: UDP receiver written before its test. Open for E2: camera-space input keeps the source's vertical axis (MediaPipe world y points down), so a monocular camera-space stream would need a flip in the source or the app; the two-camera stream is room space and unaffected. Loading a 5 cm take buffers it fully in memory.
- [done] X1 export (`engine/crates/sbf-export`): spec `docs/specs/x1-export.md`. First delivery e597963: 8 tests rerun green; the closed surface was cubical (stepped) with a 30 % sphere-volume tolerance, so a follow-up (dispatch `ctx_ac27913001c7`) asks for a smooth, watertight default (marching tetrahedra or surface nets), blocky kept as an option, and a 5 % bound. Follow-up e45759f: smooth tetrahedral surface by default, blocky kept, grid cell size reported; 10 tests rerun green; smooth sphere volume error <= 5 % at 5 cm; independent coordinator STL check (directed-edge manifold, orientation, mm) passes. Merged 2026-11-20 with Cargo.lock resolved; workspace suite 18 passed (8 core + 10 export). Smooth STL 5 cm full volume: 820 ms, 35.6 MB.
- [todo] Cross-vendor review of S1, E1, X1 (Claude Opus 5.5 high, since Codex writes them). Coordinator (Opus 5.5) spot-reviewed at merge: S1 core and runtime read in full, E1 placement and take-corruption tests, X1 output checked independently. A full line-by-line review is still open.
- [done] E2 app (`engine/crates/sbf-app`): window, volume and dancer settings, Free/Locked, record, timeline with jog/shuttle, export dialog, Mac launcher. Spec `docs/specs/e2-app.md` (2026-11-20, after E1 and X1 merged). Merged 2026-11-20 (ec0bbf1, 7091ec8, 18bc887) after two follow-ups (release-mode fps, a two-step-per-frame cap with a behind-real-time indicator, first-run launcher preparation, real-panel screenshots; then a displaced-only export bug and plain labels). Coordinator-verified: workspace 28 passed; launcher tests; release fps on studio 59 (10 cm) and 55 (5 cm) at 300 % quota; screenshot mode on the Mac (Metal) renders the panels and Locked pins the dancer. Not verified: interactive use and fps on the Mac, live cameras. Launcher waits for the source's first `fps_a=` line (sensing has no explicit start line). Deviations: launcher tests written after the launcher; screenshot mode uses 20 cm; no floor-click initial position and no file dialog (path field and recent list).
- [done] E3 bottom transport bar, in-app camera control and trackpad navigation: spec `docs/specs/e3-transport-bar.md` (user decisions 2026-11-20: input, record and takes, timeline and export in one bottom bar with REC/PLAY/PAUSE/STOP; cameras chosen, started and calibrated in the app; the 3D view must zoom and rotate, including on the MacBook trackpad). Merged 2026-11-20 (4330800): workspace 42 passed, launcher stubs pass, rerun by the coordinator; screenshot mode renders on the Mac (Metal); the Mac sensing venv and Swift helper prepared over SSH and the camera list works. Not verified: trackpad gestures and live cameras (user). Deviations: some supervisor tests written after their code; libc =0.2.191 added for process-group signals.
- [done] E3 fix: 3D view ignored mouse and trackpad (egui CentralPanel consumed the events before the view handlers); calibrate-needed message; camera preset 1280x720. Sent to the E3 worker 2026-11-20. Merged 2026-11-20 (a7d2f73): Shift-gated trackpad included; workspace 47 passed; Swift helper compiles on the Mac. Flaky test found by the coordinator: `sensing_e3::missing_marks_can_be_copied_once` failed 1 of 6 runs with `called Result::unwrap() on an Err value: "Text file busy (os error 26)"` (stub script exec race with parallel tests); fix assigned with E4.
- [done] E4 in-app calibration screen and Set center from the dancer: spec `docs/specs/e4-calibration-ui-and-center.md`; dispatch after the E3 fix merges (same files). Merged 2026-11-20 (4579baa, ba7853d): workspace 63 passed and sensing pytest 24 passed, rerun by the coordinator; flaky stub race fixed (20 consecutive passes by the worker). Manual protocol moved to `tests/manual/calibration-ui.md`. Deviations: protocol written during implementation; some follow-on tests after their code; Settings also stores `center_set_at_utc`. Not verified: cameras, Swift preview, trackpad (user).
- [done] E5 storage location: takes, exports and settings in `~/Documents/SpaceBodyFlow/` (user approved 2026-11-20), folder settable in the app, an Open-in-Finder button, the old root-level take moved there. Merged 2026-11-21 (a2f0947): workspace 69 passed, rerun by the coordinator. Config at `~/Library/Application Support/SpaceBodyFlow/config.json`, `SBF_DATA_DIR` overrides. Old takes are imported by the user with the Import old takes button (copy, never move). Not verified: Finder buttons on the Mac.
- [done] E6 playback, recording and export fixes from the user's first Mac trial (2026-11-21): spec `docs/specs/e6-playback-export-fixes.md`. Causes reproduced by the coordinator on studio with the user's take: (1) `Timeline::new` does not restore keyframe 0 (open shows the rest grid, play simulates from it, the first scrub jumps to the real state); (2) REC keeps the Persist clutter from live as frame 0; (3) the export destination field keeps the previous file name, so another format reuses the old extension or fails with "File exists"; (4) STL surface with displaced-only fails "degenerate triangle at output precision"; (5) PLY and glTF are points only and show nothing in Quick Look. Merged 2026-11-21 (eaf0a98, 7192b88): workspace 78 passed, 1 ignored (local-take oracle), rerun by the coordinator. Coordinator's independent probe on the user's take: right after open 11,588 displaced dots (= seek 0), play 1 s = seek 60; all 10 Cubes/STL combinations export; own STL check (exact f32 positions) 0 unmatched directed edges and 0 zero-area triangles on 6 files; PLY has faces, glb mode 4 (triangles). Fix details: Timeline::new restores keyframe 0; Engine::start_recording calls reset_dots; smooth STL crossings clamped to [0.01, 0.99] of an edge; blocky STL on integer grid vertices; ExportDestination separates typed override from the written path. Deviations: destination and cube red tests were compile failures (no API on main). Not verified: Finder / Quick Look preview and the UI on the Mac (user). Observation: on the user's take, Persist with sensitivity 18 pushed dots outside the 3 m volume (y down to -1.35 m, up to 3.8 m in x/z); the volume does not contain dots.
- [done] E7 fluid shape exports: spec `docs/specs/e7-fluid-export.md` (A fluid form at one time, then B motion trail over a range; Preview shape in the view). Sent as a follow-up to the E6 worker (same worktree, merged main first). Merged 2026-11-21 (bf8b4f3, 68884c7, 888e42c; merge b2d429b) after one follow-up (swept volume took pre-In static clutter; flow tubes were beaded at 1.55 M triangles). Coordinator-verified: workspace 99 passed, 4 ignored; the ignored oracle, bench and cancel tests pass in release with the user's take; own STL check (exact f32 positions) on fluid, swept and flow STLs: 0 unmatched directed edges, 0 zero-area triangles; swept bbox now covers only the range's motion (x 394..2990 mm); flow tubes 337,472 triangles for 300 paths; screenshots inspected (fluid at 0, 0.65, 1; swept; flow full and close-up). Fluid default: compact quartic kernel, radius 2.6 x spacing at Smoothness 0.65, 0.25-spacing cell. Flow tubes: 16-sided rings along Catmull-Rom with parallel-transport frames and capped ends. Release fps 10 cm on studio 59.7-59.9 with preview off and on. Not verified: Mac fps with preview, Quick Look, slicer (user). Deviations: some red tests were compile failures (new APIs); one early red log overwritten before saving.
- [done] S2 sensing: tracking area and multi-person (`sensing/`, `tests/sensing/`, `tests/manual/multi-person.md`): spec `docs/specs/s2-area-and-multi-person.md`. Merged 2026-11-22 (bd8cd0a, 4602eba, 1e39721; merge b5f0156) after two follow-ups. Coordinator-verified: tests/sensing 57 passed on merged main; own stress test with the worker's helpers: 4-person matching 30/30 at 3 px noise and 20/30 at 5 px (failures are refusals; zero wrong pairs at every level), crossing at 7 cm keeps ids 10/10 at 3 px; a lone dancer's parabolic jumps of 0.3, 0.5, 0.8 m stay two-camera matched every frame with one id. Follow-up 1: the fixed 6 px epipolar threshold dropped people at realistic noise; now 8 + 1.5 * hypot(min(RMS_A,5), min(RMS_B,5)) px with `--match-threshold-px` override and log diagnostics. Follow-up 2: an ankle-height guard rejected unambiguous pairs in jumps; now floor plausibility and track predictions only break ties between competing candidates. Detection uses num_poses 3 (single) or max+2 (multi). Deviations: e2e, detector, CLI and some fallback tests were written after the code. Not verified: cameras, Mac fps with several people (`tests/manual/multi-person.md`, user).
- [done] E8 engine and app: pose stream v1, several dancers, Single/Multi control, area drawn in the view, multi-dancer synthetic source: spec `docs/specs/e8-multi-person-engine-app.md`. Merge before S2; the integration check is the synthetic v1 sender against the app. Merged 2026-11-22 (b32cb65, cf2e302; merge 9a13224). Coordinator-verified: workspace 113 passed, 5 ignored on merged main; all 80 v1 packets from S2's 4-person synthetic run parse in E8's core (0 refused); app flags `--people`/`--max-people` reach `main.py` through `run-mac.sh`; screenshots inspected. Coordinator found the 4-dancer slowdown (sim 35 ms, 25 fps) was the 32-capsule u32 mask, which also meant capsules 32+ were never evaluated (dancers 3 and 4 pushed nothing); the coordinator fixed it (cf2e302, red `capsule 33 of 60 pushed no dot`, golden digests for 1 to 32 capsules recorded on unmodified b32cb65 and matched bit for bit, brute-force oracle) because the worker's follow-up was never delivered and Codex had 8 % weekly quota left. Release 10 cm on studio: 1 dancer 59.9 fps, 4 dancers 59.9 fps (sim about 2.7 ms). Deviations: the coordinator's own fix had no cross-vendor review; E8's first red runs were compile failures and some adversarial tests came after the code. Not verified: Mac fps and live cameras (user).
- [todo] User tries the app on the Mac: `./engine/run-app-mac.sh` (synthetic dancer), judge look, controls, fps at 10 and 5 cm, record, timeline, export into Blender or a slicer.
- [todo] User runs `tests/manual/two-camera.md` on the Mac with taped marks and two cameras; results recorded here.

## Handoff Log

Entries from 2026-11-16 to 2026-11-20: `docs/plan-archive/2026-11.md`.

### 2026-11-21 00:22 CET -- Claude Code (coordinator, user-driven session)
- State: After the user's first trials: E3 (bottom transport bar, in-app cameras), its fix (view gestures via egui, Shift-gated trackpad), E4 (calibration screen, Set center, persisted centre) and E5 (data folder) are merged and built on the Mac; workspace 69 Rust tests and 24 sensing tests green on the coordinator's reruns. All follow-ups went to one Codex worker (E3's), worktree `sbf-e3-transport` (branches e3-fix-view-input, e4-calibration-center, e5-storage merged).
- Decisions: Trackpad navigation needs Shift (user). Data in `~/Documents/SpaceBodyFlow/` (user). Calibration and marks stay in the repo checkout under `sensing/`.
- Next steps: The user's Mac trial of calibration, Set center, trackpad and Finder buttons; then the two-camera protocol (`tests/manual/two-camera.md`, `tests/manual/calibration-ui.md`). Open: single-camera quick-test mode (offered, user has not answered); full cross-vendor review; release and remove the worker and worktree when the user's trial needs no follow-up.

### 2026-11-21 14:50 CET -- Claude Code (coordinator, user-driven session)
- State: User told that E5 is live on the Mac. User declined the single-camera quick-test mode (decision recorded). PLAN.md passed 30 KB: the finished spike sections and the 2026-11-16/17 handoff entries moved verbatim to `docs/plan-archive/2026-11.md` (line check: 0 lines lost); the pose stream v0 contract and the open spike item stay here.
- Next steps: Wait for the user's Mac trial (calibration screen, Set center, Shift trackpad, Finder buttons, fps), then `tests/manual/two-camera.md` and `tests/manual/calibration-ui.md`; full cross-vendor review; release the E3 worker and remove its worktree when no follow-up is expected.
- Open questions: None from the user.

### 2026-11-21 15:43 CET -- Claude Code (coordinator, user-driven session)
- State: E6 merged and verified (see its task note); pushed to origin and the Mac. Worker dispatch `ctx_90567d72d238` (Codex gpt-6-sol high, worktree `~/orca/workspaces/spacebodyflow/sbf-e6-fixes`) kept open for follow-ups from the user's next trial. The user's take copy for oracle use is at `~/.local/share/spacebodyflow-oracle/` (not in git).
- Decisions: REC resets dots (user). PLY/glTF default to Cubes because the user previews in Quick Look (coordinator, from the user's answer).
- Next steps: User re-tries playback and export on the Mac (Quick Look). Ask whether dots should be contained in the volume (they leave it in Persist at high sensitivity). Then the earlier trial items and `tests/manual/two-camera.md`.
- Open questions: Should the volume walls and floor stop dots (clamp or bounce at the boundary)?

### 2026-11-21 17:23 CET -- Claude Code (coordinator, user-driven session)
- State: E7 A (bf8b4f3) and B (68884c7) delivered on `HsienYu/sbf-e6-fixes`. Coordinator rerun: workspace 97 passed, 4 ignored; the 4 ignored (oracle, bench, cancel) pass in release with the user's take; own STL check on fluid, swept and flow STLs: 0 unmatched directed edges, 0 zero-area triangles. Not merged: follow-up `ctx_f3916cbff001` (swept volume included dots displaced before In that stayed still; flow-line tubes render beaded and cost 1.55 M triangles for 300 paths).
- Decisions: User asked about GPUI; told it would need a fork (wgpui) or a CVPixelBuffer path to embed the wgpu view; user does not want a change ("只是問問 不用改沒關係"). UI stays egui 0.37.
- Next steps: On the follow-up's report, rerun the suite and the oracle, check the swept bbox shrinks to the range's motion and the new tube screenshots, then merge, push, build on the Mac and tell the user.
- Open questions: Dots leaving the volume (stop or bounce at walls and floor) is still unanswered by the user. File size at default fluid settings on cluttered takes (about 1.35 M triangles, 68 MB STL) may need a decimation option; ask after the user tries it.

### 2026-11-21 17:43 CET -- Claude Code (coordinator, user-driven session)
- State: E7 merged and verified (see its task note); pushed to origin and the Mac; Mac release build next. Worker `ctx_f3916cbff001` settled; worktree `sbf-e6-fixes` kept for follow-ups from the user's trial.
- Next steps: User tries fluid and trail exports on the Mac (Preview shape, Set In/Out, Quick Look, slicer). Remove the worktree and release the worker when no follow-up is expected.
- Open questions: Dots leaving the volume (stop or bounce at walls and floor); file size at default fluid settings on cluttered takes (1.35 M triangles, 68 MB STL) may need decimation.

### 2026-11-21 22:00 CET -- Claude Code (coordinator, user-driven session)
- State: User is testing E6 and E7 on the Mac. On the user's instruction ("可以把用不到的工作樹都清掉刪掉") the coordinator released worker `ctx_f3916cbff001` and removed the worktrees `sbf-e3-transport` and `sbf-e6-fixes` with their branches; branches `e4-calibration-center`, `e3-fix-view-input`, `HsienYu/sbf-e3-transport` deleted with `git branch -d`. All five were merged into main first; both worktrees were clean (only an ignored E5 test stub folder). Only the main checkout remains. The user's take copy stays at `~/.local/share/spacebodyflow-oracle/` for future oracle checks (not in git).
- Next steps: Wait for the user's trial feedback; new work in a new worktree from main.
- Open questions: Dots leaving the volume (stop or bounce at walls and floor); fluid file size and decimation.

### 2026-11-22 00:17 CET -- Claude Code (coordinator, user-driven session)
- State: S2 and E8 merged on main (b5f0156) and verified (task notes); next: push, Mac build and Mac screenshot check, then tell the user. Codex weekly quota was at 8 % (2026-11-21 23:52 CET); the E8 follow-up dispatch `ctx_dbc745e189e8` never started (Orca `turn_start_unobserved`, input box empty, the Codex thread switched to gpt-6-luna medium at 22:52:57 UTC after E8 finished on gpt-6-sol high) and was stopped; the coordinator did that fix itself in worktree `../spacebodyflow-e8-mask`.
- Decisions: Before the next Codex dispatch, check its remaining weekly quota; with little left, prefer the 22.4 fallbacks or a coordinator fix for small, well-specified changes.
- Next steps: User runs `tests/manual/multi-person.md` and `tests/manual/calibration-ui.md` on the Mac (two cameras, taped area matching the performance area, two to four people). Remove worktrees `sbf-e8-multi`, `sbf-s2-multi`, `../spacebodyflow-e8-mask` after the user's trial needs no follow-up (ask first, the user approved removal of unused worktrees on 2026-11-21).
- Open questions: Dots leaving the volume; fluid file size; whether the taped area should be enlarged to the 3 x 3 m volume (explained to the user).
