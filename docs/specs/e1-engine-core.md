# E1: Engine core (`sbf-core`)

Workflow: full TDD (global rules Section 5): for every behaviour, write the test, run it and see it fail, then implement. This is the first production code of the engine; spike code is ported by copy under tests, never by path dependency.

## Context

spacebodyflow tracks one dancer and turns the body into forces on a regular 3D dot lattice. Read `PLAN.md` in full first: Requirements, Decisions (2026-11-17, 2026-11-20), "Shared contract: pose stream v0", "Lattice model", the lattice-bench findings (timings and the keyframe-storage reading), and "Build phase" > "Contracts". The contracts are binding; if one is unworkable, stop and ask the coordinator instead of changing it.

Reference code (read, copy what you need under tests, never import or edit): `experiments/lattice-bench/src/lib.rs` (lattice, capsules, bounce/persist step, rayon, spatial masks, synthetic `dancer(t)`), `experiments/lattice-viewer/src/pose.rs` and `sim.rs` (pose v0 parsing, bones, camera-space anchor).

## Target

A library crate `engine/crates/sbf-core` in the existing workspace `engine/` (members `crates/*`, toolchain 1.98.1; add the crate, do not change the workspace file except if the build requires it, and say so). No window, GPU or UI code: that is a later task (E2) that will build on your public API, so keep the API small, documented and stable.

1. **Settings.** Volume size W x H x D metres (default 6 x 6 x 6), spacing (default 0.10 m), dancer initial position (x, z in the volume frame, default the centre), placement mode (`Free` default, `Locked`), sim mode (bounce, persist) and parameters (sensitivity, stiffness, damping, restitution, influence radius per bone or a default), pose listen address (default `127.0.0.1:9600`), keyframe interval. Versioned JSON save and load. Validation with clear errors: non-positive or non-finite sizes and spacing, initial position outside the volume, a dot count above a stated cap (choose it from the bench numbers; 6 m at 5 cm is 1,771,561 dots and must be allowed).
2. **Lattice and sim.** Regular lattice filling the volume (volume frame per the contract). Capsule influencers with endpoint velocities push dots; bounce and persist as in "Lattice model". Fixed timestep (state it; 60 Hz unless you justify otherwise). Deterministic: the same inputs give bit-identical state, single-thread and rayon.
3. **Pose input.** Parse pose stream v0 datagrams; refuse wrong version, malformed JSON, non-finite numbers and unknown `space` with counted, logged reasons, never a panic. Build bone capsules from the joints present (COCO-17 union plus pelvis, neck, head; derive pelvis and neck from hips and shoulders when absent), with endpoint velocities from consecutive frames using `t_capture_ns` (handle gaps, repeats and out-of-order frames). A UDP receiver on a background thread delivering the latest pose to the sim without blocking it. A synthetic dancer source (port `dancer(t)`) for runs without a camera.
4. **Placement** exactly per the PLAN contract: `Free` with `room_to_volume` from Align (on demand, and automatically on the first pose after connecting), `Locked` with the pelvis pinned to the initial position, `camera` space only `Locked` with a reason the UI can show. Make the dancer's volume position observable for the UI.
5. **Recording.** Record and stop produce a Take: settings, every pose input as applied to the sim (with the sim step index at which it was applied, so replay is exact), the influencers per step or enough to rebuild them, and sparse keyframes (only dots away from rest or moving beyond a stated epsilon, position and velocity; a full keyframe at the start). Changing volume or spacing while recording is refused. Versioned on-disk format with a header; save and load; refuse a truncated file, a wrong magic or version, and inconsistent counts with clear errors (adversarial tests: truncate, flip bytes, lie about the dot count).
6. **Timeline.** Over a Take: duration, seek to any time (re-simulate from the nearest keyframe), jog (one step forward or back), shuttle (signed speed, at least -8x to +8x including slow motion; reverse by seeking), play and pause clamped at the ends. Seek must give bit-identical state to the state recorded live at that step (test this on a synthetic take with bounce and persist). Expose the influencers (bone capsules with velocities) at the current time so later visualisations can show how limbs move through and push the cloud.
7. **Access for export and rendering.** Read-only slices of rest positions, positions and velocities at the current live or timeline state, plus volume size and spacing, so the app can fill the `Snapshot` defined in `sbf-export` (a separate crate written in parallel; do not depend on it).

## Budgets (measure and report; state the machine and the CPU quota)

- 10-minute synthetic take (synthetic dancer, bounce mode, 10 cm): file size <= 200 MB; seek to a random time <= 250 ms on studio under `CPUQuota=600%`; report the same at 5 cm without a budget. Pick the default keyframe interval from these numbers and justify it.
- Live step at 10 cm and 5 cm on studio (compare with lattice-bench: 1.45 and 8.10 ms at 200 % quota).

## Constraints

- Ownership: only `engine/crates/sbf-core/**` and, if unavoidable, `engine/Cargo.toml` / `engine/Cargo.lock`. Do not edit `PLAN.md`, `experiments/**`, `sensing/**`, `docs/**`, or another crate. A parallel worker creates `engine/crates/sbf-export`; expect a `Cargo.lock` merge, which the coordinator resolves.
- Exact version pins (`=x.y.z`) for every dependency, as the spikes do.
- Every cargo build, test and bench runs under `systemd-run --user --scope -p CPUQuota=600% cargo ...` (the studio host powers off near 85 C).
- Tests live in `engine/crates/sbf-core/tests/` (Rust convention) with `engine/crates/sbf-core/tests/README.md` covering how to run, what each suite covers and its link to the items above.
- English only. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (put all of this in your report)

- The first red run's summary line, then the final `cargo test` summary for the crate; complete output saved to `engine/crates/sbf-core/results/cargo-test.txt`; every failure quoted in full.
- The budget measurements above, raw output saved under `engine/crates/sbf-core/results/`.
- The public API in a short list (types and main functions) for the E2 spec.
- Deviations from this spec, from the contracts, or from TDD, stated honestly.
