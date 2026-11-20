# X1 smooth surface follow-up

Outcome: smooth default completed; previous cubical extraction remains as `SurfaceStyle::Blocky`.

## Public API change for E2

- `SurfaceStyle::{Smooth, Blocky}`; `SurfaceOptions { radius_m, iso_level, style }` defaults to `Smooth`.
- `ExportCounts.grid_cell_size_m: Option<f32>` reports the actual scalar-grid step for either surface style and is `None` for PLY, GLB and cube STL.
- `export_stl_surface` keeps its signature; smooth output uses a padded scalar field, six consistent tetrahedra per cell and edge interpolation. The effective radius is `radius_m * (1 - iso_level)`.

## TDD and verification

The first new compile-red run is saved in `smooth-red.txt`; it had no runner summary. The first new runner-red summary from `smooth-red-runner.txt` was:

```text
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.32s
```

The final full crate summary from `cargo-test.txt` was:

```text
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.65s
```

All builds and tests ran with `CPUQuota=300%` and `CARGO_BUILD_JOBS=4` on studio. The smooth 5 cm sphere test uses one dot, a 0.5 m field radius and iso 0.25, so the exact level set is a 0.375 m sphere; it requires at most 5% relative volume error and 1.5 mm radial error. The blocky test retains a 30% bound for a 5 cm sampled 0.4 m sphere dilated by 0.1 m; that bound includes the discrete source lattice. Tests verify watertight edge incidence, positive signed volume and the grid-cell coarsening steps for both styles. The independent Python 3 standard-library parser checked the committed 1,742,484-byte smooth sample: 34,848 triangles, no non-manifold edges, no degenerate triangles, no reversed normals, positive signed volume. Its output is in `independent-surface-check.txt`.

## Smooth release benchmarks

The full 16-row CSV is `benchmarks.csv`; these are its smooth STL rows. Timing includes file generation and buffered flush, excluding synthetic snapshot construction.

| Spacing | Selection | Dots | Triangles | Time | File size |
|---|---|---:|---:|---:|---:|
| 10 cm | all | 226,981 | 183,024 | 118 ms | 9,151,284 bytes |
| 10 cm | displaced region | 2,109 | 161,400 | 40 ms | 8,070,084 bytes |
| 5 cm | all | 1,771,561 | 711,504 | 820 ms | 35,575,284 bytes |
| 5 cm | displaced region | 17,077 | 154,392 | 52 ms | 7,719,684 bytes |

## Deviations and limitations

The sample uses a smaller 0.3 m synthetic region than the 0.8 m benchmark region so its artifact stays below 3 MB. Smooth features with effective radius below half a grid cell return the no-triangles error because they are below grid resolution. Coarsening can hide finer surface detail; the actual cell size is returned for the UI. No external pinned mesh library was needed; the independent check uses Python's standard library.

## Full failure output

### New compile-red run

```text
Running as unit: run-p2067435-i10502493.scope; invocation ID: 4dbbd0599e2342baa5072af2c9725ccf
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
error[E0432]: unresolved import `sbf_export::SurfaceStyle`
 --> crates/sbf-export/tests/exports.rs:2:55
  |
2 |     CubeOptions, Selection, Snapshot, SurfaceOptions, SurfaceStyle, export_glb, export_ply, export_stl_cubes,
  |                                                       ^^^^^^^^^^^^ no `SurfaceStyle` in the root

error[E0560]: struct `SurfaceOptions` has no field named `style`
   --> crates/sbf-export/tests/exports.rs:214:17
    |
214 |                 style: SurfaceStyle::Smooth,
    |                 ^^^^^ `SurfaceOptions` does not have this field
    |
    = note: all struct fields are already assigned

error[E0560]: struct `SurfaceOptions` has no field named `style`
   --> crates/sbf-export/tests/exports.rs:261:13
    |
261 |             style: SurfaceStyle::Blocky,
    |             ^^^^^ `SurfaceOptions` does not have this field
    |
    = note: all struct fields are already assigned

error[E0560]: struct `SurfaceOptions` has no field named `style`
   --> crates/sbf-export/tests/exports.rs:283:13
    |
283 |             style: SurfaceStyle::Smooth,
    |             ^^^^^ `SurfaceOptions` does not have this field
    |
    = note: all struct fields are already assigned

error[E0609]: no field `grid_cell_size_m` on type `ExportCounts`
   --> crates/sbf-export/tests/exports.rs:307:23
    |
307 |     assert_eq!(counts.grid_cell_size_m, Some(0.0125));
    |                       ^^^^^^^^^^^^^^^^ unknown field
    |
    = note: available fields are: `dots`, `vertices`, `triangles`

error[E0560]: struct `SurfaceOptions` has no field named `style`
   --> crates/sbf-export/tests/exports.rs:320:30
    |
320 |             SurfaceOptions { style: SurfaceStyle::Blocky, ..SurfaceOptions::default() },
    |                              ^^^^^ `SurfaceOptions` does not have this field
    |
    = note: available fields are: `radius_m`, `iso_level`

error[E0609]: no field `grid_cell_size_m` on type `ExportCounts`
   --> crates/sbf-export/tests/exports.rs:323:25
    |
323 |         assert!((counts.grid_cell_size_m.unwrap() - expected).abs() < 1e-6);
    |                         ^^^^^^^^^^^^^^^^ unknown field
    |
    = note: available fields are: `dots`, `vertices`, `triangles`

Some errors have detailed explanations: E0432, E0560, E0609.
For more information about an error, try `rustc --explain E0432`.
error: could not compile `sbf-export` (test "exports") due to 7 previous errors
```

### New runner-red run

```text
Running as unit: run-p2069734-i10478594.scope; invocation ID: 86e3ddb6711144b5a112dd8017c6c5ea
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-x1-export/engine/crates/sbf-export)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.52s
     Running tests/exports.rs (target/debug/deps/exports-7519aa0e24787c64)

running 1 test
test smooth_default_sphere_has_analytic_volume_and_boundary_closure ... FAILED

failures:

---- smooth_default_sphere_has_analytic_volume_and_boundary_closure stdout ----

thread 'smooth_default_sphere_has_analytic_volume_and_boundary_closure' (2069937) panicked at crates/sbf-export/tests/exports.rs:314:5:
smooth sphere radial error 10.427938155584627 mm
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    smooth_default_sphere_has_analytic_volume_and_boundary_closure

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.32s

error: test failed, to rerun pass `-p sbf-export --test exports`
```

### Intermediate full-suite edge-case failure

```text
---- no_surface_for_too_small_effective_radius stdout ----

thread 'no_surface_for_too_small_effective_radius' (2081846) panicked at crates/sbf-export/tests/exports.rs:287:6:
called `Result::unwrap_err()` on an `Ok` value: ExportCounts { dots: 1, vertices: 72, triangles: 24, grid_cell_size_m: Some(0.025) }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    no_surface_for_too_small_effective_radius

test result: FAILED. 9 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 77.71s

error: test failed, to rerun pass `-p sbf-export --test exports`
```
