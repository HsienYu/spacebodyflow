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

## Tasks

- [done] Create repo on studio, private GitHub remote, and the Mac test checkout with push-to-checkout sync.
- [done] Goal captured (Requirements above).
- [todo] Decide hardware (camera), performance Mac, and stack with the user.
- [todo] Spike (Section 6/7, time-boxed): pose latency/fps on the Mac with the real camera; point-cloud sim at target resolution at 60 fps on studio and the Mac.
- [todo] Write the first manual protocol in `tests/manual/` before implementing hardware-facing code.

## Handoff Log

### 2026-11-16 23:36 CET -- Claude Code (CTO seat)
- State: Empty scaffold (README, PLAN, tests/README, .gitignore) on studio, GitHub and the Mac.
- Decisions: GitHub private as source of truth plus direct push to the Mac checkout (`updateInstead`), because non-interactive `git fetch` on the Mac fails (keychain HTTPS credentials); the user chose this.
- Next steps: Ask the user for the goal, hardware and stack; then choose a test framework and write the first manual protocol.
