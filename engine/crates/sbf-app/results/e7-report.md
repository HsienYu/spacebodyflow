# E7 fluid exports: worker report

A still-fluid commit: `bf8b4f3`. B range and motion-trail work is the next commit on this branch. All builds and tests used `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo ...`; only release binaries were used for fps and geometry budgets. No camera or Mac verification was performed.

## Red first, then green

- A export tests `fluid_single_dot_is_closed_near_analytic_iso_sphere`, `fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands`, `fluid_formats_share_the_mesh_and_keep_units`, and `fluid_options_reject_hostile_values_before_allocation`: red `error[E0432]: unresolved import sbf_export::fluid` in `sbf-export/results/e7-a-red.txt`; green `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` in the final workspace run.

- A app tests `fluid_export_formats_write_faces_and_keep_extensions` and `preview_queue_debounces_and_discards_cancelled_results`: red `error[E0432]: unresolved import sbf_app::PreviewQueue` and `error[E0599]: no variant ... FluidStl` in `sbf-app/results/e7-a-app-red.txt`; green `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` in `e7-a-app-green-attempt.txt`.

- A normal-seam regression `fluid_ply_shares_smooth_normals_at_shared_vertices`: red `assertion left == right failed: shared vertex has a sharp normal seam` in `sbf-export/results/e7-a-smooth-normals-red.txt`; green in final workspace run.

- B app range tests `trail_range_rejects_empty_reversed_and_outside_take`, `trail_replay_matches_seek_bitwise_without_changing_playhead`, and `trail_markers_keys_and_naming_respect_focus_and_order`: red `error[E0432]: unresolved imports sbf_app::TrailRange, sbf_app::TrailMarkers, ...` in `sbf-app/results/e7-b-app-red.txt`; green in final workspace run.

- B geometry tests `flow_tubes_are_closed_capped_and_capped_in_count` and `flow_tubes_reject_hostile_options`: red `error[E0432]: unresolved import sbf_export::fluid::flow_line_mesh` in `sbf-export/results/e7-b-export-red.txt`; green `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` in the final workspace run.

- B build/cancel test `trail_builds_two_styles_and_cancel_leaves_no_partial_file`: red `error[E0432]: unresolved imports sbf_app::TrailOptions, sbf_app::TrailStyle, ...` in `sbf-app/results/e7-b-build-red.txt`; green in final workspace run. The separate midway cancellation test passed in release: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` (`e7-mid-cancel.txt`).

- B destination test `trail_destinations_follow_style_format_and_collision_rules`: red `error[E0599]: no variant ... TrailStl` in `sbf-app/results/e7-b-destination-red.txt`; green in final workspace run.

- B stationary-path regression `flow_tubes_skip_stationary_sample_segments_without_degenerate_output`: red `InvalidOption("degenerate triangle at output precision")` in `sbf-export/results/e7-b-tube-degenerate-red.txt`; green in final workspace run. The first local-take oracle run exposed the same failure (`e7-oracle-table.txt`), and the final oracle run is green.

- B selection test `flow_line_selection_respects_displaced_only_threshold`: red `assertion failed: trail_mesh(...).is_err()` in `sbf-app/results/e7-b-flow-selection-red.txt`; green in final workspace run.

- B flow-line build cancellation test `flow_tubes_observe_cancel_during_build`: red `error[E0432]: unresolved import sbf_export::fluid::flow_line_mesh_with_cancel` in `sbf-export/results/e7-b-flow-cancel-red.txt`; green in the final workspace run.

- B write-cancellation regression `cancel_writer_tests::cancelled_writer_returns_from_write_all`: red `running 1 test` followed by `exit=124` from the 12-second timeout (`sbf-app/results/e7-b-cancel-writer-red.txt`); green `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` (`e7-b-cancel-writer-green.txt`). The cause was `Write::write_all` retrying `Interrupted` indefinitely; cancellation now returns `Other`.

## Final workspace suite

Complete stdout and stderr: `sbf-app/results/e7-final-workspace-test.txt`. Aggregate: 97 passed, 0 failed, 4 ignored (78 passed, 1 ignored before E7). Final runner summary lines, verbatim:

```text
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.25s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.05s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
test result: ok. 7 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.42s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.52s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.13s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.74s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.51s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Local take output validation

