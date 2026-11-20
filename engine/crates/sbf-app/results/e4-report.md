# E4 calibration and center report

Branch: `e4-calibration-center` (commit recorded in worker completion).

## Delivered

- Replaced the app's OpenCV-window calibration entry with an in-app screen: two selected-camera previews, editable measured marks, ordered clicks, hide/drag/undo/clear, Shift-gated preview zoom, noninteractive solve, coloured RMS and reprojected overlays.
- Added the camera-independent click-file CLI path through the existing Python `core.calibrate`, preserving the terminal OpenCV path and calibration file naming.
- Added a 0–10 second Set center countdown, one-second pelvis sampling, movement and sample-count guards, saved offset and UTC time, Clear center, and version-one take compatibility.
- Removed the Linux executable-text race in sensing stubs using a fixed executable wrapper and a generated data script. The `sensing_e3` binary passed 20 consecutive runs with eight test threads: `e4-sensing-fixture-20x.txt`.

## Red summary lines

```text
e4-old-take-red.txt: test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.00s
e4-align-override-red.txt: test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s
e4-clicks-cli-red.txt: 3 failed in 0.37s
e4-app-logic-green-attempt.txt: test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
e4-app-logic-green-attempt.txt: test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
e4-preview-green-attempt.txt: test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s
e4-preview-error-red.txt: test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 2.04s
```

The initial parallel sensing stress check failed on run 2 with ETXTBSY even after writing a temporary executable then renaming it: a concurrent fork inherited the open descriptor. The failing run's file was overwritten by the final 20-run check; the full failure section captured in the terminal was:

```text
failures:

---- opened_without_frames_times_out stdout ----

thread 'opened_without_frames_times_out' (2650233) panicked at crates/sbf-app/tests/sensing_e3.rs:157:41:
called `Result::unwrap()` on an `Err` value: "Text file busy (os error 26)"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    opened_without_frames_times_out

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.06s
```

A first Python invocation used `/usr/bin/python3`, which lacked pytest, and printed `/usr/bin/python3: No module named pytest`; the pinned 3.11 environment was then run via `uv`. A preview-zoom test-harness revision also briefly failed Rust borrow checking (four E0502/E0503 diagnostics); its output file was accidentally overwritten by the passing rerun, so its full diagnostic is unavailable. This is an evidence-capture deviation, not a final-suite failure.

## Complete preserved failure output

### e4-center-red.txt

```text
Running as unit: run-p2650923-i11021279.scope; invocation ID: 6e417f6469894eeebec1d9dae0346775
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling unicode-ident v1.0.27
   Compiling simd-adler32 v0.3.10
   Compiling either v1.19.0
   Compiling miniz_oxide v0.9.1
   Compiling memchr v2.8.3
   Compiling rayon v1.12.0
   Compiling serde_json v1.0.145
   Compiling flate2 v1.1.11
   Compiling syn v2.0.119
   Compiling serde_derive v1.0.228
   Compiling serde v1.0.228
   Compiling bincode v1.3.3
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-core)
error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:22:63
   |
22 |     assert_eq!(Settings::from_json(&old.to_string()).unwrap().room_to_volume_m, None);
   |                                                               ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:24:14
   |
24 |     settings.room_to_volume_m = Some([1.0, 0.0, -2.0]);
   |              ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:25:75
   |
25 |     assert_eq!(Settings::from_json(&settings.to_json().unwrap()).unwrap().room_to_volume_m, settings.room_to_volume_m);
   |                                                                           ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:25:102
   |
25 |     assert_eq!(Settings::from_json(&settings.to_json().unwrap()).unwrap().room_to_volume_m, settings.room_to_volume_m);
   |                                                                                                      ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:26:14
   |
26 |     settings.room_to_volume_m = Some([f32::NAN, 0.0, 0.0]);
   |              ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:33:14
   |
33 |     settings.room_to_volume_m = Some([1.0, 0.0, -1.0]);
   |              ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:42:14
   |
42 |     settings.room_to_volume_m = None;
   |              ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0560]: struct `Settings` has no field named `room_to_volume_m`
  --> crates/sbf-core/tests/core.rs:43:45
   |
43 |     let mut engine = Engine::new(Settings { room_to_volume_m: Some([1.0, 0.0, -1.0]), ..Settings::default() }).unwrap();
   |                                             ^^^^^^^^^^^^^^^^ `Settings` does not have this field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:53:14
   |
53 |     settings.room_to_volume_m = Some([0.25, 0.0, -0.5]);
   |              ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

error[E0609]: no field `room_to_volume_m` on type `Settings`
  --> crates/sbf-core/tests/core.rs:60:63
   |
60 |     assert_eq!(Take::load(bytes.as_slice()).unwrap().settings.room_to_volume_m, Some([0.25, 0.0, -0.5]));
   |                                                               ^^^^^^^^^^^^^^^^ unknown field
   |
   = note: available fields are: `version`, `volume_size_m`, `spacing_m`, `initial_xz_m`, `placement` ... and 8 others

Some errors have detailed explanations: E0560, E0609.
For more information about an error, try `rustc --explain E0560`.
error: could not compile `sbf-core` (test "core") due to 10 previous errors
```

