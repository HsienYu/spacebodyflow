# E3 worker evidence report

## Outcome

Bottom transport bar, in-app camera selection/supervision/calibration, cached take list, export controls, and mouse/trackpad/keyboard navigation implemented in `sbf-app`. The Mac launcher now passes camera preselection and `SBF_ROOT` into the app and sets the engine working directory. No live camera or Mac Metal behavior was verified from studio.

## Verification

`CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo test --workspace` passed. Complete stdout and stderr: `cargo-test.txt`. The exact final runner summary lines are:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.05s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.58s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.11s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.61s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Total nonempty suites: 42 passed, 0 failed. There were 28 before E3. Launcher stub output (`e3-launcher-test.txt`):

```text
launcher: no-camera, camera pair, and missing value passed
launcher: preparation delegated to app passed
```

Supervisor stub tests from final workspace output:

```text
Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 8 tests
test failure_and_same_camera_guard ... ok
test drop_waits_for_forced_cleanup_of_term_ignoring_child ... ok
test drop_terminates_slow_camera_listing ... ok
test rapid_restart_never_overwrites_a_source_log ... ok
test missing_marks_can_be_copied_once ... ok
test slow_prepare_then_live_and_shell_metacharacters_remain_one_argument ... ok
test stop_and_drop_terminate_process_group ... ok
test opened_without_frames_times_out ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.05s
```

`cargo fmt --all` and `git diff --check` passed.

## Studio rendering and timing

Final Vulkan screenshot run: `e3-screenshot-run.txt`. The five PNGs are:

- `screenshots-e3/live-synthetic.png`: synthetic Live and bottom bar.

- `screenshots-e3/recording.png`: active red REC and elapsed timeline.

- `screenshots-e3/playback-middle.png`: playback halfway through a take, full-width scrub bar and transport.

- `screenshots-e3/input-error.png`: stubbed camera-source failure and expanded log tail.

- `screenshots-e3/export-result.png`: completed PLY export and result in the bar.

Combined PNG size: 2694219 bytes (< 5 MB). Screenshot data uses 20 cm spacing; no camera was opened.

Final release timing: `e3-release-window-10cm.txt`, built with `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300% cargo build --release -p sbf-app`. A timed eight-second Wayland window run at 10 cm reported 59.2 fps during startup, then 59.7-59.9 fps, within 5% of E2's 59 fps. The timing command ended with expected timeout exit 124.

## Deviations and remaining verification

- The earliest red runs failed to compile because APIs did not yet exist and therefore have no test-runner summary line; later assertion-red runs have the exact FAILED summary lines below.

- The process-group, calibration-output, and valid-take tests were added after the initial implementation of those paths, so those individual cases were not red first. Their final tests pass. The launcher preselection and working-directory corrections were red first.

- Sensing uses the pinned `libc` dependency already present in the lockfile to signal a whole Unix process group. Stop sends TERM immediately and schedules KILL after two seconds. App drop waits for those cleanup threads; camera listing is also isolated in a process group and terminated on exit.

- The Mac Metal screenshot and interactive trackpad gestures remain for the coordinator/user on the Mac. Live camera selection, calibration, and capture remain for the user's local Mac run.

## Failed runs in full

The following are the saved outputs for failed Rust runs during E3. Early compile-red runs have no final runner line. One preliminary camera-list stub test failed because its PID file was written in the process working directory; its log file was overwritten by the corrected red run. The observed failure excerpt from that first attempt is quoted below.

### Preliminary camera-list stub path failure (observed terminal output)