The local synthetic take was read from `SBF_ORACLE_TAKE`, never added to git. A was sampled at 2.0 s; B used In 0.5 s, Out 3.5 s and a 30-step sampling interval. `seconds` includes mesh build, writing, reading, and an independent parser/directed-edge/positive-volume/zero-area check of the written f32 coordinates, so it is a conservative upper bound on export time. Complete output: `sbf-app/results/e7-final-oracle-table.txt`.


| Kind | Smoothness / style | Format | Triangles | Bytes | Seconds | Components | Closure |
|---|---|---|---:|---:|---:|---:|---|
| A | 0.00 | stl | 1812764 | 90638284 | 5.544 | 824 | ok |
| A | 0.00 | ply | 1812764 | 154085175 | 8.223 | 824 | ok |
| A | 0.00 | glb | 1812764 | 130519776 | 8.424 | 824 | ok |
| A | 0.65 | stl | 1352028 | 67601484 | 5.854 | 1 | ok |
| A | 0.65 | ply | 1352028 | 114922615 | 7.341 | 1 | ok |
| A | 0.65 | glb | 1352028 | 97346788 | 6.441 | 1 | ok |
| A | 1.00 | stl | 1152416 | 57620884 | 5.114 | 1 | ok |
| A | 1.00 | ply | 1152416 | 97955595 | 6.888 | 1 | ok |
| A | 1.00 | glb | 1152416 | 82974724 | 5.330 | 1 | ok |
| B | swept | stl | 1297040 | 64852084 | 5.365 | 1 | ok |
| B | swept | ply | 1297040 | 110248635 | 6.875 | 1 | ok |
| B | swept | glb | 1297040 | 93387652 | 5.930 | 1 | ok |
| B | flow-lines | stl | 1546080 | 77304084 | 6.070 | 300 | ok |
| B | flow-lines | ply | 1546080 | 131417035 | 8.054 | 300 | ok |
| B | flow-lines | glb | 1546080 | 111318528 | 6.942 | 300 | ok |

All 15 rows had paired directed edges, positive signed volume, and no zero-area triangle after f32 serialization. STL coordinates are millimetres; PLY and glb coordinates are metres. The fixed synthetic flow-tube test checks the 1000x scale and glb POSITION values against PLY.

## Release budgets on studio

Synthetic dancer, 6 x 6 x 6 m, default 0.65 Smoothness, 300% CPU quota. Complete release output: `sbf-app/results/e7-performance.txt`.

- `A|spacing=0.1|dots=226981|triangles=237068|mesh_seconds=0.049|simulation_seconds=0.108|estimate_error=0%`
- `A|spacing=0.05|dots=1771561|triangles=908116|mesh_seconds=0.245|simulation_seconds=0.589|estimate_error=0%`
- `B|range=10s|samples=21|triangles=520836|mesh_seconds=0.490|recording_seconds=0.493|progress=1000`

The preview displays the completed mesh triangle count, so the measured estimate error was 0%. The 10 s swept build completed in 0.490 s; this excludes recording preparation. Memory caps: 2 million swept field points, 8 million sampled flow positions, 20 million field grid nodes, and 4 million triangles; exceeding a cap returns an error. Flow paths are capped at 300 by default and at 5000 maximum.

10 cm release window fps: preview off steady 59.7 fps (`e7-final-fps-off.txt`), preview on steady 59.8 fps (`e7-final-fps-on.txt`). Both are within 5% of 59 fps. Each window was intentionally stopped with `timeout` after 9 seconds (`exit=124`), and no camera was opened. A rough 20x extrapolation of the measured CPU mesh times gives Mac planning estimates of about 1.0 s (A 10 cm), 4.9 s (A 5 cm), and 9.8 s (B 10 s); this excludes file output and is unverified. Mac Metal fps requires the coordinator/user check.

## Screenshots

All six were captured from the local take on studio Vulkan. Total PNG bytes: 2104755 (under 5 MB). Paths are relative to `sbf-app/results/screenshots-e7/`.

