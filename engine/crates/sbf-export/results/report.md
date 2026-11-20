# Historical initial X1 report

This records the first worker dispatch. The current smooth-default implementation and verification are in `smooth-followup.md`.

# X1 export worker report

Outcome: implementation complete, tested and benchmarked under `CPUQuota=300%` with `CARGO_BUILD_JOBS=4` on studio.

## API for E2

- `Snapshot { volume_size_m, spacing_m, rest, position, velocity }` and `Snapshot::validate()`.
- `Selection::All` or `Selection::Displaced { threshold_m: Option<f32> }`; default threshold is 0.1 spacing.
- `export_ply(&Snapshot, Selection, &mut impl Write) -> Result<ExportCounts, ExportError>`.
- `export_glb(&Snapshot, Selection, &mut impl Write) -> Result<ExportCounts, ExportError>`.
- `export_stl_cubes(&Snapshot, Selection, CubeOptions, &mut impl Write) -> Result<ExportCounts, ExportError>`; default edge is 0.25 spacing.
- `export_stl_surface(&Snapshot, Selection, SurfaceOptions, &mut impl Write) -> Result<ExportCounts, ExportError>`; default radius is 1.5 spacing and iso level is zero.
- `ExportCounts { dots, vertices, triangles }`; `ExportError` implements `Display` and `std::error::Error`.

GLB maps volume X/Y/Z directly to glTF X/Y/Z in metres, Y up. `COLOR_0` is grayscale displacement normalized to the largest selected displacement. STL uses millimetres.

## Verification

The initial red run failed during compilation, before the test runner emitted a summary line. Its complete output is in `first-red.txt` and is quoted below. Final crate summary from `cargo-test.txt`:

```text
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 20.81s
```

`cargo-test.txt` also shows passing library and doc test harnesses (0 tests each). Format tests write files in the system temporary directory and parse them back. The 5 cm adversarial test exports 1,771,561 dots through every format to a sink. `benchmarks.csv` gives 16 time and size measurements for both densities, all dots and a synthetic displaced region; the command was release-mode under the 300% quota. The largest output was the 5 cm all-dot cube STL: 1,062,936,684 bytes in 664 ms. Sample `sample-surface.stl` was parsed by an independent Python 3 standard-library script; `independent-surface-check.txt` records 53,020 triangles, zero edges without exactly two triangles, zero degenerate triangles, zero normals opposed to winding, and positive signed volume.

## Deviations and limits

- Surface extraction uses faces of a thresholded scalar grid, not marching cubes. The method is a cubical isosurface with diagonal-contact closure; it satisfies the tested watertightness and orientation invariants but has a stepped look. Grid resolution coarsens for large selections to bound memory.
- The initial red run has no test summary line because unresolved imports stopped compilation. The compile failure was observed before implementation. Subsequent failing runs exposed test expectation errors and a real surface topology problem; all are quoted below.
- The eight behaviours were written as one test suite before implementation; they were not each run red separately. The sphere test's synthetic lattice was refined from 10 cm to 5 cm after the initial implementation runs so its analytic-volume tolerance measured the exporter rather than a coarse source shape.
- OBJ was optional and was not implemented.

## Complete failure output

### First red run

```text
Running as unit: run-p1988193-i10405180.scope; invocation ID: 3882dbe2dd694c55a1366169c5a4c1ba
    Updating crates.io index
     Locking 11 packages to latest Rust 1.98.1 compatible versions
      Adding serde_json v1.0.145 (available: v1.0.154)
   Compiling serde_core v1.0.229
   Compiling serde_json v1.0.145
   Compiling itoa v1.0.19
   Compiling ryu v1.0.23
   Compiling memchr v2.8.3
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
error[E0432]: unresolved imports `sbf_export::Snapshot`, `sbf_export::Selection`, `sbf_export::CubeOptions`, `sbf_export::SurfaceOptions`, `sbf_export::export_ply`, `sbf_export::export_glb`, `sbf_export::export_stl_cubes`, `sbf_export::export_stl_surface`
 --> crates/sbf-export/tests/exports.rs:1:18
  |
1 | use sbf_export::{Snapshot, Selection, CubeOptions, SurfaceOptions, export_ply, export_glb, export_stl_cubes, export_stl_surface};
  |                  ^^^^^^^^  ^^^^^^^^^  ^^^^^^^^^^^  ^^^^^^^^^^^^^^  ^^^^^^^^^^  ^^^^^^^^^^  ^^^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^ no `export_stl_surface` in the root
  |                  |         |          |            |               |           |           |
  |                  |         |          |            |               |           |           no `export_stl_cubes` in the root
  |                  |         |          |            |               |           no `export_glb` in the root
  |                  |         |          |            |               no `export_ply` in the root
  |                  |         |          |            no `SurfaceOptions` in the root
  |                  |         |          no `CubeOptions` in the root
  |                  |         no `Selection` in the root
  |                  no `Snapshot` in the root

warning: unused import: `std::io::Cursor`
 --> crates/sbf-export/tests/exports.rs:3:5
  |
3 | use std::io::Cursor;
  |     ^^^^^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

For more information about this error, try `rustc --explain E0432`.
warning: `sbf-export` (test "exports") generated 1 warning
error: could not compile `sbf-export` (test "exports") due to 1 previous error; 1 warning emitted
```

