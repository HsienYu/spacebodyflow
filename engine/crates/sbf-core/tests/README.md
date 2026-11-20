# sbf-core tests

Run from `engine/` with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-core`.

`core.rs` covers the E1 engine contract: settings, lattice and simulation, pose input and placement, recording, timeline, and file integrity. Fixtures are constructed in tests so each case is reproducible. Tests at trust boundaries include malformed datagrams and corrupted take bytes. The suite expects exact state equality for replay and single-thread versus rayon simulation.