- `fluid-smoothness-0.png` (364931 bytes): At 2.0 s, low Smoothness separates many small fluid pieces.
- `fluid-smoothness-1.png` (303695 bytes): At 2.0 s, maximum Smoothness closes more gaps and softens the form.
- `fluid-smoothness-default.png` (313212 bytes): At 2.0 s, default 0.65 merges the displaced cloud into one smooth form with a live triangle estimate.
- `trail-flow-lines-preview.png` (386827 bytes): The selected range becomes capped, smooth path tubes; the UI reports the dropped path count.
- `trail-range.png` (426423 bytes): The playback scrub bar highlights In 0.5 s to Out 3.5 s, with green/yellow markers.
- `trail-swept-preview.png` (309667 bytes): The selected range becomes one closed swept volume.

## Deviations and limits

- Flow lines are Catmull-Rom sampled centerlines surfaced as separate smooth implicit tubes, which prevents zero-area triangles at stationary samples. The default still surface uses a compact quartic kernel, radius 2.6 times lattice spacing at Smoothness 0.65, and a 0.25-spacing field cell; the renders show one merged component at default and 824 at zero Smoothness.

- The B oracle table measures validation as well as export; the performance budget test measures mesh construction separately. No Mac, Finder, Quick Look, slicer, or camera behavior is claimed. Project-level `PLAN.md` and docs were left to the coordinator under the ownership constraint; crate test READMEs were updated.
- One early test-authoring attempt for `fluid_ply_shares_smooth_normals_at_shared_vertices` had an `E0282` missing type annotation. Its diagnostic appeared in this worker terminal, but the red log path was reused before it was saved. The subsequent behavior-level red failure and green result are preserved in `sbf-export/results/`.

## Failure output, verbatim

These are all failed saved command outputs, including intermediate fixture/timing failures. The final suite and final oracle runs above passed.

### A export red

Source: `crates/sbf-export/results/e7-a-red.txt`

```text
Running as unit: run-p485966-i13065773.scope; invocation ID: 836f83e9412f4ee3ac68bd2606f7332a
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
error[E0432]: unresolved import `sbf_export::fluid`
 --> crates/sbf-export/tests/fluid_e7.rs:2:17
  |
2 | use sbf_export::fluid::{FluidOptions, fluid_mesh, write_fluid_stl, write_fluid_ply, write_fluid_glb};
  |                 ^^^^^ could not find `fluid` in `sbf_export`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-export` (test "fluid_e7") due to 1 previous error
```

### A first implementation validation failure

Source: `crates/sbf-export/results/e7-a-green-attempt.txt`

```text
Running as unit: run-p487577-i13101558.scope; invocation ID: dc30d87aa954476f91cfa1d7debc8be7
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
warning: unused return value of `array::<impl [T; N]>::map` that must be used
  --> crates/sbf-export/src/fluid.rs:74:9
   |
74 |         [x, y, z].map(|_| 0.0); // replaced below for stable axis arithmetic
   |         ^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_must_use)]` (part of `#[warn(unused)]`) on by default
help: use `let _ = ...` to ignore the resulting value
   |
74 |         let _ = [x, y, z].map(|_| 0.0); // replaced below for stable axis arithmetic
   |         +++++++

warning: `sbf-export` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.65s
     Running tests/fluid_e7.rs (target/debug/deps/fluid_e7-5de7468279a7d04e)

running 4 tests
test fluid_formats_share_the_mesh_and_keep_units ... FAILED
test fluid_options_reject_hostile_values_before_allocation ... ok
test fluid_single_dot_is_closed_near_analytic_iso_sphere ... FAILED
test fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands ... FAILED

failures:

---- fluid_formats_share_the_mesh_and_keep_units stdout ----

thread 'fluid_formats_share_the_mesh_and_keep_units' (487783) panicked at crates/sbf-export/tests/fluid_e7.rs:63:86:
called `Result::unwrap()` on an `Err` value: InvalidOption("detail must be from 0.1 to 1 lattice spacing")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- fluid_single_dot_is_closed_near_analytic_iso_sphere stdout ----

