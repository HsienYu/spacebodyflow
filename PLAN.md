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
- [todo] Execute `tests/manual/pose-latency.md` on the Mac (user, at the Mac).
- [done] lattice-viewer tooling (user approved 2026-11-17): windowed prototype, synthetic or live MediaPipe pose (port 9601), bounce/persist, sliders incl. rest-dot opacity and dot size, spacing switch, screenshot mode. Coordinator verified: 6 tests rerun, screenshots inspected on studio (Vulkan) and the Mac (Metal; 10 cm sim 0.48 ms, 5 cm sim 1.40 ms, 5 cm CPU render submit 8.3 ms), launcher fixed for macOS bash 3.2.
- [todo] User tries lattice-viewer on the Mac (synthetic, then --live) and judges look, defaults and interactive fps, especially at 5 cm.
- [todo] User decision pending: multi-camera sensing (2-3 RGB cameras, per-camera 2D pose, calibration with a ChArUco board, time alignment, triangulation to room space, sent as pose stream v0) as the stage-1 sensing path instead of monocular. Open questions to the user: camera models on hand (built-in, iPhone, OBSBOT; OBSBOT auto-tracking and zoom must be off), tripods or mounts, printing an A3+ ChArUco board, USB ports, and the performance lighting (bright, stage lights, or dark; dark favours IR-capable cameras or OAK-D Pro). RGB-D was discussed and not preferred for a 6 m volume on the Mac.
- [todo] Findings and decisions: density ceiling, CPU vs GPU authoritative sim, pose path.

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