### e4-old-take-red.txt

```text
Running as unit: run-p2711245-i11082536.scope; invocation ID: 3d21a5050cd84b748340699719370a70
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.61s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test

thread 'version_one_take_still_loads_without_a_saved_center' (2711575) panicked at crates/sbf-core/tests/core.rs:102:45:
called `Result::unwrap()` on an `Err` value: "invalid take body: io error: "
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test version_one_take_still_loads_without_a_saved_center ... FAILED

failures:

failures:
    version_one_take_still_loads_without_a_saved_center

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### e4-align-override-red.txt

```text
Running as unit: run-p2731838-i11150277.scope; invocation ID: 4409999215da446db42ca32ff25de897
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.45s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test

thread 'explicit_align_still_overrides_a_saved_center_until_source_restart' (2732161) panicked at crates/sbf-core/tests/core.rs:88:5:
assertion `left == right` failed
  left: 2.5
 right: 3.0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test explicit_align_still_overrides_a_saved_center_until_source_restart ... FAILED

failures:

failures:
    explicit_align_still_overrides_a_saved_center_until_source_restart

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### e4-clicks-cli-red.txt

```text
Installed 7 packages in 26ms
FFF                                                                      [100%]
=================================== FAILURES ===================================
_____________________ test_clicks_file_must_be_well_formed _____________________

tmp_path = PosixPath('/tmp/pytest-of-uglycat/pytest-177/test_clicks_file_must_be_well_0')

    def test_clicks_file_must_be_well_formed(tmp_path):
        marks, path = case(tmp_path)
        path.write_text("{broken")
        with pytest.raises(ValueError, match="malformed clicks"):
>           main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
            ^^^^^^^^^^^^^^^^^^^^^^^^^^
E           AttributeError: module 'main' has no attribute 'calibrate_from_clicks'

tests/sensing/test_clicks_cli.py:32: AttributeError
________________ test_click_count_and_selected_ids_are_enforced ________________

tmp_path = PosixPath('/tmp/pytest-of-uglycat/pytest-177/test_click_count_and_selected_0')

    def test_click_count_and_selected_ids_are_enforced(tmp_path):
        marks, path = case(tmp_path)
        payload = json.loads(path.read_text())
        complete = payload["cameras"][0]["clicks"].copy()
        payload["cameras"][0]["clicks"].pop()
        path.write_text(json.dumps(payload))
        with pytest.raises(ValueError, match="click count"):
>           main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
            ^^^^^^^^^^^^^^^^^^^^^^^^^^
E           AttributeError: module 'main' has no attribute 'calibrate_from_clicks'

tests/sensing/test_clicks_cli.py:45: AttributeError
____________ test_success_writes_same_camera_id_path_and_json_lines ____________

tmp_path = PosixPath('/tmp/pytest-of-uglycat/pytest-177/test_success_writes_same_camer0')
capsys = <_pytest.capture.CaptureFixture object at 0x7f9b7814a510>

    def test_success_writes_same_camera_id_path_and_json_lines(tmp_path, capsys):
        marks, path = case(tmp_path)
>       main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
        ^^^^^^^^^^^^^^^^^^^^^^^^^^
E       AttributeError: module 'main' has no attribute 'calibrate_from_clicks'

tests/sensing/test_clicks_cli.py:55: AttributeError
=========================== short test summary info ============================
FAILED tests/sensing/test_clicks_cli.py::test_clicks_file_must_be_well_formed
FAILED tests/sensing/test_clicks_cli.py::test_click_count_and_selected_ids_are_enforced
FAILED tests/sensing/test_clicks_cli.py::test_success_writes_same_camera_id_path_and_json_lines
3 failed in 0.37s
```

