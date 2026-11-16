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

### Tasks

- [todo] lattice-bench: CPU (rayon) and GPU (wgpu compute) sim plus instanced dot rendering; timings at spacings 20, 10, 7.5 and 5 cm on studio and the M3 Max.
- [todo] pose-spike: MediaPipe and Apple Vision 3D sources sending pose stream v0, floor calibration, a receiver that logs fps/latency/jitter; Mac run scripts for the user.
- [todo] Execute `tests/manual/pose-latency.md` on the Mac (user, at the Mac).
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