### First implementation run

```text
Running as unit: run-p1992526-i10372722.scope; invocation ID: 5f865808d16243cc99a0513188e09028
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
warning: unused import: `std::io::Cursor`
 --> crates/sbf-export/tests/exports.rs:3:5
  |
3 | use std::io::Cursor;
  |     ^^^^^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sbf-export` (test "exports") generated 1 warning (run `cargo fix --test "exports" -p sbf-export` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.52s
     Running tests/exports.rs (target/debug/deps/exports-7519aa0e24787c64)

running 8 tests
test no_surface_for_too_small_effective_radius ... ok
test ply_binary_round_trip ... ok
test glb_header_chunks_and_accessors ... FAILED
test stl_cubes_are_mm_and_twelve_triangles_each ... FAILED
test surface_single_dot_radius_and_boundary ... ok
test validation_and_empty_selection ... ok
test surface_sphere_volume_is_reasonable ... FAILED
test large_snapshot_streams_without_unbounded_geometry ... ok

failures:

---- glb_header_chunks_and_accessors stdout ----

thread 'glb_header_chunks_and_accessors' (1992794) panicked at crates/sbf-export/tests/exports.rs:73:5:
assertion `left == right` failed
  left: Array [Number(0), Number(0), Number(0)]
 right: Array [Number(0.0), Number(0.0), Number(0.0)]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- stl_cubes_are_mm_and_twelve_triangles_each stdout ----

thread 'stl_cubes_are_mm_and_twelve_triangles_each' (1992798) panicked at crates/sbf-export/tests/exports.rs:97:5:
assertion failed: tris.iter().flatten().flat_map(|p|
            p.iter()).any(|v| (*v - 1200.0).abs() < 0.001)

---- surface_sphere_volume_is_reasonable stdout ----

thread 'surface_sphere_volume_is_reasonable' (1992800) panicked at crates/sbf-export/tests/exports.rs:118:5:
non-manifold edges: 16


failures:
    glb_header_chunks_and_accessors
    stl_cubes_are_mm_and_twelve_triangles_each
    surface_sphere_volume_is_reasonable

test result: FAILED. 5 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.60s

error: test failed, to rerun pass `-p sbf-export --test exports`
```

### Second implementation run

```text
Running as unit: run-p2001837-i10377345.scope; invocation ID: 03615f4abc6a4e9881e5e64e0839f77b
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.41s
     Running tests/exports.rs (target/debug/deps/exports-7519aa0e24787c64)

running 8 tests
test glb_header_chunks_and_accessors ... ok
test no_surface_for_too_small_effective_radius ... ok
test ply_binary_round_trip ... ok
test stl_cubes_are_mm_and_twelve_triangles_each ... ok
test surface_single_dot_radius_and_boundary ... ok
test validation_and_empty_selection ... ok
test surface_sphere_volume_is_reasonable ... FAILED
test large_snapshot_streams_without_unbounded_geometry ... ok

failures:

---- surface_sphere_volume_is_reasonable stdout ----

thread 'surface_sphere_volume_is_reasonable' (2002054) panicked at crates/sbf-export/tests/exports.rs:156:5:
sphere volume relative error 0.3198511662194349
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    surface_sphere_volume_is_reasonable

test result: FAILED. 7 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.93s

error: test failed, to rerun pass `-p sbf-export --test exports`
```

### Third implementation run

```text
Running as unit: run-p2003421-i10457146.scope; invocation ID: aa340692e0e04c2b9a715105455fe034
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.17s
     Running tests/exports.rs (target/debug/deps/exports-7519aa0e24787c64)

running 8 tests
test no_surface_for_too_small_effective_radius ... ok
test glb_header_chunks_and_accessors ... ok
test ply_binary_round_trip ... ok
test stl_cubes_are_mm_and_twelve_triangles_each ... ok
test surface_single_dot_radius_and_boundary ... ok
test validation_and_empty_selection ... ok
test surface_sphere_volume_is_reasonable ... FAILED
test large_snapshot_streams_without_unbounded_geometry ... ok

failures:

---- surface_sphere_volume_is_reasonable stdout ----

thread 'surface_sphere_volume_is_reasonable' (2003629) panicked at crates/sbf-export/tests/exports.rs:156:5:
sphere volume relative error 0.30460246143187636
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    surface_sphere_volume_is_reasonable

test result: FAILED. 7 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.83s

error: test failed, to rerun pass `-p sbf-export --test exports`
```
