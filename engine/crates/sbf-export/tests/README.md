# Export tests

Run from `engine/` with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-export`.

`exports.rs` checks Snapshot validation, selection, PLY and GLB parsing, closed cube meshes in metres, unchanged Points bytes for a fixed fixture, cube and both smooth and blocky surface STL geometry, analytic sphere volume and radial accuracy, near-iso-vertex output precision, cell-size coarsening, empty results, and a 5 cm full-volume export. The test constructs synthetic data in memory; generated output uses temporary directories under the system temporary directory and is removed by the test. Numeric tolerances cover f32 coordinates and the surface grid's voxel approximation. No real dancer or personal data is used.