### e4-app-logic-red.txt

```text
Running as unit: run-p2661704-i11080149.scope; invocation ID: 9f07df02745f4815b510f9b46e76100f
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::calibration`
 --> crates/sbf-app/tests/calibration_e4.rs:1:14
  |
1 | use sbf_app::calibration::{CalibrationResult, ClickSession, Frame, MarksTable, read_frame, parse_results};
  |              ^^^^^^^^^^^ could not find `calibration` in `sbf_app`

error[E0432]: unresolved import `sbf_app::center`
 --> crates/sbf-app/tests/center_e4.rs:1:14
  |
1 | use sbf_app::center::{CenterSampler, CenterPhase};
  |              ^^^^^^ could not find `center` in `sbf_app`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "center_e4") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `sbf-app` (test "calibration_e4") due to 1 previous error
```

### e4-app-logic-green-attempt.txt

```text
Running as unit: run-p2663300-i11077624.scope; invocation ID: bc94def011af4a2e882ab3b6a2f4e198
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.32s
     Running tests/calibration_e4.rs (target/debug/deps/calibration_e4-43d78b271c2d4208)

running 4 tests
test raw_bgra_frame_checks_bounds_and_converts_to_rgba ... ok
test marks_edit_validate_and_reject_hostile_coordinates ... ok
test clicks_follow_order_and_support_hidden_undo_clear_and_drag ... ok
test result_lines_require_two_cameras_and_report_errors ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/center_e4.rs (target/debug/deps/center_e4-41dc1e9a184af5c3)

running 2 tests
test countdown_then_one_second_average ... ok
test too_few_or_moving_samples_refuse_center_and_retry ... FAILED

failures:

---- too_few_or_moving_samples_refuse_center_and_retry stdout ----

thread 'too_few_or_moving_samples_refuse_center_and_retry' (2663935) panicked at crates/sbf-app/tests/center_e4.rs:25:5:
assertion failed: sampler.message().contains("10 samples")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    too_few_or_moving_samples_refuse_center_and_retry

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-app --test center_e4`
```

### e4-preview-red.txt

```text
Running as unit: run-p2671324-i11057961.scope; invocation ID: f521c57fcaf04d3eb23a536632391447
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved imports `sbf_app::calibration::PreviewPhase`, `sbf_app::calibration::PreviewSession`
 --> crates/sbf-app/tests/preview_e4.rs:1:28
  |
1 | use sbf_app::calibration::{PreviewPhase, PreviewSession};
  |                            ^^^^^^^^^^^^  ^^^^^^^^^^^^^^ no `PreviewSession` in `calibration`
  |                            |
  |                            no `PreviewPhase` in `calibration`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "preview_e4") due to 1 previous error
```

### e4-preview-green-attempt.txt

```text
Running as unit: run-p2675206-i11041727.scope; invocation ID: 3bbc9daa788b40febb29b616870f20d3
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.97s
     Running tests/preview_e4.rs (target/debug/deps/preview_e4-7c1b8e584ea89220)

running 2 tests
test back_and_drop_kill_both_helpers_and_grandchildren ... ok
test helper_receives_metacharacter_id_as_one_argument ... FAILED

failures:

---- helper_receives_metacharacter_id_as_one_argument stdout ----

thread 'helper_receives_metacharacter_id_as_one_argument' (2676308) panicked at crates/sbf-app/tests/preview_e4.rs:37:127:
called `Result::unwrap()` on an `Err` value: Os { code: 2, kind: NotFound, message: "No such file or directory" }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    helper_receives_metacharacter_id_as_one_argument

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s

error: test failed, to rerun pass `-p sbf-app --test preview_e4`
```

### e4-preview-error-red.txt

