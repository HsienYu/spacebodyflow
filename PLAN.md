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

### Lattice model (for lattice-bench)

- Volume W x H x D metres (default 6 x 6 x 6), regular grid spacing s (settable). Each dot has rest position, position, velocity.
- Influencer: capsule (two endpoints, radius) with endpoint velocities. A dot inside an influencer's reach is pushed along the influencer's local velocity, scaled by `sensitivity`.
- Mode bounce: spring to rest position (stiffness) plus damping; `restitution` sets how much it overshoots. Mode persist: no spring; damping brings the dot to rest where it was pushed.
- Fixed timestep; same inputs must give the same output on the same machine.

### Findings: lattice-bench (2026-11-17, coordinator-verified)

600 steps per spacing, 6 x 6 x 6 m, synthetic 15-capsule dancer, bounce mode defaults. Cells are mean/p95 ms per step. Studio ran under a 200% CPU quota (2 cores, thermal limit), so its CPU rayon column understates the machine; the Mac ran unthrottled (14 cores).

| Spacing | Dots | Snapshot | Mac CPU rayon | Mac GPU compute | Mac render | Studio CPU rayon | Studio GPU compute | Studio render |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20 cm | 29,791 | 1.4 MiB | 0.15/0.22 | 0.34/0.53 | 0.42/0.51 | 0.28/0.31 | 0.07/0.07 | 0.06/0.07 |
| 10 cm | 226,981 | 10.4 MiB | 0.34/0.45 | 0.31/0.39 | 0.70/0.79 | 1.45/1.60 | 0.10/0.11 | 0.16/0.19 |
| 7.5 cm | 531,441 | 24.3 MiB | 0.54/0.64 | 0.39/0.49 | 1.14/1.24 | 2.89/3.10 | 0.17/0.25 | 0.32/0.38 |
| 5 cm | 1,771,561 | 81.1 MiB | 1.29/1.50 | 1.09/1.30 | 2.88/3.47 | 8.10/8.67 | 0.93/1.00 | 0.91/1.00 |

Full tables: `experiments/lattice-bench/results/` (`uglycat-rog-z13-1794870809.*`, `mac-m3max-1794871108.*`). Adapters: AMD Radeon 8060S (RADV, Vulkan); Apple M3 Max (Metal).

Reading:
- Every spacing down to 5 cm fits a 60 fps frame (16.7 ms) on both hosts with large headroom for the sim step; the ceiling will come from rendering quality and per-frame CPU-to-GPU upload, not the sim. Full-state readback at 5 cm costs 4.3/7.0 ms (Mac) and 7.4/8.0 ms (studio), a proxy for that transfer.
- On the M3 Max the CPU (rayon) step is as fast as the GPU step. Proposed: the authoritative sim runs on the CPU (deterministic, bit-identical rayon vs single-thread is tested), the GPU only renders. CPU vs GPU max position difference after 600 steps was at most 2.4e-7 m on both backends, so a GPU sim would also be acceptable if ever needed.
- Keyframe storage is the real constraint: a full state is 48 bytes per dot (81 MiB at 5 cm). One keyframe per second for 10 minutes would be about 48 GiB at 5 cm and 6.1 GiB at 10 cm. The engine needs sparse keyframes (only dots away from rest or moving, position and velocity only) and/or keyframes every 5-10 s with re-simulation (600 steps at 5 cm is about 0.8 s on the Mac).
- Caveats: default parameters move dots at most about 4 cm, so sensitivity needs tuning for a visible effect; the render benchmark draws plain points with an orthographic projection, lighter than a real renderer; the influence mask assumes the 6 m volume; the Mac result file was named `host-*` because the hostname lookup reads `$HOSTNAME`/`/etc/hostname` only (renamed by the coordinator).

### Findings: pose-spike, early (2026-11-17, user on the Mac)