thread 'fluid_single_dot_is_closed_near_analytic_iso_sphere' (487785) panicked at crates/sbf-export/tests/fluid_e7.rs:36:86:
called `Result::unwrap()` on an `Err` value: InvalidOption("detail must be from 0.1 to 1 lattice spacing")

---- fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands stdout ----

thread 'fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands' (487786) panicked at crates/sbf-export/tests/fluid_e7.rs:47:98:
called `Result::unwrap()` on an `Err` value: InvalidOption("detail must be from 0.1 to 1 lattice spacing")


failures:
    fluid_formats_share_the_mesh_and_keep_units
    fluid_single_dot_is_closed_near_analytic_iso_sphere
    fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands

test result: FAILED. 1 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-export --test fluid_e7`
```

### A app red

Source: `crates/sbf-app/results/e7-a-app-red.txt`

```text
Running as unit: run-p488682-i13052992.scope; invocation ID: bd1e35de806c481fa443c815f6e1476c
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::PreviewQueue`
  --> crates/sbf-app/tests/fluid_e7.rs:34:9
   |
34 |     use sbf_app::PreviewQueue;
   |         ^^^^^^^^^------------
   |                  |
   |                  no `PreviewQueue` in the root

error[E0599]: no variant, associated function, or constant named `FluidStl` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:10:28
   |
10 |     for format in [Format::FluidStl, Format::FluidPly, Format::FluidGlb] {
   |                            ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidPly` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:10:46
   |
10 |     for format in [Format::FluidStl, Format::FluidPly, Format::FluidGlb] {
   |                                              ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidGlb` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:10:64
   |
10 |     for format in [Format::FluidStl, Format::FluidPly, Format::FluidGlb] {
   |                                                                ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0609]: no field `fluid` on type `ExportOptions`
  --> crates/sbf-app/tests/fluid_e7.rs:13:17
   |
13 |         options.fluid.detail_m = Some(0.02);
   |                 ^^^^^ unknown field
   |
   = note: available fields are: `format`, `displaced_only`, `threshold_m`, `cube_edge_m`, `surface_radius_m` ... and 3 others

error[E0599]: no variant, associated function, or constant named `FluidStl` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:20:21
   |
20 |             Format::FluidStl => assert_eq!(bytes.len(), 84 + counts.triangles*50),
   |                     ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidPly` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:21:21
   |
21 |             Format::FluidPly => assert!(String::from_utf8_lossy(&bytes[..250]).contains("element face")),
   |                     ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidGlb` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:22:21
   |
22 |             Format::FluidGlb => assert_eq!(&bytes[..4], b"glTF"),
   |                     ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidStl` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:27:24
   |
27 |     assert_eq!(Format::FluidStl.extension(), "stl");
   |                        ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidPly` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:28:24
   |
28 |     assert_eq!(Format::FluidPly.extension(), "ply");
   |                        ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `FluidGlb` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/fluid_e7.rs:29:24
   |
29 |     assert_eq!(Format::FluidGlb.extension(), "glb");
   |                        ^^^^^^^^ variant, associated function, or constant not found in `Format`

Some errors have detailed explanations: E0432, E0599, E0609.
For more information about an error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "fluid_e7") due to 11 previous errors
warning: build failed, waiting for other jobs to finish...
```

### A preview timing failure

Source: `crates/sbf-app/results/e7-a-ui-green-attempt.txt`

```text
Running as unit: run-p494005-i13096865.scope; invocation ID: 845a639cc93c48d9ba0711d2e288021d
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.60s
     Running tests/fluid_e7.rs (target/debug/deps/fluid_e7-83dffaa72d693b87)

running 2 tests
test preview_queue_debounces_and_discards_cancelled_results ... FAILED
test fluid_export_formats_write_faces_and_keep_extensions ... ok

failures:

---- preview_queue_debounces_and_discards_cancelled_results stdout ----

thread 'preview_queue_debounces_and_discards_cancelled_results' (494305) panicked at crates/sbf-app/tests/fluid_e7.rs:52:5:
assertion failed: q.mesh().is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    preview_queue_debounces_and_discards_cancelled_results

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sbf-app --test fluid_e7`
```

### A normal seam red

Source: `crates/sbf-export/results/e7-a-smooth-normals-red.txt`

