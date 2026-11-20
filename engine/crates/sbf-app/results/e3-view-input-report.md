# E3 view input follow-up

Branch: `e3-fix-view-input` (commit recorded in worker completion).

## Changes

- Routed mouse and trackpad view input through an egui view widget, with Shift required for trackpad orbit and pinch zoom, and Shift+Option for trackpad pan. Removed the ignored winit pointer handlers. The view buttons remain clickable and panel or bar gestures are excluded.
- Converted an uncalibrated camera source error into `Camera not calibrated: press Calibrate`, keeping the source log tail for inspection.
- Moved the Swift 720p session preset after the input is added, guarded it with `canSetSessionPreset`, and logged the actual dimensions of the first delivered frame.

## Red evidence, complete failures

### e3-view-input-red.txt

```text
Running as unit: run-p2600921-i11000319.scope; invocation ID: a2b8b22550254aa8b795195c7f6754dd
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::draw_view_controls`
 --> crates/sbf-app/tests/view_input_e3.rs:2:27
  |
2 | use sbf_app::{ViewCamera, draw_view_controls};
  |                           ^^^^^^^^^^^^^^^^^^ no `draw_view_controls` in the root

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "view_input_e3") due to 1 previous error
```

### e3-calibration-status-red.txt

```text
Running as unit: run-p2601234-i11011174.scope; invocation ID: d85a5aaa44914252a303b5d407c1b371
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.19s
     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 1 test
test uncalibrated_source_gives_an_in_app_action ... FAILED

failures:

---- uncalibrated_source_gives_an_in_app_action stdout ----

thread 'uncalibrated_source_gives_an_in_app_action' (2601314) panicked at crates/sbf-app/tests/sensing_e3.rs:79:5:
assertion failed: s.message().contains("Camera not calibrated: press Calibrate")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    uncalibrated_source_gives_an_in_app_action

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-view-input-attempt.txt

```text
Running as unit: run-p2602970-i11051451.scope; invocation ID: e8c869a76fda427483334fce280516f7
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
warning: use of deprecated method `egui::Ui::id`: Renamed to `Ui::scope_id`
   --> crates/sbf-app/src/lib.rs:303:41
    |
303 |     let response = ui.interact(view, ui.id().with("view-navigation"), egui::Sense::click_and_drag());
    |                                         ^^
    |
    = note: `#[warn(deprecated)]` on by default

warning: `sbf-app` (lib) generated 1 warning
warning: unused import: `ModifiersState`
  --> crates/sbf-app/src/main.rs:23:21
   |
23 |     keyboard::{Key, ModifiersState, NamedKey},
   |                     ^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sbf-app` (bin "sbf-app") generated 1 warning (run `cargo fix --bin "sbf-app" -p sbf-app` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.97s
     Running tests/view_input_e3.rs (target/debug/deps/view_input_e3-9f56d6829a33dba4)

running 3 tests
test pinch_needs_shift_and_panels_and_buttons_do_not_navigate ... FAILED
test trackpad_needs_shift_and_option_changes_orbit_to_pan ... FAILED
test primary_drag_orbits_secondary_and_modifier_drag_pan ... FAILED

failures:

---- pinch_needs_shift_and_panels_and_buttons_do_not_navigate stdout ----

thread 'pinch_needs_shift_and_panels_and_buttons_do_not_navigate' (2603543) panicked at /home/uglycat/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/epaint-0.37.0/src/textures.rs:337:9:
Dropped TexturesDelta with 1 unapplied deltas. Deltas need to be handled. If you want to drop this intentionally call `clear` before dropping.
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- trackpad_needs_shift_and_option_changes_orbit_to_pan stdout ----

thread 'trackpad_needs_shift_and_option_changes_orbit_to_pan' (2603545) panicked at /home/uglycat/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/epaint-0.37.0/src/textures.rs:337:9:
Dropped TexturesDelta with 1 unapplied deltas. Deltas need to be handled. If you want to drop this intentionally call `clear` before dropping.

---- primary_drag_orbits_secondary_and_modifier_drag_pan stdout ----

thread 'primary_drag_orbits_secondary_and_modifier_drag_pan' (2603544) panicked at /home/uglycat/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/epaint-0.37.0/src/textures.rs:337:9:
Dropped TexturesDelta with 1 unapplied deltas. Deltas need to be handled. If you want to drop this intentionally call `clear` before dropping.


failures:
    pinch_needs_shift_and_panels_and_buttons_do_not_navigate
    primary_drag_orbits_secondary_and_modifier_drag_pan
    trackpad_needs_shift_and_option_changes_orbit_to_pan

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test view_input_e3`
```

### e3-view-input-attempt-2.txt

```text
Running as unit: run-p2603861-i11007396.scope; invocation ID: c8a6609bc8f24927abac6611e40d9610
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.54s
     Running tests/view_input_e3.rs (target/debug/deps/view_input_e3-9f56d6829a33dba4)

running 3 tests
test trackpad_needs_shift_and_option_changes_orbit_to_pan ... ok
test primary_drag_orbits_secondary_and_modifier_drag_pan ... ok
test pinch_needs_shift_and_panels_and_buttons_do_not_navigate ... FAILED

failures:

---- pinch_needs_shift_and_panels_and_buttons_do_not_navigate stdout ----

thread 'pinch_needs_shift_and_panels_and_buttons_do_not_navigate' (2604423) panicked at crates/sbf-app/tests/view_input_e3.rs:82:5:
assertion `left == right` failed
  left: 47.5
 right: 35.0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pinch_needs_shift_and_panels_and_buttons_do_not_navigate

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test view_input_e3`
```

The first view run failed to compile because the production routing function did not yet exist. The two later view failures came from the headless test harness: egui texture deltas needed clearing, and the test side panel needed its intended 280 px width. These harness problems were corrected before the green run. The view focus check passed on its first run; its log file was labeled `red` in error and is not counted as red evidence.

## Final verification

Full workspace output: `cargo-test.txt`. Exact summary lines:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.06s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.60s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.10s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.99s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

There were 47 passing tests across the workspace and no failures. `e3-view-input-green.txt` shows four routing tests passing. `e3-calibration-status-green.txt` shows the uncalibrated-source stub test passing. `e3-fix-launcher.txt` shows the two launcher stub groups passing:

```text
launcher: no-camera, camera pair, and missing value passed
launcher: preparation delegated to app passed
```

Vulkan screenshot run: `e3-fix-screenshot-run.txt`. The five refreshed PNGs under `screenshots-e3/` are `live-synthetic.png` (bottom bar and view hint), `recording.png` (active REC), `playback-middle.png` (mid-take scrub and transport), `input-error.png` (source error and log tail), and `export-result.png` (completed export). Total PNG size remains under 5 MB.

Release build at 10 cm: `e3-fix-release-window-10cm.txt`, with 59.7–59.8 fps after startup, within 5% of E2's 59 fps. The timed run exited with expected timeout status 124.

## Deviations and manual checks

`swiftc` is unavailable on studio, and no live camera was opened; the Swift code and delivered resolution require the coordinator's Mac build and the user's live-camera trial. Metal rendering and physical trackpad feel likewise remain for the Mac check. No files outside the assigned app and Swift capture source were edited.
