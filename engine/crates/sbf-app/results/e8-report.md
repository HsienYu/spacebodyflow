# E8 worker report

Recorded 2026-11-21 23:48 CET. Branch `HsienYu/sbf-e8-multi`.

## Result

Pose stream v0 and v1 parse; multi-person placement, influencer, recording, playback, status, controls, tracking-area outline, colours and synthetic dancers are implemented. The app uses the existing UDP receiver path and starts sensing with Single/Multi flags. A v1 packet with multiple people waits for a one-person packet if no room offset exists; Locked is refused and the prior Free setting stays active. Set center requires exactly one person before and during sampling.

The workspace suite finished with **109 passed, 0 failed, 4 ignored**. Full final output: `engine/crates/sbf-app/results/e8-workspace-final.log`. Launcher output: `engine/crates/sbf-app/results/e8-launcher.log`. The v2 fixture `engine/crates/sbf-core/tests/fixtures/main-v2-one-person.sbf` was generated before E8 edits with the pre-E8 `main` engine at commit `8c68c26`, by recording three v0 room packets in a 0.2 m volume with 0.1 m spacing and calling `Take::save`.

## Release frame rate on studio Vulkan

Measured at 10 cm, 300% CPU quota, four build jobs, release binary, actual Wayland display. One synthetic dancer: 59.8–59.9 fps after warm-up, within 5% of 59. Four dancers: 24.0–25.9 fps in the 16-second steady run; a separate 10-second run was 24.6–28.0 fps, and an earlier 12-second run under variable host load fell from 18.5 to 11.4 fps. Simulation ratio in the steady four-dancer run was 0.79–0.86, so it was behind real time. Logs: `e8-fps-1.log`, `e8-fps-4.log`, `e8-fps-4-long.log` in the app results directory. No camera or Mac frame rate was measured.

## Screenshots

Studio Vulkan, 1280 x 800, 1.6 MB total, under `engine/crates/sbf-app/results/screenshots-e8/`:

- `multi-three-area.png`: three synthetic dancers in distinct colours, tracking hull on the floor, Display toggle.
- `tracking-input-status.png`: Tracking Multi, Max people 4, and “4 tracked, 2 outside” in the Input group.
- `locked-refusal.png`: core Locked refusal while three synthetic people remain in Free placement.

The screenshot outline uses the repository's `marks-example.json` values as a fixture because no local calibrated `marks.json` is available in this worktree. Runtime reads `sensing/marks.json` and hides the outline with a hint when marks or an offset are missing.

## Deviations and pending checks

The first red runs failed at compile time because the new API did not exist yet. An early intermediate v1 legacy-decoder failure log was overwritten during an iterative rerun; its observed failure block is reproduced below from this worker's terminal output. Follow-up tests for the compact 1,000-person adversarial packet and center-sampling rejection were added after the initial implementation rather than before. The full final suite, screenshot inspection, and release frame rate passed; live cameras, Mac Metal, and Mac performance remain for the coordinator and user after S2 integration.

## Final `cargo test --workspace` summary lines (verbatim)

~~~text
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.29s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.02s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.25s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.06s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
test result: ok. 8 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 1.14s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.98s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 29.64s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.63s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
~~~

## Failed red and intermediate runs (verbatim output)

### Core first red compile

~~~text
Running as unit: run-p2034994-i14559700.scope; invocation ID: 0d4ebc7331134bdbbe8bd06ec5f4e50f
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-core)
error[E0609]: no field `people` on type `Packet`
  --> crates/sbf-core/tests/multi_e8.rs:17:57
   |
17 |     assert_eq!(parse_packet(&wire(&[1,2,3],1)).unwrap().people.len(), 3);
   |                                                         ^^^^^^ unknown field
   |
   = note: available fields are: `v`, `source`, `frame`, `t_capture_ns`, `t_send_ns` ... and 2 others

error[E0609]: no field `people` on type `Packet`
  --> crates/sbf-core/tests/multi_e8.rs:18:49
   |
18 |     assert!(parse_packet(&wire(&[],2)).unwrap().people.is_empty());
   |                                                 ^^^^^^ unknown field
   |
   = note: available fields are: `v`, `source`, `frame`, `t_capture_ns`, `t_send_ns` ... and 2 others

