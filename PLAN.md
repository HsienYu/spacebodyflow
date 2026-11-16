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
- [todo] Spike (Section 6/7, time-boxed): pose latency/fps on the Mac with the real camera; point-cloud sim at target resolution at 60 fps on studio and the Mac.
- [todo] Write the first manual protocol in `tests/manual/` before implementing hardware-facing code.

## Handoff Log

### 2026-11-16 23:36 CET -- Claude Code (CTO seat)
- State: Empty scaffold (README, PLAN, tests/README, .gitignore) on studio, GitHub and the Mac.
- Decisions: GitHub private as source of truth plus direct push to the Mac checkout (`updateInstead`), because non-interactive `git fetch` on the Mac fails (keychain HTTPS credentials); the user chose this.
- Next steps: Ask the user for the goal, hardware and stack; then choose a test framework and write the first manual protocol.