```text
     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 1 test
test drop_terminates_slow_camera_listing ... FAILED

failures:

---- drop_terminates_slow_camera_listing stdout ----

thread 'drop_terminates_slow_camera_listing' (2497654) panicked at crates/sbf-app/tests/sensing_e3.rs:177:65:
called `Result::unwrap()` on an `Err` value: Os { code: 2, kind: NotFound, message: "No such file or directory" }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    drop_terminates_slow_camera_listing

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 3.02s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-red.txt

```text
Running as unit: run-p2390969-i10766598.scope; invocation ID: 4c1e991025f146e48eabfd952d9b4512
   Compiling proc-macro2 v1.0.107
   Compiling unicode-ident v1.0.27
   Compiling quote v1.0.47
   Compiling cfg-if v1.0.5
   Compiling bitflags v2.13.2
   Compiling log v0.4.35
   Compiling once_cell v1.21.4
   Compiling smallvec v1.16.6
   Compiling libloading v0.8.9
   Compiling rustix v1.1.6
   Compiling pkg-config v0.3.34
   Compiling linux-raw-sys v0.12.1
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
   Compiling scoped-tls v1.0.1
   Compiling downcast-rs v1.2.1
   Compiling quick-xml v0.41.0
   Compiling wayland-client v0.31.15
   Compiling cfg_aliases v0.2.2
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
   Compiling rustix v0.38.44
   Compiling parking_lot v0.12.5
   Compiling raw-window-handle v0.6.2
   Compiling simd-adler32 v0.3.10
   Compiling thiserror v1.0.69
   Compiling rustc-hash v1.1.0
   Compiling naga-types v30.0.2
   Compiling polycool v0.4.0
   Compiling naga v30.0.2
   Compiling thiserror-impl v1.0.69
   Compiling wayland-protocols v0.32.13
   Compiling getrandom v0.3.4
   Compiling cursor-icon v1.2.0
   Compiling linux-raw-sys v0.4.15
   Compiling adler2 v2.0.1
   Compiling profiling v1.0.18
   Compiling xcursor v0.3.11
   Compiling unicode-width v0.2.3
   Compiling pin-project-lite v0.2.18
   Compiling tracing-core v0.1.36
   Compiling bit-vec v0.9.1
   Compiling ash v0.38.0+1.3.281
   Compiling crc32fast v1.5.5
   Compiling xkeysym v0.2.1
   Compiling version_check v0.9.5
   Compiling ahash v0.8.12
   Compiling tracing v0.1.44
   Compiling bit-set v0.10.0
   Compiling codespan-reporting v0.13.1
   Compiling wayland-cursor v0.31.14
   Compiling wayland-csd-frame v0.3.0
   Compiling half v2.7.1
   Compiling kurbo v0.13.1
   Compiling euclid v0.22.14
   Compiling color v0.3.3
   Compiling font-types v0.12.7
   Compiling memmap2 v0.9.12
   Compiling wayland-protocols-wlr v0.3.12
   Compiling spirv v0.4.0+sdk-1.4.341.0
   Compiling static_assertions v1.1.0
   Compiling linebender_resource_handle v0.1.1
   Compiling allocator-api2 v0.2.21
   Compiling slab v0.4.12
   Compiling crossbeam-utils v0.8.23
   Compiling calloop v0.13.0
   Compiling hashbrown v0.16.1
   Compiling peniko v0.6.1
   Compiling wgpu-types v30.0.2
   Compiling read-fonts v0.41.0
   Compiling guillotiere v0.7.0
   Compiling miniz_oxide v0.9.1
   Compiling wgpu-hal v30.0.2
   Compiling unicode-general-category v1.1.0
   Compiling fearless_simd v0.4.1
   Compiling arrayref v0.3.9
   Compiling serde_core v1.0.228
   Compiling smithay-client-toolkit v0.19.2
   Compiling crossbeam-epoch v0.9.21
   Compiling ttf-parser v0.25.1
   Compiling foldhash v0.1.5
   Compiling either v1.19.0
   Compiling presser v0.3.1
   Compiling strict-num v0.1.1
   Compiling gpu-allocator v0.28.0
   Compiling tiny-skia-path v0.11.4
   Compiling hashbrown v0.15.5
   Compiling owned_ttf_parser v0.25.1
   Compiling vello_common v0.2.0
   Compiling wgpu-naga-bridge v30.0.2
   Compiling flate2 v1.1.11
   Compiling calloop-wayland-source v0.3.0
   Compiling ordered-float v5.5.1
   Compiling gethostname v1.1.0
   Compiling emath v0.37.0
   Compiling x11-dl v2.21.0
   Compiling crossbeam-deque v0.8.8
   Compiling x11rb-protocol v0.13.2
   Compiling fixedbitset v0.5.9
   Compiling renderdoc-sys v1.1.0
   Compiling ab_glyph_rasterizer v0.1.10
   Compiling as-raw-xcb-connection v1.0.1
   Compiling ab_glyph v0.2.32
   Compiling petgraph v0.8.3
   Compiling ecolor v0.37.0
   Compiling vello_cpu v0.2.0
   Compiling tiny-skia v0.11.4
   Compiling skrifa v0.44.0
   Compiling harfrust v0.12.0
   Compiling x11rb v0.13.2
   Compiling calloop v0.14.5
   Compiling miniz_oxide v0.8.9
   Compiling fdeflate v0.3.7
   Compiling wgpu-core v30.0.2
   Compiling winit v0.30.13
   Compiling nom v8.0.0
   Compiling rayon-core v1.13.0
   Compiling epaint_default_fonts v0.37.0
   Compiling unicode-segmentation v1.13.3
   Compiling nohash-hasher v0.2.0
   Compiling self_cell v1.3.0
   Compiling percent-encoding v2.3.2
   Compiling uuid v1.29.3
   Compiling litrs v1.0.1
   Compiling smithay-client-toolkit v0.20.0
   Compiling serde v1.0.228
   Compiling pxfm v0.1.30
   Compiling unicode-properties v0.1.5
   Compiling epaint v0.37.0
   Compiling tree_magic_mini v3.2.2
   Compiling document-features v0.2.12
   Compiling moxcms v0.8.1
   Compiling accesskit v0.25.2
   Compiling png v0.18.1
   Compiling calloop-wayland-source v0.4.1
   Compiling sctk-adwaita v0.10.1
   Compiling wgpu-core-deps-windows-linux-android v30.0.2
   Compiling itertools v0.15.0
   Compiling wayland-protocols-misc v0.3.12
   Compiling wayland-protocols-experimental v20250721.0.1
   Compiling wayland-protocols-plasma v0.3.12
   Compiling xkbcommon-dl v0.4.2
   Compiling wgpu v30.0.2
   Compiling serde_derive v1.0.228
   Compiling os_pipe v1.2.3
   Compiling smol_str v0.2.2
   Compiling dpi v0.1.2
   Compiling serde_json v1.0.145
   Compiling byteorder-lite v0.1.0
   Compiling image v0.25.10
   Compiling wl-clipboard-rs v0.9.5
   Compiling egui v0.37.0
   Compiling itoa v1.0.19
   Compiling ryu v1.0.23
   Compiling web-time v1.1.0
   Compiling rustc-hash v2.1.3
   Compiling type-map v0.5.1
   Compiling rayon v1.12.0
   Compiling smithay-clipboard v0.7.3
   Compiling arboard v3.7.0
   Compiling bincode v1.3.3
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-core)
   Compiling egui-winit v0.37.0
   Compiling sbf-export v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-export)
   Compiling glam v0.32.1
   Compiling egui-wgpu v0.37.0
   Compiling pollster v0.4.0
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved imports `sbf_app::ViewCamera`, `sbf_app::ViewGesture`
 --> crates/sbf-app/tests/navigation_e3.rs:1:15
  |