error[E0599]: no variant, associated function, or constant named `DuplicateId` found for enum `PacketError` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:19:64
   |
19 |     assert_eq!(parse_packet(&wire(&[1,1],3)), Err(PacketError::DuplicateId));
   |                                                                ^^^^^^^^^^^ variant, associated function, or constant not found in `PacketError`

error[E0599]: no variant, associated function, or constant named `TooManyPeople` found for enum `PacketError` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:20:85
   |
20 |     assert_eq!(parse_packet(&wire(&(0..9).collect::<Vec<_>>(),4)), Err(PacketError::TooManyPeople));
   |                                                                                     ^^^^^^^^^^^^^ variant, associated function, or constant not found in `PacketError`

error[E0599]: no variant, associated function, or constant named `TooManyPeople` found for enum `PacketError` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:21:88
   |
21 |     assert_eq!(parse_packet(&wire(&(0..1000).collect::<Vec<_>>(),5)), Err(PacketError::TooManyPeople));
   |                                                                                        ^^^^^^^^^^^^^ variant, associated function, or constant not found in `PacketError`

error[E0599]: no variant, associated function, or constant named `TooLarge` found for enum `PacketError` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:22:70
   |
22 |     assert_eq!(parse_packet(&vec![b' ';1_000_000]), Err(PacketError::TooLarge));
   |                                                                      ^^^^^^^^ variant, associated function, or constant not found in `PacketError`

error[E0599]: no method named `dancer_positions` found for struct `PoseTracker` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:37:28
   |
37 |         assert_eq!(tracker.dancer_positions().len(), ids.len());
   |                            ^^^^^^^^^^^^^^^^
   |
help: there is a method `dancer_position` with a similar name
   |
37 -         assert_eq!(tracker.dancer_positions().len(), ids.len());
37 +         assert_eq!(tracker.dancer_position().len(), ids.len());
   |

error[E0599]: no method named `dancer_positions` found for struct `PoseTracker` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:39:24
   |
39 |     assert_eq!(tracker.dancer_positions()[0].1, [2.5,1.0,3.0]);
   |                        ^^^^^^^^^^^^^^^^
   |
help: there is a method `dancer_position` with a similar name
   |
39 -     assert_eq!(tracker.dancer_positions()[0].1, [2.5,1.0,3.0]);
39 +     assert_eq!(tracker.dancer_position()[0].1, [2.5,1.0,3.0]);
   |

error[E0599]: no method named `tracked_state_count` found for struct `PoseTracker` in the current scope
  --> crates/sbf-core/tests/multi_e8.rs:42:25
   |
42 |         assert!(tracker.tracked_state_count() <= 8);
   |                         ^^^^^^^^^^^^^^^^^^^ method not found in `PoseTracker`

error[E0609]: no field `people` on type `&Packet`
  --> crates/sbf-core/tests/multi_e8.rs:70:53
   |
70 |     assert_eq!(take.steps[0].pose.as_ref().unwrap().people.len(),3);
   |                                                     ^^^^^^ unknown field
   |
   = note: available fields are: `v`, `source`, `frame`, `t_capture_ns`, `t_send_ns` ... and 2 others

error[E0609]: no field `people` on type `&Packet`
  --> crates/sbf-core/tests/multi_e8.rs:72:52
   |
72 |     assert_eq!(old.steps[0].pose.as_ref().unwrap().people[0].id,0);
   |                                                    ^^^^^^ unknown field
   |
   = note: available fields are: `v`, `source`, `frame`, `t_capture_ns`, `t_send_ns` ... and 2 others

Some errors have detailed explanations: E0599, E0609.
For more information about an error, try `rustc --explain E0599`.
error: could not compile `sbf-core` (test "multi_e8") due to 11 previous errors

~~~

### App first red compile