```text
Running as unit: run-p2729105-i11135336.scope; invocation ID: 977affb84f0341838933300ac537c67e
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.23s
     Running tests/preview_e4.rs (target/debug/deps/preview_e4-7c1b8e584ea89220)

running 1 test

thread 'preview_error_surfaces_helper_stderr' (2730043) panicked at crates/sbf-app/tests/preview_e4.rs:132:5:
Camera 2: truncated frame header: failed to fill whole buffer
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test preview_error_surfaces_helper_stderr ... FAILED

failures:

failures:
    preview_error_surfaces_helper_stderr

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 2.04s

error: test failed, to rerun pass `-p sbf-app --test preview_e4`
```

### e4-preview-zoom-red.txt

```text
Running as unit: run-p2718850-i11126253.scope; invocation ID: 3d3520a727fc45b4a510b4e546cfcd6f
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::calibration::apply_preview_zoom`
 --> crates/sbf-app/tests/calibration_e4.rs:2:57
  |
2 |     CalibrationResult, ClickSession, Frame, MarksTable, apply_preview_zoom, parse_results, read_frame,
  |                                                         ^^^^^^^^^^^^^^^^^^ no `apply_preview_zoom` in `calibration`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "calibration_e4") due to 1 previous error
```

### e4-app-check-attempt.txt

```text
Running as unit: run-p2700290-i11117742.scope; invocation ID: 6c188650a6dd43eb8f4f5f46efe4921f
   Compiling proc-macro2 v1.0.107
    Checking cfg-if v1.0.5
    Checking bitflags v2.13.2
    Checking log v0.4.35
    Checking once_cell v1.21.4
    Checking smallvec v1.16.6
    Checking libloading v0.8.9
    Checking linux-raw-sys v0.12.1
    Checking libc v0.2.191
    Checking dlib v0.5.3
    Checking foldhash v0.2.0
    Checking wayland-sys v0.31.11
   Compiling quote v1.0.47
    Checking libm v0.2.16
   Compiling syn v3.0.10
   Compiling syn v2.0.119
    Checking rustix v1.1.6
    Checking downcast-rs v1.2.1
    Checking scoped-tls v1.0.1
   Compiling memchr v2.8.3
   Compiling quick-xml v0.41.0
    Checking num-traits v0.2.19
   Compiling bytemuck_derive v1.12.1
   Compiling thiserror-impl v2.0.21
    Checking bytemuck v1.25.2
   Compiling wayland-scanner v0.31.11
    Checking wayland-backend v0.3.17
    Checking hashbrown v0.17.1
    Checking thiserror v2.0.21
    Checking arrayvec v0.7.8
    Checking equivalent v1.0.3
   Compiling zerocopy-derive v0.8.63
    Checking indexmap v2.14.2
    Checking polling v3.11.0
    Checking scopeguard v1.2.0
    Checking lock_api v0.4.14
    Checking parking_lot_core v0.9.12
    Checking raw-window-handle v0.6.2
    Checking parking_lot v0.12.5
    Checking rustc-hash v1.1.0
    Checking wayland-client v0.31.15
    Checking simd-adler32 v0.3.10
    Checking naga-types v30.0.2
    Checking polycool v0.4.0
   Compiling thiserror-impl v1.0.69
    Checking tracing-core v0.1.36
    Checking bit-vec v0.9.1
    Checking pin-project-lite v0.2.18
    Checking linux-raw-sys v0.4.15
    Checking zerocopy v0.8.63
    Checking profiling v1.0.18
    Checking xkeysym v0.2.1
    Checking wayland-protocols v0.32.13
    Checking cursor-icon v1.2.0
    Checking unicode-width v0.2.3
    Checking xcursor v0.3.11
    Checking adler2 v2.0.1
    Checking wayland-cursor v0.31.14
    Checking codespan-reporting v0.13.1
    Checking wayland-csd-frame v0.3.0
    Checking thiserror v1.0.69
    Checking rustix v0.38.44
    Checking tracing v0.1.44
    Checking bit-set v0.10.0
    Checking kurbo v0.13.1
    Checking color v0.3.3
    Checking font-types v0.12.7
    Checking euclid v0.22.14
    Checking memmap2 v0.9.12
    Checking spirv v0.4.0+sdk-1.4.341.0
    Checking half v2.7.1
    Checking allocator-api2 v0.2.21
    Checking linebender_resource_handle v0.1.1
    Checking slab v0.4.12
    Checking static_assertions v1.1.0
    Checking unicode-ident v1.0.27
    Checking wgpu-types v30.0.2
    Checking naga v30.0.2
    Checking calloop v0.13.0
    Checking wayland-protocols-wlr v0.3.12
    Checking peniko v0.6.1
    Checking hashbrown v0.16.1
    Checking guillotiere v0.7.0
    Checking read-fonts v0.41.0
    Checking ash v0.38.0+1.3.281
    Checking getrandom v0.3.4
    Checking miniz_oxide v0.9.1
    Checking crc32fast v1.5.5
    Checking either v1.19.0
    Checking ttf-parser v0.25.1
    Checking foldhash v0.1.5
    Checking presser v0.3.1
    Checking strict-num v0.1.1
    Checking arrayref v0.3.9
    Checking fearless_simd v0.4.1
    Checking wgpu-naga-bridge v30.0.2
    Checking tiny-skia-path v0.11.4
    Checking hashbrown v0.15.5
    Checking owned_ttf_parser v0.25.1
    Checking flate2 v1.1.11
    Checking ahash v0.8.12
    Checking crossbeam-utils v0.8.23
    Checking calloop-wayland-source v0.3.0
    Checking gethostname v1.1.0
    Checking emath v0.37.0
    Checking ordered-float v5.5.1
    Checking fixedbitset v0.5.9
    Checking as-raw-xcb-connection v1.0.1
    Checking x11rb-protocol v0.13.2
    Checking ab_glyph_rasterizer v0.1.10
    Checking vello_common v0.2.0
    Checking renderdoc-sys v1.1.0
    Checking ab_glyph v0.2.32
    Checking petgraph v0.8.3
    Checking vello_cpu v0.2.0
    Checking ecolor v0.37.0
    Checking crossbeam-epoch v0.9.21
    Checking smithay-client-toolkit v0.19.2
    Checking unicode-general-category v1.1.0
    Checking serde_core v1.0.228
    Checking skrifa v0.44.0
    Checking gpu-allocator v0.28.0
    Checking wgpu-hal v30.0.2
    Checking harfrust v0.12.0
    Checking tiny-skia v0.11.4
    Checking nom v8.0.0
    Checking calloop v0.14.5
    Checking miniz_oxide v0.8.9
    Checking fdeflate v0.3.7
    Checking uuid v1.29.3
    Checking unicode-properties v0.1.5
    Checking self_cell v1.3.0
    Checking unicode-segmentation v1.13.3
    Checking pxfm v0.1.30
    Checking epaint_default_fonts v0.37.0
    Checking nohash-hasher v0.2.0
    Checking percent-encoding v2.3.2
    Checking epaint v0.37.0
    Checking tree_magic_mini v3.2.2
    Checking accesskit v0.25.2
    Checking png v0.18.1
    Checking calloop-wayland-source v0.4.1
    Checking sctk-adwaita v0.10.1
    Checking x11rb v0.13.2
    Checking wgpu-core-deps-windows-linux-android v30.0.2
    Checking crossbeam-deque v0.8.8
    Checking moxcms v0.8.1
    Checking x11-dl v2.21.0
    Checking itertools v0.15.0
    Checking wayland-protocols-plasma v0.3.12
    Checking wayland-protocols-misc v0.3.12
    Checking wayland-protocols-experimental v20250721.0.1
    Checking xkbcommon-dl v0.4.2
   Compiling serde_derive v1.0.228
    Checking os_pipe v1.2.3
    Checking dpi v0.1.2
    Checking byteorder-lite v0.1.0
    Checking smol_str v0.2.2
    Checking wl-clipboard-rs v0.9.5
    Checking image v0.25.10
    Checking smithay-client-toolkit v0.20.0
    Checking winit v0.30.13
    Checking egui v0.37.0
    Checking rayon-core v1.13.0
    Checking wgpu-core v30.0.2
    Checking serde v1.0.228
    Checking ryu v1.0.23
    Checking web-time v1.1.0
    Checking itoa v1.0.19
    Checking rustc-hash v2.1.3
    Checking type-map v0.5.1
    Checking serde_json v1.0.145
    Checking bincode v1.3.3
    Checking rayon v1.12.0
    Checking arboard v3.7.0
    Checking smithay-clipboard v0.7.3
    Checking glam v0.32.1
    Checking egui-winit v0.37.0
    Checking sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-export)
    Checking sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-core)
    Checking pollster v0.4.0
    Checking wgpu v30.0.2
    Checking egui-wgpu v0.37.0
    Checking sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
