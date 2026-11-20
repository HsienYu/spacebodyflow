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
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.56s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 25.31s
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
- `export-result.png`: Export controls open after a real PLY export, with 29,791 dots, 29,791 vertices, 0 triangles and 834,349 bytes shown; dancer hidden in the view.

The screenshot run's output is `screenshot-run.txt`. Visual inspection confirmed the actual controls and distinct Free and Locked dancer positions. Screenshot mode uses 20 cm spacing to keep the PNGs small; interactive release performance was measured separately at 10 cm and 5 cm.

## Deviations and remaining verification

The first original E2 red run was a compile error, not a behavioral assertion failure. The launcher tests were written after its first implementation, while the 30-second preparation case and step-budget test were red first. Floor clicking and a file dialog are absent; numeric initial position and a take path field with recent-takes list satisfy the alternate paths in the spec. Mac launcher execution, Metal rendering, and camera use were not verified from studio.
