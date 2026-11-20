# E2 worker report and follow-up

The app window, state and export logic, Mac launcher, bounded simulation catch-up, tests, and screenshot mode are in this branch. Production logic uses Rust integration tests; GPU rendering is checked with studio Vulkan screenshots. Mac Metal and live-camera behavior remain for the coordinator and user.

## Tests

The original E2 red run was a compile failure (`red-test.txt`): `error[E0432]: unresolved import sbf_app`; the test runner produced no summary line. The follow-up red run (`followup-red.txt`) also failed before a runner summary, with the full errors below:

```text
error[E0425]: cannot find function `step_budget` in crate `sbf_app`
  --> crates/sbf-app/tests/app_logic.rs:93:22
   |
93 |     let b = sbf_app::step_budget(0.0, 0.1);
   |                      ^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `step_budget` in crate `sbf_app`
  --> crates/sbf-app/tests/app_logic.rs:97:22
   |
97 |     let b = sbf_app::step_budget(0.0, 0.008);
   |                      ^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `step_budget` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:100:22
    |
100 |     let b = sbf_app::step_budget(b.remaining_seconds, 0.009);
    |                      ^^^^^^^^^^^ not found in `sbf_app`

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sbf-app` (test "app_logic") due to 3 previous errors
```

The final `cargo test --workspace` full output is in `cargo-test.txt`. Its nonempty suite summary lines are:

```text
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.13s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.60s
```

The other six targets reported `0 passed; 0 failed` (see the full output file). `bash -n engine/run-app-mac.sh` passed. `bash engine/crates/sbf-app/tests/launcher.sh` passed no-camera, paired-camera, missing-value, and a 30-second preparation delay (`launcher-test.txt`). The delay test failed under the prior launcher (`launcher-red.txt`): it printed `Sensing did not start within 20 seconds` before the camera opened. The launcher now waits up to 10 minutes for `Opened:`, printing a preparation line every 10 seconds, and then waits 20 seconds for `fps_a=` on stderr. This uses the coordinator-approved start signal because sensing has no explicit streaming line.

## Studio release performance

The exact commands are at the top of `release-window-10cm.txt` and `release-window-5cm.txt`. Both used `timeout 8s env -u DISPLAY WAYLAND_DISPLAY=wayland-1 systemd-run --user --scope -p CPUQuota=300% engine/target/release/sbf-app --spacing <metres>` after `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo build --release --manifest-path engine/Cargo.toml -p sbf-app`.

- Studio AMD Radeon 8060S Vulkan, 10 cm: 59.4–59.9 fps across seven one-second reports; simulation ratio 0.99–1.01.
- Studio AMD Radeon 8060S Vulkan, 5 cm: 52.1 fps during startup, then 55.5–55.8 fps; simulation ratio 0.99–1.01.

Earlier debug-build measurements of roughly 29 fps and 1.5 fps were not representative of the release binary. The Mac M3 Max target remains to be measured on the Mac. The catch-up policy permits two steps per frame and drops excess elapsed time; the UI displays the achieved simulation-time ratio and warns when behind real time. Takes recorded while behind real time play faster than the real performance because take time is step count / 60.

## Screenshots

`--screenshot` uses the actual `App::panels` UI code, a synthetic room-space pose, a recorded take sought to its midpoint, and a real PLY export. The four PNGs in `results/screenshots/` total less than 5 MB:

- `live-free.png`: all Live sections expanded, Free placement, dancer at approximately (4.1, 1.0, 3.7) m.
- `live-locked.png`: all Live sections expanded, Locked placement, dancer at (3.0, 1.0, 3.0) m.
- `playback-middle.png`: Timeline open at 1.00 s in a 2.00 s take; recorded dancer and lattice shown.
- `export-result.png`: Export controls open after a real PLY export, with 91 displaced dots, 91 vertices, 0 triangles and 2,746 bytes shown (out of 29,791 lattice dots); dancer hidden in the view.

The screenshot run's output is `screenshot-run.txt`. Visual inspection confirmed the actual controls and distinct Free and Locked dancer positions. Screenshot mode uses 20 cm spacing to keep the PNGs small; interactive release performance was measured separately at 10 cm and 5 cm.

## Deviations and remaining verification

The first original E2 red run was a compile error, not a behavioral assertion failure. The launcher tests were written after its first implementation, while the 30-second preparation case and step-budget test were red first. Floor clicking and a file dialog are absent; numeric initial position and a take path field with recent-takes list satisfy the alternate paths in the spec. Mac launcher execution, Metal rendering, and camera use were not verified from studio.

## Export defaults and status follow-up

The screenshot discrepancy came from screenshot mode explicitly changing `displaced_only` to false while displaying the UI default checkbox as checked; the real option value was `None`, but the UI rendered that as zero. Screenshot mode now exports with the actual UI options. The UI now displays the export crate defaults at 20 cm spacing as Threshold 0.020 m, Cube edge 0.050 m, and Surface radius 0.300 m. Their option fields remain `None` until edited, so the export crate applies its own defaults. The screenshot export uses the same UI options as an interactive export: Displaced only is checked, and 91 of 29,791 dots were selected. Source space, dancer position and packet age now have plain English labels rather than Rust Debug output; missing input says `no input`, missing position says `no dancer`, and missing packet age says `no packet`.

Two new integration tests were red first. Neither red run reached a test runner summary line because the required API did not yet exist. The complete failed outputs are in `default-export-red.txt` and `status-red.txt`; their compiler errors are quoted here:

```text
[default-export-red.txt]
error[E0599]: no associated function or constant named `ui_defaults` found for struct `ExportOptions` in the current scope
   --> crates/sbf-app/tests/app_logic.rs:114:43
    |
