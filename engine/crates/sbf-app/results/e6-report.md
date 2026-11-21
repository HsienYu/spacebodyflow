# E6 worker report

Date: 2026-11-21 15:33 CET. Branch: `HsienYu/sbf-e6-fixes`.

## Red to green

| Item | Test on the original implementation | Red failure line | Green evidence |
|---|---|---|---|
| 1 open take | `opening_take_restores_initial_frame_and_play_matches_seek` | `assertion \`left == right\` failed: open frame differs from seek(0)` | `e6-core-green.txt`, final workspace run |
| 2 clean REC | `recording_starts_at_rest_and_reset_preserves_settings` | `assertion \`left == right\` failed: REC retained live displacement` | `e6-core-green.txt`, final workspace run |
| 3 destination | `export_destination_tracks_only_typed_override_and_numbers_collisions` | `error[E0432]: unresolved import \`sbf_app::ExportDestination\`` | `e6-destination-green.txt`, final workspace run |
| 4 smooth STL | `displaced_surface_near_iso_vertex_stays_closed_at_output_precision` | `called \`Result::unwrap()\` on an \`Err\` value: InvalidOption("degenerate triangle at output precision")` | `e6-surface-green-attempt.txt`, `e6-oracle-export-to-path.txt`, final workspace run |
| 5 PLY/glTF cubes | `ply_and_glb_cube_geometry_is_closed_and_in_metres` | `error[E0425]: cannot find function \`export_ply_cubes\` in crate \`sbf_export\`` and the matching `export_glb_cubes` line | `e6-cubes-green.txt`, final workspace run |

Additional red check: `recording_starts_at_rest_and_reset_preserves_settings` caught a stale live influencer after reset: `assertion \`left == right\` failed: stale live influencer moved reset dots`. The corrected engine clears the influencer but keeps settings and the pose tracker. The UI status helper test was red with `error[E0425]: cannot find function \`view_mode_label\` in crate \`sbf_app\`` and the analogous `export_status` line, then green in the final workspace run.

Complete red output is in `../../sbf-core/results/e6-core-red.txt`, `../../sbf-core/results/e6-reset-stale-red.txt`, `e6-app-red.txt`, `e6-status-red.txt`, `../../sbf-export/results/e6-surface-red-repro.txt`, and `../../sbf-export/results/e6-cubes-red.txt`. The first app red run and the cube red run failed at compilation because the testable APIs did not exist in main. The smooth STL fixture was derived from a small local region of the synthetic take, reproduced the original error, and then passed with the interpolation fix.

## Final Rust suite

Complete output: `e6-workspace-final.txt`. All test binaries succeeded: **78 passed, 0 failed, 1 ignored** in total. Final summary lines in runner order:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.33s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.26s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.05s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.60s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.12s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.82s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The ignored test requires a local take path. Its final path-output run passed separately on the supplied synthetic take: `e6-oracle-export-to-path.txt` ends `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 28.68s`.

Intermediate failures were retained in full: `e6-app-green-attempt.txt` caught the initial double-extension mistake; `e6-oracle-all.txt` caught noncanonical blocky vertices; and `e6-workspace-attempt.txt` caught a cube test that compared duplicated face indices instead of written positions. Each was corrected and rerun green. The local take's original STL error is also in `e6-oracle-surface-red.txt`.

## Local take exports at 2.0 s

All 14 discrete combinations used the app's default numeric options. `sbf-app::export_to_path` wrote each output under ignored `engine/crates/sbf-app/target/e6-oracle-exports/<pid>/`; no take or output file was committed. `e6-oracle-export-to-path.txt` has the complete final run.

| Format | Geometry/style | Selection | Dots | Vertices | Triangles | Bytes | Result |
|---|---|---|---:|---:|---:|---:|---|
| PLY | Cubes | Displaced | 10,891 | 261,384 | 130,692 | 9,018,009 | ok |
| PLY | Cubes | All | 29,791 | 714,984 | 357,492 | 24,667,209 | ok |
| PLY | Points | Displaced | 10,891 | 10,891 | 0 | 305,149 | ok |
| PLY | Points | All | 29,791 | 29,791 | 0 | 834,349 | ok |
| GLB | Cubes | Displaced | 10,891 | 261,384 | 130,692 | 7,842,296 | ok |
| GLB | Cubes | All | 29,791 | 714,984 | 357,492 | 21,450,296 | ok |
| GLB | Points | Displaced | 10,891 | 10,891 | 0 | 262,000 | ok |
| GLB | Points | All | 29,791 | 29,791 | 0 | 715,588 | ok |
| STL cubes | Cubes | Displaced | 10,891 | 392,076 | 130,692 | 6,534,684 | ok |
| STL cubes | Cubes | All | 29,791 | 1,072,476 | 357,492 | 17,874,684 | ok |
| STL surface | Smooth | Displaced | 10,891 | 1,320,708 | 440,236 | 22,011,884 | ok |
| STL surface | Blocky | Displaced | 10,891 | 430,752 | 143,584 | 7,179,284 | ok |
| STL surface | Smooth | All | 29,791 | 1,360,044 | 453,348 | 22,667,484 | ok |
| STL surface | Blocky | All | 29,791 | 411,264 | 137,088 | 6,854,484 | ok |

The independent directed-edge pass over written f32 millimetre positions found **0 unmatched edges** for each of the four surface outputs. STL's triangle writer rejected no zero-area triangles. The existing 5 cm smooth-sphere volume test passed within its 5% bound. The PLY and GLB cube test parsed faces/indices, checked closure by written positions and metre-scale cube bounds. The original Points functions were left unchanged; a fixed fixture's exact-byte hashes passed in `points_bytes_match_original_fixed_fixture`.

## Release and visual checks

Release build: `e6-release-build-final.txt`. Two timed 10 cm Wayland/Vulkan runs under `CPUQuota=300%` are in `e6-release-window-10cm-final.txt` and `e6-release-window-10cm-repeat.txt`. The first run had a 52.4 fps startup sample, then 58.8–59.9 fps; the repeat ran 59.3–59.9 fps. Both ended with the expected timeout status 124 and left no app process. The 59 fps target's 5% band is 56.05–61.95 fps, so steady-state meets it. An initial Xvfb run could not create a Vulkan surface (`e6-release-window-10cm.txt`); Wayland was used for the actual measurement.

The release screenshot run (`e6-screenshot.txt`) produced a playback image in ignored `engine/target/e6-screenshots/playback-middle.png`; visual inspection on studio showed `PLAYBACK take 0.50 s` over the view. No camera, Mac, Finder or Quick Look behavior was claimed or tested here.

## Implementation and deviations

- `Timeline::new` restores keyframe zero. `Engine::start_recording` and Reset dots clear motion and stale influencers while preserving settings and placement.
- Destination selection is in `sbf-app` library code. The UI distinguishes typed overrides from a displayed written path, fixes known extensions, appends unknown ones, and numbers collisions before `create_new` writes.
- PLY and GLB have closed cube mesh functions while their Points functions remain byte-identical. Cubes are the app default; the UI explains Points preview limitations.
- Smooth STL crossings are clamped away from grid vertices at 1% of an edge. Blocky STL uses canonical integer grid vertices so adjacent faces write identical f32 positions.
- The original main had no library destination or cube-geometry API, so those red tests were compile failures rather than behavior failures. The first attempted small surface fixture passed; a second fixture derived from the local oracle reproduced the exact failure. The blocky vertex correction was added after the oracle directed-edge check found an additional precision problem.
