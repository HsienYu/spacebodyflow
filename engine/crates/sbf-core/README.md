# sbf-core

The engine owns a deterministic CPU lattice in the volume frame: origin at a floor corner, x and z on the floor, y up, metres. The fixed step is 1/60 second. `Settings` defaults to a 6 x 6 x 6 m volume with 0.10 m spacing, Free placement, and a one second keyframe interval. Validation caps the lattice at 2,000,000 dots, allowing the 1,771,561 dot 5 cm grid.

## API for the app

- `Settings::validate`, `to_json`, `from_json`: versioned settings and dot count.
- `Engine::new`, `set_settings`, `step_with_pose`, `step_from_receiver`, `step_synthetic_count`, `align`: live stepping and placement. Synthetic count is 1 to 4.
- `Engine::reset_dots`, `start_recording`, `stop_recording`: clear dot motion and capture a `Take`. Recording starts with a clean frame zero.
- `Take::save`, `load`, `duration_seconds`: versioned compressed binary format with magic, counts and CRC32.
- `Timeline::new`, `seek_step`, `seek_seconds`, `jog`, `set_speed`, `play`, `pause`, `advance`: frame-accurate transport. Opening restores frame zero immediately, including older takes with a displaced initial frame.
- `Lattice::rest`, `positions`, `velocities`: read-only slices in stable x-fastest order. `Engine` and `Timeline` expose `lattice`, `influencers`, `colored_influencers` and per-ID `dancer_positions` for rendering. Export still uses the lattice only.
- `pose::parse_packet`, `PoseTracker`, `UdpPoseReceiver`, `synthetic_people`: pose stream v0/v1 parsing, placement, nonblocking latest-pose receiver and synthetic source. V0 maps to person ID 0. V1 carries up to eight people. A datagram above 65,507 bytes is refused before JSON allocation.

The default radius is 0.16 m; a `Capsule` can carry a different radius for each bone. Bounce applies a spring to rest and damping adjusted by restitution. Persist omits the spring. Both use capsule endpoint velocities as the target flow. The engine records each applied packet at its simulation step, the capsules and simulation parameters used at every step, and keyframes. The initial keyframe is full; later keyframes store only dots whose position differs from rest or whose velocity is nonzero. The sparse threshold is exactly zero to preserve bit-identical seek results.

## Build and test

From `engine/`, run `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-core`. The benchmark example is `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo run --release -p sbf-core --example measure -- 0.1` (or `0.05`). Test and measurement logs are in `results/`. This crate has no camera or renderer; the application supplies pose stream v0 datagrams or uses `step_synthetic`.

The take format is binary and versioned, not intended for manual editing. Version 3 stores all people and coloured capsule identities for every step. Versions 1 and 2 load through legacy packet and step layouts; the v2 fixture in `tests/fixtures/` was written by the pre-E8 engine on `main`. `Take::load` checks the magic, version, CRC, declared lengths, lattice dot count, step count and keyframe structure before exposing it. It stores the same settings values as the JSON representation. The CPU host for the measurements was the AMD Ryzen AI MAX+ 395 studio Linux machine under a 300% CPU quota with four build jobs.