- OpenCV camera indices on macOS are not stable: in one session index 0 was the iPhone (Continuity Camera) and 1 the OBS virtual camera; minutes later index 0 was the MacBook Pro camera. The order also differs from AVFoundation's discovery order (FaceTime HD first there). The engine must select cameras by AVFoundation name or uniqueID, never by index; the Apple Vision source already selects by name.
- The first frames after opening the MacBook camera are almost black while auto-exposure settles; calibration now uses a live view (bea13d0).
- A guessed `--fov 60` made the camera-pose fit fail (> 5 px) and aborted the run. The FOV is now estimated from the floor marks (Zhang's homography constraints), `--fov` is only the fallback, and a poor fit warns instead of aborting (a2aa62d, 9 calibration tests). The engine should do the same, or calibrate intrinsics once per camera.
- First MediaPipe measurement (2026-11-17 00:38 CET, MacBook Pro built-in camera, 1920x1080, dim room at night, `--skip-calibration`, run `mediapipe-20261116T233851Z`, 843 frames over 51 s): pose rate 15.95 fps FAIL (budget >= 25); processing latency median 17.4 ms, p95 18.2 ms PASS; tracking loss 3.6 % PASS (the misses are in the first seconds while the user stepped into view). Frame timing shows the camera is the bottleneck, not MediaPipe: capture interval median 65.4 ms, of which processing is 17.4 ms and about 48 ms is waiting for the next camera frame, i.e. the camera delivered about 15 fps, typical of auto-exposure lengthening frames in low light. At 17 ms per frame the pipeline would keep up with 30 fps or more if the camera delivers it. Static jitter could not be judged: `summarize` computes it only in room space, MediaPipe world landmarks are hip-centred (pelvis jitter is zero by construction), and the first 10 s included stepping into frame.
- Next checks: rerun in a brighter room (or lock the camera to 30 fps through AVFoundation) to confirm the camera, not the pipeline, limits fps; then Apple Vision for comparison; room-position accuracy needs taped marks.

### Tasks

- [done] lattice-bench: CPU (rayon) and GPU (wgpu compute) sim plus instanced dot rendering; timings at spacings 20, 10, 7.5 and 5 cm on studio and the M3 Max (findings above; tests 8 passed, rerun by coordinator).
- [done] pose-spike tooling: MediaPipe and Apple Vision 3D sources sending pose stream v0, floor calibration (reusable normalized points), receiver with summarize; receiver 7 and calibration 6 tests rerun by coordinator; Swift builds on the Mac; Mac venv, model hash and receiver pre-installed. Note: apple-vision stamps t_capture_ns at frame arrival, not the camera presentation time, so its processing latency excludes capture-pipeline delay.
- [done] Execute `tests/manual/pose-latency.md` on the Mac -- superseded 2026-11-20 by the two-camera protocol (monocular is no longer the stage-1 path); not executed beyond the first MediaPipe measurement above.
- [done] lattice-viewer tooling (user approved 2026-11-17): windowed prototype, synthetic or live MediaPipe pose (port 9601), bounce/persist, sliders incl. rest-dot opacity and dot size, spacing switch, screenshot mode. Coordinator verified: 6 tests rerun, screenshots inspected on studio (Vulkan) and the Mac (Metal; 10 cm sim 0.48 ms, 5 cm sim 1.40 ms, 5 cm CPU render submit 8.3 ms), launcher fixed for macOS bash 3.2.
- [done] User tries lattice-viewer on the Mac and judges look and defaults: usable (2026-11-20); 5 cm interactive fps not reported.
- [done] User decision 2026-11-20: two cameras, taped floor marks. Original item: multi-camera sensing (2-3 RGB cameras, per-camera 2D pose, calibration with a ChArUco board, time alignment, triangulation to room space, sent as pose stream v0) as the stage-1 sensing path instead of monocular. Open questions to the user: camera models on hand (built-in, iPhone, OBSBOT; OBSBOT auto-tracking and zoom must be off), tripods or mounts, printing an A3+ ChArUco board, USB ports, and the performance lighting (bright, stage lights, or dark; dark favours IR-capable cameras or OAK-D Pro). RGB-D was discussed and not preferred for a 6 m volume on the Mac.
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
- [todo] User tries the app on the Mac: `./engine/run-app-mac.sh` (synthetic dancer), judge look, controls, fps at 10 and 5 cm, record, timeline, export into Blender or a slicer.
- [todo] User runs `tests/manual/two-camera.md` on the Mac with taped marks and two cameras; results recorded here.

## Handoff Log

### 2026-11-16 23:36 CET -- Claude Code (CTO seat)
- State: Empty scaffold (README, PLAN, tests/README, .gitignore) on studio, GitHub and the Mac.
- Decisions: GitHub private as source of truth plus direct push to the Mac checkout (`updateInstead`), because non-interactive `git fetch` on the Mac fails (keychain HTTPS credentials); the user chose this.
- Next steps: Ask the user for the goal, hardware and stack; then choose a test framework and write the first manual protocol.

### 2026-11-17 00:07 CET -- Claude Code (CTO seat, coordinator)
- State: Spike phase started. Two Orca Codex workers (run `run_ef6250e033ca`): lattice-bench (`ctx_671487b7f295`, worktree `~/orca/workspaces/spacebodyflow/spacebodyflow-lattice-bench`) and pose-spike (`ctx_8d5912945fe9`, worktree `~/orca/workspaces/spacebodyflow/spacebodyflow-pose-spike`), both gpt-6-sol medium, both from main 994fab2. Rust 1.98.1 installed on the Mac (rustup also self-updated).
- Decisions: Codex for both (general clear-spec work, Codex weekly 64% used, reset 2026-11-19 17:13 CET). Pose stream v0 and the lattice model were fixed in this plan before dispatch so both spikes share them.
- Next steps: On each worker_done, verify (rerun tests in the worktree, review diff), run lattice-bench on the Mac over SSH, build the Swift and Rust parts on the Mac, then hand `run-mac.sh` to the user for the camera protocol.
- Open questions: Whether Apple Vision 3D body pose is usable at 25+ fps on the M3 Max is unknown until the user runs it.

### 2026-11-17 00:43 CET -- Claude Code (CTO seat, coordinator)
- State: lattice-bench and pose-spike verified and merged; first MediaPipe measurement recorded (camera-limited 16 fps in a dim room). lattice-viewer dispatched to Codex gpt-6-sol medium (Orca `ctx_34f390a0656d`, worktree `~/orca/workspaces/spacebodyflow/spacebodyflow-lattice-viewer`, from 76c2924).
- Decisions: The viewer listens for pose stream v0 on port 9601 so it does not clash with the pose-spike receiver on 9600; it reuses the lattice-bench lib by path dependency rather than copying the sim; a screenshot mode lets the coordinator verify rendering without a display.
- Next steps: On worker_done, rerun tests, inspect the screenshots, build and run on the Mac, hand the user the run commands.
- Open questions: Default sensitivity and the camera-space anchor for MediaPipe's hip-centred landmarks will need the user's eye.

### 2026-11-17 01:23 CET -- Claude Code (CTO seat, coordinator)
- State: lattice-viewer is on the Mac and working (57 fps at 10 cm in the user's run); two coordinator fixes after the user's tries: launcher under macOS bash 3.2, and egui panel text (default_fonts feature, regression test). User has not yet reported preferred density/parameters, 5 cm fps or live-pose alignment.
- Decisions: Recommended multi-camera RGB (2-3 cameras, triangulation) over monocular and over RGB-D for this project (6 m volume, Mac, one dancer, live); suggested IR-capable cameras if the performance is dark. The user is thinking it over (no decision).
- Next steps: When the user decides, write the multi-camera spike spec (calibration tool, per-camera 2D pose, time alignment, triangulation, accuracy/jitter/bone-length/latency measurements) and dispatch it. Spike worktrees under ~/orca/workspaces/spacebodyflow/ (lattice-bench, pose-spike, lattice-viewer) are merged and can be removed once no follow-up is expected.
- Open questions: Camera hardware, mounts, calibration board, performance lighting (see the pending decision above).

### 2026-11-20 20:37 CET -- Claude Code (coordinator, user-driven session)
- State: Coordination handed over from the CTO seat (cto-a9); the user now drives the project from this session. No work since 2026-11-17 01:30 CET. Two commits landed after the previous entry: cea1255 (Mac launchers: dead-code warning silenced, cargo builds quietly, pip reinstalls only when the SHA-256 of requirements.txt changes) and 5e8d782 (`run-viewer-mac.sh --live` waits up to 20 s for MediaPipe's "Streaming pose from ..." line, logs to `runs/viewer-live-*.log`, and on failure prints the log tail and how to pick another camera instead of opening a viewer with no pose). The user's one `--live` try failed silently (the reason for 5e8d782); there is no record that the user has run either launcher since. main is at 5e8d782 on studio, origin and mac.
- Decisions: None new. Open `[todo]` items are unchanged: pose-latency protocol on the Mac, the user's lattice-viewer trial (synthetic, then `--live`, fps at 5 cm), the multi-camera decision, then the density / CPU-vs-GPU / pose-path findings.
- Next steps: Wait for the user's lattice-viewer and pose-latency results and the multi-camera decision; on a yes, write and dispatch the multi-camera spike spec (Codex first, cross-vendor review). The three merged spike worktrees under `~/orca/workspaces/spacebodyflow/` (local branches spike/lattice-bench, spike/lattice-viewer, spike/pose-2, plus spike/pose and the remote HsienYu/* worker branches) can be removed after the user confirms no follow-up needs them. The spike register in `experiments/README.md` still lists all three as `active`, and pose-spike's branch there is `spike/pose` while the worktree is on `spike/pose-2`; settle both when the findings close.
- Open questions: Camera hardware, mounts, ChArUco board printing, USB ports and performance lighting (user). WiFi CSI vs mmWave for the later stage is still undecided.

### 2026-11-20 20:50 CET -- Claude Code (coordinator, user-driven session)
- State: The user judged lattice-viewer usable and decided the build phase (Decisions 2026-11-20): two cameras chosen by name, taped floor marks, volume and initial-position settings, an unlockable dancer, recording and timeline, STL export in two forms. Build-phase contracts written into this plan; three specs in `docs/specs/` (S1 two-camera sensing, E1 engine core, X1 export); empty Cargo workspace `engine/` created (members `crates/*`, toolchain 1.98.1). Housekeeping with the user's approval: the three settled spike workers released (`worker-release`, transcripts archived), their worktrees removed with `orca worktree rm --delete-branch` after checking the five conditions (merged, clean, only build caches and two synthetic runs ignored, no process left, not used by the coordinator), and the merged local branches spike/pose, HsienYu/spacebodyflow-lattice-bench and HsienYu/spacebodyflow-lattice-viewer deleted with `git branch -d`. `tests/manual/pose-latency.md` superseded by the two-camera protocol.
- Decisions: Export split from the engine core into its own crate and worker, because the watertight STL surface is the part most likely to absorb a single worker's time and it only needs the Snapshot contract. One UDP default (9600) for every source and the engine. One-camera joints in the fused stream: ray at the last triangulated distance for up to 0.5 s, conf halved. E2 (app/UI) spec waits for the E1 and X1 APIs.
- Next steps: Dispatch S1, E1, X1 to Codex gpt-6-sol one at a time (new worktree each, wait for `input_accepted` between starts), then a background `check --wait`. On each worker_done: rerun the suite in the worktree, review the diff, merge, resolve `engine/Cargo.lock`, cross-vendor review (Claude Opus 5.5 high).
- Open questions: None for the user right now; the two-camera protocol needs the user, two cameras and tape once S1 lands.

### 2026-11-20 20:51 CET -- Claude Code (coordinator, user-driven session)
- State: Dispatched in Orca run `run_8ae34db301f1`, all Codex gpt-6-sol, each in a new worktree from main db8098e, started one at a time and each receipt `ready`: S1 `ctx_c522c7137017` (medium, `~/orca/workspaces/spacebodyflow/sbf-s1-sensing`), E1 `ctx_4ce69dab3a9d` (high, `sbf-e1-core`), X1 `ctx_43887c7210e9` (medium, `sbf-x1-export`). Sent E1 and X1 a correction: CPUQuota=300% and CARGO_BUILD_JOBS=4, because three workers share the host. Corrected the previous entry's heading time (written as an estimate; `date` said 20:50).
- Decisions: E1 at effort high instead of the table's medium (deviation, 22.4): it designs the on-disk take format and the bit-identical replay, where a wrong choice is costly later.
- Next steps: On each worker_done, verify in its worktree and merge; then the cross-vendor reviews and the E2 spec.

### 2026-11-20 21:15 CET -- Claude Code (coordinator, user-driven session)
- State: S1, E1, X1 (with its smooth-surface follow-up `ctx_ac27913001c7`) verified and merged; workspace suite 18 passed; their worker terminals released. E2 dispatched: `ctx_234ab11d82f2`, Codex gpt-6-sol high, worktree `~/orca/workspaces/spacebodyflow/sbf-e2-app` from 73a0be4, run `run_8ae34db301f1`.
- Decisions: E2 at effort high (deviation from the table's medium): multi-file UI with threading and a launcher that coordinates two processes. The merged worktrees `sbf-s1-sensing`, `sbf-e1-core`, `sbf-x1-export` are kept until E2 lands in case a fix goes back to the same worker; remove them then under reference 22.2 (S1's gitignored `tests/sensing/results/` holds the worker's pytest output; the coordinator's rerun is the evidence of record).
- Next steps: On E2's worker_done: rerun the workspace suite, inspect the screenshots, build and run the screenshot mode on the Mac, merge, then hand the user `engine/run-app-mac.sh`. A full cross-vendor review of S1, E1, X1, E2 is still open.
- Open questions: The user's two-camera run (tape, two cameras) is needed to judge accuracy and fps.

### 2026-11-20 21:45 CET -- Claude Code (coordinator, user-driven session)
- State: E2 merged (see its task note); every build-phase code task is merged and the user is told the app is ready to try. Worker dispatches in run `run_8ae34db301f1` all settled.
- Decisions: Fixes went back to the same E2 worker twice rather than being patched by the coordinator. Correction recorded: in a message to the user the coordinator once said it had rerun E2's 25 tests before it had; it corrected this to the user and reran (26, then 28 passed).
- Next steps: The user's Mac trial and two-camera protocol; then a full cross-vendor review; then findings (density ceiling, CPU vs GPU sim, pose path) and the spike register (promote lattice-bench, pose-spike, lattice-viewer as superseded by the engine). Remove the merged worktrees sbf-s1-sensing, sbf-e1-core, sbf-x1-export, sbf-e2-app under reference 22.2.
- Open questions: Whether 5 cm is wanted live (55 fps on studio; the Mac is unmeasured).

### 2026-11-20 22:37 CET -- Claude Code (coordinator, user-driven session)
- State: E3 merged and on the Mac (f9b1fed); app prebuilt in the Mac checkout; sensing prepared there. The user's Mac checkout has untracked `settings.json` and `takes/` at the repository root from trying the E2 build (E2's launcher did not change directory; E3's launcher runs the app from `engine/`, so new files go to `engine/takes`, which is gitignored). Left untouched; the user decides whether to keep or move them.
- Next steps: The user's trial of E3 on the Mac (bottom bar, trackpad, cameras). Remove worktree `sbf-e3-transport` once no follow-up is expected. Full cross-vendor review still open.

### 2026-11-21 00:22 CET -- Claude Code (coordinator, user-driven session)
- State: After the user's first trials: E3 (bottom transport bar, in-app cameras), its fix (view gestures via egui, Shift-gated trackpad), E4 (calibration screen, Set center, persisted centre) and E5 (data folder) are merged and built on the Mac; workspace 69 Rust tests and 24 sensing tests green on the coordinator's reruns. All follow-ups went to one Codex worker (E3's), worktree `sbf-e3-transport` (branches e3-fix-view-input, e4-calibration-center, e5-storage merged).
- Decisions: Trackpad navigation needs Shift (user). Data in `~/Documents/SpaceBodyFlow/` (user). Calibration and marks stay in the repo checkout under `sensing/`.
- Next steps: The user's Mac trial of calibration, Set center, trackpad and Finder buttons; then the two-camera protocol (`tests/manual/two-camera.md`, `tests/manual/calibration-ui.md`). Open: single-camera quick-test mode (offered, user has not answered); full cross-vendor review; release and remove the worker and worktree when the user's trial needs no follow-up.