1 | use sbf_app::{ViewCamera, ViewGesture};
  |               ^^^^^^^^^^  ^^^^^^^^^^^ no `ViewGesture` in the root
  |               |
  |               no `ViewCamera` in the root

error[E0432]: unresolved imports `sbf_app::TransportAction`, `sbf_app::TransportKey`, `sbf_app::key_action`, `sbf_app::parse_camera_list`, `sbf_app::list_takes`
 --> crates/sbf-app/tests/transport_e3.rs:1:25
  |
1 | use sbf_app::{AppState, TransportAction, TransportKey, key_action, parse_camera_list, list_takes};
  |                         ^^^^^^^^^^^^^^^  ^^^^^^^^^^^^  ^^^^^^^^^^  ^^^^^^^^^^^^^^^^^  ^^^^^^^^^^ no `list_takes` in the root
  |                         |                |             |           |
  |                         |                |             |           no `parse_camera_list` in the root
  |                         |                |             no `key_action` in the root
  |                         |                no `TransportKey` in the root
  |                         no `TransportAction` in the root

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "navigation_e3") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error[E0599]: no method named `transport_enabled` found for struct `AppState` in the current scope
 --> crates/sbf-app/tests/transport_e3.rs:7:17
  |
7 |     assert!(app.transport_enabled(TransportAction::Record));
  |                 ^^^^^^^^^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport_enabled` found for struct `AppState` in the current scope
 --> crates/sbf-app/tests/transport_e3.rs:8:18
  |
8 |     assert!(!app.transport_enabled(TransportAction::PlayPause));
  |                  ^^^^^^^^^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
 --> crates/sbf-app/tests/transport_e3.rs:9:9
  |
9 |     app.transport(TransportAction::Record).unwrap();
  |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:12:20
   |
12 |     let take = app.transport(TransportAction::Stop).unwrap().unwrap();
   |                    ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport_enabled` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:15:18
   |
