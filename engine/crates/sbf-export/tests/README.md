# Export tests

Run from `engine/` with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test -p sbf-export`.

`exports.rs` checks Snapshot validation, selection, PLY and GLB parsing, closed cube meshes in metres, unchanged Points bytes for a fixed fixture, cube and both smooth and blocky surface STL geometry, analytic sphere volume and radial accuracy, near-iso-vertex output precision, cell-size coarsening, empty results, and a 5 cm full-volume export. The test constructs synthetic data in memory; generated output uses temporary directories under the system temporary directory and is removed by the test. Numeric tolerances cover f32 coordinates and the surface grid's voxel approximation. No real dancer or personal data is used.

`fluid_e7.rs` covers E7 implicit fluid extraction with single-dot analytic volume, smoothness merging, small-island removal, exact directed-edge closure, written STL precision, smooth shared normals, deterministic bytes, metre/millimetre scale, and hostile option values. Fixtures are small synthetic snapshots constructed in memory.

`trail_e7.rs` covers capped Catmull-Rom flow paths converted into closed tubes with circular rings, written STL directed-edge closure, PLY/glb metre coordinates, STL millimetre scaling, hostile geometry options, cancellation during building, and stationary samples that previously produced zero-area triangles. `fluid_e7.rs` also bounds the triangle count of one curved tube with a stationary stretch and checks closure and deterministic written bytes. Fixtures are small sampled paths constructed in memory.