~~~text
Running as unit: run-p2062683-i14585341.scope; invocation ID: 11f07138791446e08ff46e847a24d9d6
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling unicode-ident v1.0.27
   Compiling bitflags v2.13.2
   Compiling log v0.4.35
   Compiling once_cell v1.21.4
   Compiling smallvec v1.16.6
   Compiling libloading v0.8.9
   Compiling rustix v1.1.6
   Compiling linux-raw-sys v0.12.1
   Compiling pkg-config v0.3.34
   Compiling libc v0.2.191
   Compiling memchr v2.8.3
   Compiling syn v3.0.10
   Compiling syn v2.0.119
   Compiling find-msvc-tools v0.1.15
   Compiling shlex v2.0.1
   Compiling cc v1.11.3
   Compiling bytemuck_derive v1.12.1
   Compiling wayland-sys v0.31.11
   Compiling dlib v0.5.3
   Compiling libm v0.2.16
   Compiling bytemuck v1.25.2
   Compiling autocfg v1.5.1
   Compiling wayland-backend v0.3.17
   Compiling foldhash v0.2.0
   Compiling num-traits v0.2.19
   Compiling thiserror v2.0.21
   Compiling thiserror-impl v2.0.21
   Compiling downcast-rs v1.2.1
   Compiling scoped-tls v1.0.1
   Compiling quick-xml v0.41.0
   Compiling cfg_aliases v0.2.2
   Compiling wayland-client v0.31.15
   Compiling wayland-scanner v0.31.11
   Compiling hashbrown v0.17.1
   Compiling arrayvec v0.7.8
   Compiling equivalent v1.0.3
   Compiling zerocopy v0.8.63
   Compiling indexmap v2.14.2
   Compiling zerocopy-derive v0.8.63
   Compiling parking_lot_core v0.9.12
   Compiling polling v3.11.0
   Compiling scopeguard v1.2.0
   Compiling lock_api v0.4.14
   Compiling raw-window-handle v0.6.2
   Compiling parking_lot v0.12.5
   Compiling rustix v0.38.44
   Compiling thiserror v1.0.69
   Compiling simd-adler32 v0.3.10
   Compiling rustc-hash v1.1.0
   Compiling naga-types v30.0.2
   Compiling polycool v0.4.0
   Compiling naga v30.0.2
   Compiling wayland-protocols v0.32.13
   Compiling thiserror-impl v1.0.69
   Compiling profiling v1.0.18
   Compiling xcursor v0.3.11
   Compiling tracing-core v0.1.36
   Compiling cursor-icon v1.2.0
   Compiling unicode-width v0.2.3
   Compiling xkeysym v0.2.1
   Compiling pin-project-lite v0.2.18
   Compiling ash v0.38.0+1.3.281
   Compiling getrandom v0.3.4
   Compiling linux-raw-sys v0.4.15
   Compiling version_check v0.9.5
   Compiling bit-vec v0.9.1
   Compiling ahash v0.8.12
   Compiling bit-set v0.10.0
   Compiling tracing v0.1.44
   Compiling codespan-reporting v0.13.1
   Compiling wayland-csd-frame v0.3.0
   Compiling wayland-cursor v0.31.14
   Compiling half v2.7.1
   Compiling kurbo v0.13.1
   Compiling euclid v0.22.14
   Compiling color v0.3.3
   Compiling wayland-protocols-wlr v0.3.12
   Compiling font-types v0.12.7
   Compiling memmap2 v0.9.12
   Compiling spirv v0.4.0+sdk-1.4.341.0
   Compiling linebender_resource_handle v0.1.1
   Compiling slab v0.4.12
   Compiling static_assertions v1.1.0
   Compiling allocator-api2 v0.2.21
   Compiling wgpu-types v30.0.2
   Compiling hashbrown v0.16.1
   Compiling calloop v0.13.0
   Compiling peniko v0.6.1
   Compiling read-fonts v0.41.0
   Compiling guillotiere v0.7.0
   Compiling miniz_oxide v0.9.1
   Compiling wgpu-hal v30.0.2
   Compiling fearless_simd v0.4.1
   Compiling unicode-general-category v1.1.0
   Compiling arrayref v0.3.9
   Compiling strict-num v0.1.1
   Compiling smithay-client-toolkit v0.19.2
   Compiling either v1.19.0
   Compiling ttf-parser v0.25.1
   Compiling foldhash v0.1.5
   Compiling presser v0.3.1
   Compiling hashbrown v0.15.5
   Compiling owned_ttf_parser v0.25.1
   Compiling wgpu-naga-bridge v30.0.2
   Compiling tiny-skia-path v0.11.4
   Compiling gpu-allocator v0.28.0
   Compiling vello_common v0.2.0
   Compiling flate2 v1.1.11
   Compiling calloop-wayland-source v0.3.0
   Compiling ordered-float v5.5.1
   Compiling gethostname v1.1.0
   Compiling emath v0.37.0
   Compiling x11-dl v2.21.0
   Compiling renderdoc-sys v1.1.0
   Compiling as-raw-xcb-connection v1.0.1
   Compiling ab_glyph_rasterizer v0.1.10
   Compiling fixedbitset v0.5.9
   Compiling x11rb-protocol v0.13.2
   Compiling petgraph v0.8.3
   Compiling ab_glyph v0.2.32
   Compiling vello_cpu v0.2.0
   Compiling ecolor v0.37.0
   Compiling tiny-skia v0.11.4
   Compiling harfrust v0.12.0
   Compiling skrifa v0.44.0
   Compiling x11rb v0.13.2
   Compiling calloop v0.14.5
   Compiling miniz_oxide v0.8.9
   Compiling fdeflate v0.3.7
   Compiling winit v0.30.13
   Compiling wgpu-core v30.0.2
   Compiling nom v8.0.0
   Compiling litrs v1.0.1
   Compiling pxfm v0.1.30
   Compiling epaint_default_fonts v0.37.0
   Compiling unicode-segmentation v1.13.3
   Compiling self_cell v1.3.0
   Compiling nohash-hasher v0.2.0
   Compiling unicode-properties v0.1.5
   Compiling smithay-client-toolkit v0.20.0
   Compiling uuid v1.29.3
   Compiling percent-encoding v2.3.2
   Compiling epaint v0.37.0
   Compiling accesskit v0.25.2
   Compiling moxcms v0.8.1
   Compiling tree_magic_mini v3.2.2
   Compiling document-features v0.2.12
   Compiling png v0.18.1
   Compiling calloop-wayland-source v0.4.1
   Compiling sctk-adwaita v0.10.1
   Compiling wgpu-core-deps-windows-linux-android v30.0.2
   Compiling itertools v0.15.0
   Compiling wayland-protocols-experimental v20250721.0.1
   Compiling wayland-protocols-plasma v0.3.12
   Compiling wayland-protocols-misc v0.3.12
   Compiling xkbcommon-dl v0.4.2
   Compiling wgpu v30.0.2
   Compiling serde_derive v1.0.228
   Compiling os_pipe v1.2.3
   Compiling byteorder-lite v0.1.0
   Compiling dpi v0.1.2
   Compiling smol_str v0.2.2
   Compiling image v0.25.10
   Compiling wl-clipboard-rs v0.9.5
   Compiling serde v1.0.228
   Compiling egui v0.37.0
   Compiling web-time v1.1.0
   Compiling rustc-hash v2.1.3
   Compiling type-map v0.5.1
   Compiling serde_json v1.0.145
   Compiling rayon v1.12.0
   Compiling smithay-clipboard v0.7.3
   Compiling bincode v1.3.3
   Compiling arboard v3.7.0
   Compiling egui-winit v0.37.0
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-core)
   Compiling egui-wgpu v0.37.0
   Compiling glam v0.32.1
   Compiling pollster v0.4.0
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-export)
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::multi`
 --> crates/sbf-app/tests/multi_e8.rs:1:14
  |
1 | use sbf_app::multi::{TrackingSettings, TrackingMode, tracking_status, floor_hull, person_color};
  |              ^^^^^ could not find `multi` in `sbf_app`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "multi_e8") due to 1 previous error
warning: build failed, waiting for other jobs to finish...

~~~

### Core intermediate assertions

~~~text
Running as unit: run-p2051880-i14672663.scope; invocation ID: 88d8b777a07145d18bd433f89d25e736
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.45s
     Running unittests src/lib.rs (target/debug/deps/sbf_core-ac1961f57cbf2d39)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 15 tests
test contract_defaults ... ok
test explicit_align_still_overrides_a_saved_center_until_source_restart ... ok
test opening_take_restores_initial_frame_and_play_matches_seek ... ok
test pose_rejects_hostile_packets_and_tracks_velocity ... ok
test free_align_locked_camera_and_synthetic ... ok
test recording_refuses_grid_change_and_take_rejects_corruption ... ok
test recording_starts_at_rest_and_reset_preserves_settings ... ok
test saved_center_loads_old_json_and_rejects_invalid_offsets ... ok
test record_seek_and_timeline_are_exact_in_both_modes ... ok
test settings_validation_and_json ... ok
test take_round_trip_carries_saved_center ... ok
test saved_center_survives_new_tracker_and_clearing_restores_auto_align ... ok
test version_one_take_still_loads_without_a_saved_center ... ok
test udp_receiver_keeps_latest_and_counts_rejections ... ok
test lattice_geometry_modes_and_parallel_identity ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.49s

     Running tests/multi_e8.rs (target/debug/deps/multi_e8-69f0301d9647fed2)

running 4 tests
test take_v3_roundtrip_and_v2_fixture_play_identically ... FAILED
test locked_and_alignment_need_one_person ... ok
test v1_validation_and_bounds ... FAILED
test every_person_influences_and_ids_are_bounded ... ok

failures:

---- take_v3_roundtrip_and_v2_fixture_play_identically stdout ----

thread 'take_v3_roundtrip_and_v2_fixture_play_identically' (2052589) panicked at crates/sbf-core/tests/multi_e8.rs:64:42:
called `Result::unwrap()` on an `Err` value: "initial position outside volume"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- v1_validation_and_bounds stdout ----

thread 'v1_validation_and_bounds' (2052590) panicked at crates/sbf-core/tests/multi_e8.rs:21:5:
assertion `left == right` failed
  left: Err(TooLarge)
 right: Err(TooManyPeople)


failures:
    take_v3_roundtrip_and_v2_fixture_play_identically
    v1_validation_and_bounds

test result: FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sbf-core --test multi_e8`