warning: variable does not need to be mutable
   --> crates/sbf-app/src/main.rs:146:13
    |
146 |         let mut child=Command::new(self.root.join("sensing/run-mac.sh"))
    |             ----^^^^^
    |             |
    |             help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

error[E0502]: cannot borrow `*screen.clicks` as mutable because it is also borrowed as immutable
    --> crates/sbf-app/src/main.rs:1012:31
     |
1011 | ...  for (i,p) in screen.clicks.marks.marks().iter().copied().enumerate(){
     |                   -------------------------------------------------------
     |                   |
     |                   immutable borrow occurs here
     |                   immutable borrow later used here
1012 | ...      ui.horizontal(|ui|{
     |                        ^^^^ mutable borrow occurs here
...
1023 | ...              if ui.small_button(format!("Hide {}",["A","B"][side])).clicked(){if let Err(e)=screen.clicks.mark_hidden(side,i){...
     |                                                                                                 ------------- second borrow occurs due to use of `*screen.clicks` in closure

For more information about this error, try `rustc --explain E0502`.
warning: `sbf-app` (bin "sbf-app") generated 1 warning
error: could not compile `sbf-app` (bin "sbf-app") due to 1 previous error; 1 warning emitted
```

## Final verification

Complete Rust workspace output: `engine/crates/sbf-app/results/cargo-test.txt`. Its exact summary lines are:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.25s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.05s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.69s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.66s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.85s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Total: 63 passed, zero failed. Complete sensing Python output: `e4-pytest.txt`:

```text
........................                                                 [100%]
24 passed in 0.14s
```

Launcher stub output: `e4-launcher.txt`:

```text
launcher: no-camera, camera pair, and missing value passed
launcher: preparation delegated to app passed
```

Screenshot mode: `e4-screenshot-run.txt` on AMD Radeon 8060S / RADV Vulkan. All four PNGs total 1,315,054 bytes (<5 MB):

- `screenshots-e4/calibration-half-clicked.png`: synthetic dual previews, numbered clicks partly complete, editable marks table.
- `screenshots-e4/calibration-result.png`: solved dual previews, green/red RMS, worst mark and reprojected crosses.
- `screenshots-e4/set-center-countdown.png`: large countdown over the 3D volume.
- `screenshots-e4/stored-center.png`: Dancer panel showing saved UTC time and room pelvis coordinates.

Release build: `e4-release-build.txt`. Timed eight-second Wayland window at 10 cm: `e4-release-window-10cm.txt`, 59.8–59.9 fps after startup (59.5 first report), within 5% of E2's 59 fps; expected timeout status 124. `bash -n sensing/run-mac.sh`, Python byte compilation, and `git diff --check` passed.

## Deviations and remaining hardware work

- No camera was opened, Swift was not built, and Metal/physical trackpad behaviour was not checked on studio. The coordinator and user must execute `tests/sensing/e4-manual.md` locally on the Mac, including preview resolution, calibration fit, source restart, and process cleanup.
- The manual protocol is in `tests/sensing/e4-manual.md` because worker ownership excludes `tests/manual/`; it was written during implementation rather than before it, a Section 7 process deviation.
- Several follow-on tests (slow helper preparation, hidden-mark subset, CLI dispatch) were added after their core path existed. The main separable paths have red-first tests, but those added checks did not themselves fail first.
- Normal Back/close waits up to two seconds for the TERM-then-KILL cleanup guarantee. Live camera responsiveness remains to be judged on the Mac.
- `Settings` also stores `center_set_at_utc` so the requested timestamp remains visible after restart; this extends the approved offset field without changing its placement semantics.