```text
Running as unit: run-p497333-i13079977.scope; invocation ID: 0c37eec848ed4cafaef7d099cb5222c3
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.16s
     Running tests/fluid_e7.rs (target/debug/deps/fluid_e7-5de7468279a7d04e)

running 1 test
test fluid_ply_shares_smooth_normals_at_shared_vertices ... FAILED

failures:

---- fluid_ply_shares_smooth_normals_at_shared_vertices stdout ----

thread 'fluid_ply_shares_smooth_normals_at_shared_vertices' (497484) panicked at crates/sbf-export/tests/fluid_e7.rs:107:13:
assertion `left == right` failed: shared vertex has a sharp normal seam
  left: [0, 0, 3212836864]
 right: [3212836864, 0, 0]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fluid_ply_shares_smooth_normals_at_shared_vertices

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sbf-export --test fluid_e7`
```

### B app range red

Source: `crates/sbf-app/results/e7-b-app-red.txt`

```text
Running as unit: run-p511194-i13128678.scope; invocation ID: 996b0364836c4e159aa996de4ec16f83
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on build directory
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
error[E0432]: unresolved imports `sbf_app::TrailRange`, `sbf_app::TrailMarkers`, `sbf_app::RangeAction`, `sbf_app::range_key_action`, `sbf_app::replay_sampled`, `sbf_app::trail_default_path`
 --> crates/sbf-app/tests/trail_e7.rs:1:15
  |
1 | use sbf_app::{TrailRange, TrailMarkers, RangeAction, range_key_action, replay_sampled, trail_default_path};
  |               ^^^^^^^^^^  ^^^^^^^^^^^^  ^^^^^^^^^^^  ^^^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^ no `trail_default_path` in the root
  |               |           |             |            |                 |
  |               |           |             |            |                 no `replay_sampled` in the root
  |               |           |             |            no `range_key_action` in the root
  |               |           |             no `RangeAction` in the root
  |               |           no `TrailMarkers` in the root
  |               no `TrailRange` in the root

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "trail_e7") due to 1 previous error
```

### B range fixture failure

Source: `crates/sbf-app/results/e7-b-app-green-attempt.txt`

```text
Running as unit: run-p518372-i13136820.scope; invocation ID: 74d631fc2f2c447a82a836d48690ae51
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.77s
     Running tests/trail_e7.rs (target/debug/deps/trail_e7-946cb4e5ef32166a)

running 3 tests
test trail_range_rejects_empty_reversed_and_outside_take ... ok
test trail_markers_keys_and_naming_respect_focus_and_order ... ok
test trail_replay_matches_seek_bitwise_without_changing_playhead ... FAILED

failures:

---- trail_replay_matches_seek_bitwise_without_changing_playhead stdout ----

thread 'trail_replay_matches_seek_bitwise_without_changing_playhead' (519056) panicked at crates/sbf-app/tests/trail_e7.rs:10:44:
called `Result::unwrap()` on an `Err` value: "initial position outside volume"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    trail_replay_matches_seek_bitwise_without_changing_playhead

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-app --test trail_e7`
```

### B geometry red

Source: `crates/sbf-export/results/e7-b-export-red.txt`

```text
Running as unit: run-p511195-i13097406.scope; invocation ID: 8ac178d34d2d440c8bd66981c1cfe9a4
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
error[E0432]: unresolved import `sbf_export::fluid::flow_line_mesh`
 --> crates/sbf-export/tests/trail_e7.rs:1:25
  |
1 | use sbf_export::fluid::{flow_line_mesh, write_fluid_stl, write_fluid_ply, write_fluid_glb};
  |                         ^^^^^^^^^^^^^^ no `flow_line_mesh` in `fluid`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-export` (test "trail_e7") due to 1 previous error
```

### B build/cancel red

Source: `crates/sbf-app/results/e7-b-build-red.txt`

```text
Running as unit: run-p526380-i13177053.scope; invocation ID: fb11bda6eced4c3699738cf5961f2417
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
error[E0432]: unresolved imports `sbf_app::TrailOptions`, `sbf_app::TrailStyle`, `sbf_app::trail_mesh`, `sbf_app::export_trail_to_path`
 --> crates/sbf-app/tests/trail_e7.rs:1:108
  |