15 |     assert!(!app.transport_enabled(TransportAction::Record));
   |                  ^^^^^^^^^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport_enabled` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:16:17
   |
16 |     assert!(app.transport_enabled(TransportAction::PlayPause));
   |                 ^^^^^^^^^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:17:9
   |
17 |     app.transport(TransportAction::PlayPause).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:19:9
   |
19 |     app.transport(TransportAction::Stop).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:23:9
   |
23 |     app.transport(TransportAction::End).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:25:9
   |
25 |     app.transport(TransportAction::StepForward).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:27:9
   |
27 |     app.transport(TransportAction::Start).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

error[E0599]: no method named `transport` found for struct `AppState` in the current scope
  --> crates/sbf-app/tests/transport_e3.rs:28:9
   |
28 |     app.transport(TransportAction::StepBack).unwrap();
   |         ^^^^^^^^^ method not found in `AppState`

Some errors have detailed explanations: E0432, E0599.
For more information about an error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "transport_e3") due to 13 previous errors
```

### e3-green-attempt.txt

```text
Running as unit: run-p2406069-i10830978.scope; invocation ID: 305ea897578e4008a3dc0c965df1cfdc
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.23s
     Running tests/navigation_e3.rs (target/debug/deps/navigation_e3-d63eee7ffbf234ae)

running 2 tests
test pixel_scroll_orbits_and_shift_scroll_pans ... ok
test navigation_gestures_and_clamps ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 3 tests
test slow_prepare_then_live_and_shell_metacharacters_remain_one_argument ... FAILED
test missing_marks_can_be_copied_once ... ok
test failure_and_same_camera_guard ... ok

failures:

---- slow_prepare_then_live_and_shell_metacharacters_remain_one_argument stdout ----

thread 'slow_prepare_then_live_and_shell_metacharacters_remain_one_argument' (2406692) panicked at crates/sbf-app/tests/sensing_e3.rs:29:5:
assertion `left == right` failed
  left: 0
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    slow_prepare_then_live_and_shell_metacharacters_remain_one_argument

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-green-attempt-2.txt

```text
Running as unit: run-p2409776-i10831102.scope; invocation ID: d5ab6418b62241979a0329f425133ab3
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0433]: cannot find `TopBottomPanel` in `egui`
   --> crates/sbf-app/src/main.rs:128:19
    |
128 |             egui::TopBottomPanel::bottom("transport").min_height(150.0).show(ctx, |ui| app.transport_bar(ui, Instant::now()));
    |                   ^^^^^^^^^^^^^^ could not find `TopBottomPanel` in `egui`

error[E0433]: cannot find `SidePanel` in `egui`
   --> crates/sbf-app/src/main.rs:129:19
    |