114 |     let (options, shown) = ExportOptions::ui_defaults(snapshot.spacing_m);
    |                                           ^^^^^^^^^^^ associated function or constant not found in `ExportOptions`
    |
help: there is an associated function `default` with a similar name
   --> /rustc/48a229ceaefd4985c50990b14116b6d856af0985/library/core/src/default.rs:139:4

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-app` (test "app_logic") due to 1 previous error

[status-red.txt]
error[E0425]: cannot find function `input_space_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:127:25
    |
127 |     assert_eq!(sbf_app::input_space_label(Some(Space::Room)), "room");
    |                         ^^^^^^^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `input_space_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:128:25
    |
128 |     assert_eq!(sbf_app::input_space_label(None), "no input");
    |                         ^^^^^^^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `dancer_position_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:129:25
    |
129 |     assert_eq!(sbf_app::dancer_position_label(Some([4.1, 1.0, 3.6999998])), "x 4.10 m, y 1.00 m, z 3.70 m");
    |                         ^^^^^^^^^^^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `dancer_position_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:130:25
    |
130 |     assert_eq!(sbf_app::dancer_position_label(None), "no dancer");
    |                         ^^^^^^^^^^^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `packet_age_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:131:25
    |
131 |     assert_eq!(sbf_app::packet_age_label(Some(std::time::Duration::from_millis(1234))), "1.23 s");
    |                         ^^^^^^^^^^^^^^^^ not found in `sbf_app`

error[E0425]: cannot find function `packet_age_label` in crate `sbf_app`
   --> crates/sbf-app/tests/app_logic.rs:132:25
    |
132 |     assert_eq!(sbf_app::packet_age_label(None), "no packet");
    |                         ^^^^^^^^^^^^^^^^ not found in `sbf_app`

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sbf-app` (test "app_logic") due to 6 previous errors
warning: build failed, waiting for other jobs to finish...

```

The final workspace runner output is `cargo-test.txt`; its nonempty suite summary lines above reflect the current 1, 9, 8, and 10 passing tests. The four current PNGs are `live-free.png`, `live-locked.png`, `playback-middle.png`, and `export-result.png` at 3.6 MB total. The screenshot mode uses a scripted room-space pose and 20 cm spacing; Mac Metal and camera verification remain open.
