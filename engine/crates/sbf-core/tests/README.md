# sbf-core tests

Run from `engine/` with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-core`.

`core.rs` covers the E1 engine contract, E4 persisted room-to-volume offsets, and E6 clean recording and immediate frame-zero restore: settings, lattice and simulation, pose input and placement, recording, timeline, old-settings JSON and version-one take compatibility, and file integrity. Fixtures are constructed in tests so each case is reproducible. Tests at trust boundaries include malformed datagrams and corrupted take bytes. The suite expects exact state equality for replay and single-thread versus rayon simulation.

`multi_e8.rs` covers pose stream v1, empty and multiple people, duplicate IDs, oversized datagrams, non-finite values, placement guards, bounded tracker state, and take v3 round-trip. `fixtures/main-v2-one-person.sbf` is a three-step room-pose take written by the unmodified pre-E8 engine at commit `8c68c26`. Before editing the engine, a temporary `e8_legacy_fixture` Cargo example created a 0.2 m volume at 0.1 m spacing, started recording, sent three v0 room packets with pelvis x = 0.11, 0.12 and 0.13 m and a neck, then called `Take::save`; the example was removed after generation. Its legacy decode and exact seek/play equality are checked in `multi_e8.rs`.