129 |             egui::SidePanel::left("controls").default_width(280.0).show(ctx, |ui| {
    |                   ^^^^^^^^^ could not find `SidePanel` in `egui`

error[E0433]: cannot find `TopBottomPanel` in `egui`
   --> crates/sbf-app/src/main.rs:724:19
    |
724 |             egui::TopBottomPanel::bottom("transport").min_height(150.0).show(ctx, |ui| self.transport_bar(ui, now));
    |                   ^^^^^^^^^^^^^^ could not find `TopBottomPanel` in `egui`

error[E0433]: cannot find `SidePanel` in `egui`
   --> crates/sbf-app/src/main.rs:725:19
    |
725 |             egui::SidePanel::left("controls").default_width(280.0).show(ctx, |ui| {
    |                   ^^^^^^^^^ could not find `SidePanel` in `egui`

error[E0599]: no method named `run` found for struct `egui::Context` in the current scope
   --> crates/sbf-app/src/main.rs:119:26
    |
119 |     let mut output = ctx.run(
    |                      ----^^^
    |
help: there is a method `run_ui` with a similar name
    |
119 |     let mut output = ctx.run_ui(
    |                             +++

error[E0599]: no method named `run` found for struct `egui::Context` in the current scope
   --> crates/sbf-app/src/main.rs:723:30
    |
723 |         let mut output = ctx.run(input, |ctx| {
    |                          ----^^^
    |
help: there is a method `run_ui` with a similar name
    |
723 |         let mut output = ctx.run_ui(input, |ctx| {
    |                                 +++

error[E0599]: no method named `wants_keyboard_input` found for struct `egui::Context` in the current scope
    --> crates/sbf-app/src/main.rs:1056:34
     |
1056 |                 if self.egui_ctx.wants_keyboard_input() { return; }
     |                                  ^^^^^^^^^^^^^^^^^^^^
     |
help: there is a method `egui_wants_keyboard_input` with a similar name
     |
1056 |                 if self.egui_ctx.egui_wants_keyboard_input() { return; }
     |                                  +++++

error[E0499]: cannot borrow `*self` as mutable more than once at a time
   --> crates/sbf-app/src/main.rs:541:55
    |
534 |                 if let Some(s) = &mut self.supervisor {
    |                                  -------------------- first mutable borrow occurs here
...
541 |                     if ui.button("Start").clicked() { self.start_cameras(); }
    |                                                       ^^^^ second mutable borrow occurs here
542 |                     if ui.button("Stop").clicked() { s.stop(); }
    |                                                      - first borrow later used here

Some errors have detailed explanations: E0433, E0499, E0599.
For more information about an error, try `rustc --explain E0433`.
error: could not compile `sbf-app` (bin "sbf-app") due to 8 previous errors
```

### e3-green-attempt-3.txt

```text
Running as unit: run-p2410596-i10739494.scope; invocation ID: d99692767e5147828ebaf55a6d769a65
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
warning: field `take_path` is never read
   --> crates/sbf-app/src/main.rs:339:5
    |
315 | struct App {
    |        --- field in this struct
...
339 |     take_path: String,
    |     ^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: unused return value of `Ui::button` that must be used
   --> crates/sbf-app/src/main.rs:133:103
    |
133 |                 ui.horizontal(|ui| { for label in ["+", "-", "Front", "Top", "Side", "Perspective"] { ui.button(label); } });
    |                                                                                                       ^^^^^^^^^^^^^^^^
    |
    = note: You should check if the user clicked this with `if ui.button(…).clicked() { … }
    = note: `#[warn(unused_must_use)]` (part of `#[warn(unused)]`) on by default
help: use `let _ = ...` to ignore the resulting value
    |
133 |                 ui.horizontal(|ui| { for label in ["+", "-", "Front", "Top", "Side", "Perspective"] { let _ = ui.button(label); } });
    |                                                                                                       +++++++

warning: `sbf-app` (bin "sbf-app") generated 2 warnings
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.98s
     Running tests/navigation_e3.rs (target/debug/deps/navigation_e3-d63eee7ffbf234ae)

running 2 tests
test navigation_gestures_and_clamps ... ok
test pixel_scroll_orbits_and_shift_scroll_pans ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 3 tests
test missing_marks_can_be_copied_once ... ok
test failure_and_same_camera_guard ... ok
test slow_prepare_then_live_and_shell_metacharacters_remain_one_argument ... FAILED

failures:

---- slow_prepare_then_live_and_shell_metacharacters_remain_one_argument stdout ----

thread 'slow_prepare_then_live_and_shell_metacharacters_remain_one_argument' (2410947) panicked at crates/sbf-app/tests/sensing_e3.rs:20:5:
expected Live, got Error: Sensing exited exit status: 0; Opened: A
fps_a=29
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    slow_prepare_then_live_and_shell_metacharacters_remain_one_argument

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.06s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-green-attempt-4.txt

```text
Running as unit: run-p2416158-i10771841.scope; invocation ID: 4082e3772e004538b71dec186718ec84
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0502]: cannot borrow `*self` as immutable because it is also borrowed as mutable
   --> crates/sbf-app/src/sensing.rs:135:20
    |
133 |         let Some(child) = &mut self.child else { return; };
    |                           --------------- mutable borrow occurs here
134 |         let status = child.try_wait();
135 |         let tail = self.log_tail();
    |                    ^^^^ immutable borrow occurs here
...
155 |             unsafe { libc::kill(-(child.id() as i32), libc::SIGTERM); }
    |                                   ----- mutable borrow later used here

error[E0499]: cannot borrow `*self` as mutable more than once at a time
   --> crates/sbf-app/src/sensing.rs:148:124
    |
133 | ...e(child) = &mut self.child else { return; };
    |               --------------- first mutable borrow occurs here
...
148 | ... self.phase = SourcePhase::Error; self.message = format!("No fps_a= within 20 seconds of Opened:; {tail}"); self.stop_process();
    |                                                                                                                ^^^^ second mutable borrow occurs here
...
155 | ...afe { libc::kill(-(child.id() as i32), libc::SIGTERM); }
    |                       ----- first borrow later used here

Some errors have detailed explanations: E0499, E0502.
For more information about an error, try `rustc --explain E0499`.
error: could not compile `sbf-app` (lib) due to 2 previous errors
```

### e3-green-attempt-5.txt

```text
Running as unit: run-p2416323-i10802230.scope; invocation ID: 30fc75122b9045fb809a735cb63cac64
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.75s
     Running tests/navigation_e3.rs (target/debug/deps/navigation_e3-d63eee7ffbf234ae)

running 2 tests
test pixel_scroll_orbits_and_shift_scroll_pans ... ok
test navigation_gestures_and_clamps ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 5 tests
test missing_marks_can_be_copied_once ... ok
test failure_and_same_camera_guard ... ok
test stop_and_drop_terminate_process_group ... FAILED
test slow_prepare_then_live_and_shell_metacharacters_remain_one_argument ... ok
test opened_without_frames_times_out ... ok

failures:

---- stop_and_drop_terminate_process_group stdout ----

thread 'stop_and_drop_terminate_process_group' (2416991) panicked at crates/sbf-app/tests/sensing_e3.rs:75:79:
called `Result::unwrap()` on an `Err` value: Os { code: 2, kind: NotFound, message: "No such file or directory" }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    stop_and_drop_terminate_process_group

test result: FAILED. 4 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 20.03s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-transport-red-2.txt

```text
Running as unit: run-p2424019-i10858773.scope; invocation ID: 12053a59faaf43dc8778ab3e35610fa1
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.17s
     Running tests/transport_e3.rs (target/debug/deps/transport_e3-b59be89740a73f8c)

running 1 test
test transport_record_stop_and_playback_controls ... FAILED

failures:

---- transport_record_stop_and_playback_controls stdout ----

thread 'transport_record_stop_and_playback_controls' (2424097) panicked at crates/sbf-app/tests/transport_e3.rs:11:5:
assertion failed: !app.transport_enabled(TransportAction::Record)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    transport_record_stop_and_playback_controls

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test transport_e3`
```

### e3-pair-red.txt

```text
Running as unit: run-p2442660-i10859532.scope; invocation ID: 33a5d07f78ae459299aa2e2588d5d61b
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0599]: no method named `pair_fps` found for struct `SensingSupervisor` in the current scope
  --> crates/sbf-app/tests/sensing_e3.rs:38:18
   |
38 |     assert_eq!(s.pair_fps(), Some(28.5));
   |                  ^^^^^^^^ method not found in `SensingSupervisor`

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-app` (test "sensing_e3") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

### e3-take-label-red.txt

```text
Running as unit: run-p2456076-i10879372.scope; invocation ID: 38f6b4365a344d4188d87a5b759233c1
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.72s
     Running tests/transport_e3.rs (target/debug/deps/transport_e3-b59be89740a73f8c)

running 1 test
test takes_are_newest_first_and_bad_files_stay_visible ... FAILED

failures:

---- takes_are_newest_first_and_bad_files_stay_visible stdout ----

thread 'takes_are_newest_first_and_bad_files_stay_visible' (2456746) panicked at crates/sbf-app/tests/transport_e3.rs:66:5:
assertion failed: entries[0].label.contains("22:00:00")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    takes_are_newest_first_and_bad_files_stay_visible

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-app --test transport_e3`
```

### e3-log-collision-red.txt

```text
Running as unit: run-p2479850-i10780459.scope; invocation ID: a1335b7719bc44fcad6104a9f18e6ec7
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.21s
     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 1 test
test rapid_restart_never_overwrites_a_source_log ... FAILED

failures:

---- rapid_restart_never_overwrites_a_source_log stdout ----

thread 'rapid_restart_never_overwrites_a_source_log' (2479929) panicked at crates/sbf-app/tests/sensing_e3.rs:152:5:
assertion `left != right` failed
  left: "/tmp/sbf-e3-sensing-2479928-rapid_restart_never_overwrites_a_source_log/engine/logs/sensing-1795209974Z.log"
 right: "/tmp/sbf-e3-sensing-2479928-rapid_restart_never_overwrites_a_source_log/engine/logs/sensing-1795209974Z.log"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    rapid_restart_never_overwrites_a_source_log

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-drop-cleanup-red.txt

```text
Running as unit: run-p2493590-i10908590.scope; invocation ID: 7e4e650491f14f559a6cbc1e1b2a9124
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.27s
     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 1 test
test drop_waits_for_forced_cleanup_of_term_ignoring_child ... FAILED

failures:

---- drop_waits_for_forced_cleanup_of_term_ignoring_child stdout ----

thread 'drop_waits_for_forced_cleanup_of_term_ignoring_child' (2493678) panicked at crates/sbf-app/tests/sensing_e3.rs:166:5:
assertion failed: !process_running(parent)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    drop_waits_for_forced_cleanup_of_term_ignoring_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

### e3-list-drop-red.txt

```text
Running as unit: run-p2500595-i10825090.scope; invocation ID: 6a0644fd64884daf81cbe10aa8732f36
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.25s
     Running tests/sensing_e3.rs (target/debug/deps/sensing_e3-8d09f8e1bc91ac7c)

running 1 test
test drop_terminates_slow_camera_listing ... FAILED

failures:

---- drop_terminates_slow_camera_listing stdout ----

thread 'drop_terminates_slow_camera_listing' (2500674) panicked at crates/sbf-app/tests/sensing_e3.rs:180:5:
assertion failed: !process_running(parent)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    drop_terminates_slow_camera_listing

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-app --test sensing_e3`
```

The two launcher red runs exited 1 at a silent `grep` under `set -e`; `e3-launcher-red.txt` and `e3-launcher-cwd-red.txt` are empty because the script printed no failure text. The final launcher run passed.