1 | ...il_default_path, TrailOptions, TrailStyle, trail_mesh, export_trail_to_path};
  |                     ^^^^^^^^^^^^  ^^^^^^^^^^  ^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^^^ no `export_trail_to_path` in the root
  |                     |             |           |
  |                     |             |           no `trail_mesh` in the root
  |                     |             no `TrailStyle` in the root
  |                     no `TrailOptions` in the root
  |
help: a similar name exists in the module
  |
1 - use sbf_app::{TrailRange, TrailMarkers, RangeAction, range_key_action, replay_sampled, trail_default_path, TrailOptions, TrailStyle, trail_mesh, export_trail_to_path};
1 + use sbf_app::{TrailRange, TrailMarkers, RangeAction, range_key_action, replay_sampled, trail_default_path, FluidOptions, TrailStyle, trail_mesh, export_trail_to_path};
  |
help: a similar name exists in the module
  |
1 - use sbf_app::{TrailRange, TrailMarkers, RangeAction, range_key_action, replay_sampled, trail_default_path, TrailOptions, TrailStyle, trail_mesh, export_trail_to_path};
1 + use sbf_app::{TrailRange, TrailMarkers, RangeAction, range_key_action, replay_sampled, trail_default_path, TrailOptions, TrailStyle, trail_mesh, export_to_path};
  |

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "trail_e7") due to 1 previous error
```

### B destination red

Source: `crates/sbf-app/results/e7-b-destination-red.txt`

```text
Running as unit: run-p528728-i13124803.scope; invocation ID: 5e858f97565341e49c713344bbcbb8fc
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
error[E0599]: no variant, associated function, or constant named `TrailStl` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/trail_e7.rs:92:93
   |
92 |     let first=destination.resolve_trail(&dir,"a take",range,TrailStyle::SweptVolume,Format::TrailStl).unwrap();
   |                                                                                             ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `TrailStl` found for enum `Format` in the current scope
  --> crates/sbf-app/tests/trail_e7.rs:95:94
   |
95 |     let second=destination.resolve_trail(&dir,"a take",range,TrailStyle::SweptVolume,Format::TrailStl).unwrap();
   |                                                                                              ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `TrailStl` found for enum `Format` in the current scope
   --> crates/sbf-app/tests/trail_e7.rs:100:87
    |
100 | ...ailStyle::FlowLines,Format::TrailStl).unwrap().file_name().unwrap(),"bad.stl");
    |                                ^^^^^^^^ variant, associated function, or constant not found in `Format`

error[E0599]: no variant, associated function, or constant named `TrailGlb` found for enum `Format` in the current scope
   --> crates/sbf-app/tests/trail_e7.rs:101:84
    |
101 | ...ailStyle::FlowLines,Format::TrailGlb).unwrap().extension().is_some_and(|v|v=="glb"));
    |                                ^^^^^^^^ variant, associated function, or constant not found in `Format`

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-app` (test "trail_e7") due to 4 previous errors
warning: build failed, waiting for other jobs to finish...
```

### B stationary tube red

Source: `crates/sbf-export/results/e7-b-tube-degenerate-red.txt`

```text
Running as unit: run-p554392-i13158064.scope; invocation ID: 5b886e67edbd49669afb9cddf2eb5445
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.15s
     Running tests/trail_e7.rs (target/debug/deps/trail_e7-71d0ba0cfebaedb5)

running 1 test
test flow_tubes_skip_stationary_sample_segments_without_degenerate_output ... FAILED

failures:

---- flow_tubes_skip_stationary_sample_segments_without_degenerate_output stdout ----

thread 'flow_tubes_skip_stationary_sample_segments_without_degenerate_output' (554514) panicked at crates/sbf-export/tests/trail_e7.rs:54:45:
called `Result::unwrap()` on an `Err` value: InvalidOption("degenerate triangle at output precision")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    flow_tubes_skip_stationary_sample_segments_without_degenerate_output

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-export --test trail_e7`
```

### B flow selection red

Source: `crates/sbf-app/results/e7-b-flow-selection-red.txt`

```text
Running as unit: run-p614102-i13230811.scope; invocation ID: 8d80304f047a4918a4022cb7e88bc2a7
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.40s
     Running tests/trail_e7.rs (target/debug/deps/trail_e7-946cb4e5ef32166a)