~~~

### App intermediate hull assertion

~~~text
Running as unit: run-p2095408-i14717420.scope; invocation ID: 4c7c6c051551480d8451b9b43390c107
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e8-multi/engine/crates/sbf-app)
warning: unused variable: `now`
    --> crates/sbf-app/src/main.rs:1403:30
     |
1403 |     fn can_set_center(&self, now: Instant) -> bool {
     |                              ^^^ help: if this is intentional, prefix it with an underscore: `_now`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sbf-app` (bin "sbf-app") generated 1 warning (run `cargo fix --bin "sbf-app" -p sbf-app` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.39s
     Running tests/multi_e8.rs (target/debug/deps/multi_e8-d96723716d5b3bf2)

running 4 tests
test tracking_args_restart_and_status ... ok
test hull_uses_floor_marks_and_has_hint_for_too_few ... FAILED
test udp_v1_three_people_reach_engine ... ok
test stable_colors_and_synthetic_paths ... ok

failures:

---- hull_uses_floor_marks_and_has_hint_for_too_few stdout ----

thread 'hull_uses_floor_marks_and_has_hint_for_too_few' (2096208) panicked at crates/sbf-app/tests/multi_e8.rs:22:5:
assertion `left == right` failed
  left: 3
 right: 4
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    hull_uses_floor_marks_and_has_hint_for_too_few

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s

error: test failed, to rerun pass `-p sbf-app --test multi_e8`

~~~

### Early v1 legacy-decoder assertion (observed terminal output; log overwritten)

~~~text
failures:

---- version_one_take_still_loads_without_a_saved_center stdout ----

thread 'version_one_take_still_loads_without_a_saved_center' (2050358) panicked at crates/sbf-core/tests/core.rs:184:47:
called `Result::unwrap()` on an `Err` value: "invalid take body: io error: unexpected end of file"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    version_one_take_still_loads_without_a_saved_center

test result: FAILED. 14 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.72s

error: test failed, to rerun pass `-p sbf-core --test core`
~~~
