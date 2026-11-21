# sbf-core tests

Run from `engine/` with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-core`.

`core.rs` covers the E1 engine contract, E4 persisted room-to-volume offsets, and E6 clean recording and immediate frame-zero restore: settings, lattice and simulation, pose input and placement, recording, timeline, old-settings JSON and version-one take compatibility, and file integrity. Fixtures are constructed in tests so each case is reproducible. Tests at trust boundaries include malformed datagrams and corrupted take bytes. The suite expects exact state equality for replay and single-thread versus rayon simulation.