running 1 test
test flow_line_selection_respects_displaced_only_threshold ... FAILED

failures:

---- flow_line_selection_respects_displaced_only_threshold stdout ----

thread 'flow_line_selection_respects_displaced_only_threshold' (614210) panicked at crates/sbf-app/tests/trail_e7.rs:155:5:
assertion failed: trail_mesh(&take, range, Selection::Displaced { threshold_m: Some(10.0) },
        FluidOptions::default(), options, None, &AtomicUsize::new(0)).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    flow_line_selection_respects_displaced_only_threshold

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 2.15s

error: test failed, to rerun pass `-p sbf-app --test trail_e7`
```

### B first oracle failure

Source: `crates/sbf-app/results/e7-oracle-table.txt`

```text
Running as unit: run-p552485-i13121248.scope; invocation ID: 684f5f272b494775bf819245a7c16600
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
    Finished `release` profile [optimized] target(s) in 4.52s
     Running tests/oracle_e7.rs (target/release/deps/oracle_e7-28a11cf7f3820217)

running 1 test
kind|smoothness/style|format|triangles|bytes|seconds|components|closed
A|0.00|stl|1812764|90638284|5.488|824|ok
A|0.00|ply|1812764|154085175|7.575|824|ok
A|0.00|glb|1812764|130519776|6.638|824|ok
A|0.65|stl|1352028|67601484|4.654|1|ok
A|0.65|ply|1352028|114922615|6.551|1|ok
A|0.65|glb|1352028|97346788|5.144|1|ok
A|1.00|stl|1152416|57620884|3.656|1|ok
A|1.00|ply|1152416|97955595|4.971|1|ok
A|1.00|glb|1152416|82974724|4.325|1|ok
B|swept|stl|1297040|64852084|4.146|1|ok
B|swept|ply|1297040|110248635|5.664|1|ok
test local_oracle_e7_table has been running for over 60 seconds
B|swept|glb|1297040|93387652|4.838|1|ok

thread 'local_oracle_e7_table' (552632) panicked at crates/sbf-app/tests/oracle_e7.rs:96:72:
called `Result::unwrap()` on an `Err` value: "invalid export option: degenerate triangle at output precision"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test local_oracle_e7_table ... FAILED

failures:

failures:
    local_oracle_e7_table

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 60.87s

error: test failed, to rerun pass `-p sbf-app --test oracle_e7`
```

### B flow-line build cancellation red

Source: `crates/sbf-export/results/e7-b-flow-cancel-red.txt`

```text
Running as unit: run-p637047-i13240417.scope; invocation ID: 7878c37c931647a3b4df86f069df775b
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-export)
error[E0432]: unresolved import `sbf_export::fluid::flow_line_mesh_with_cancel`
 --> crates/sbf-export/tests/trail_e7.rs:1:41
  |
1 | use sbf_export::fluid::{flow_line_mesh, flow_line_mesh_with_cancel, write_fluid_glb, write_fluid_ply, write_fluid_stl};
  |                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^ no `flow_line_mesh_with_cancel` in `fluid`
  |
help: a similar name exists in the module
  |
1 - use sbf_export::fluid::{flow_line_mesh, flow_line_mesh_with_cancel, write_fluid_glb, write_fluid_ply, write_fluid_stl};
1 + use sbf_export::fluid::{flow_line_mesh, fluid_mesh_with_cancel, write_fluid_glb, write_fluid_ply, write_fluid_stl};
  |

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-export` (test "trail_e7") due to 1 previous error
```

### B writer cancellation timeout red

Source: `crates/sbf-app/results/e7-b-cancel-writer-red.txt`

```text
Running as unit: run-p641414-i13255946.scope; invocation ID: e4210dbaa2a64193ad49b0dc726c7c57
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e6-fixes/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.57s
     Running unittests src/lib.rs (target/debug/deps/sbf_app-3743126a7ebba291)

running 1 test
exit=124
```
