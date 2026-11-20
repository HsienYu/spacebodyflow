# E5 storage report

Branch: `e5-storage` from local main `b050622`.

## Work

The app now resolves a user data folder (default `~/Documents/SpaceBodyFlow`, config and environment override supported), validates it, and saves settings, takes, exports, and sensing/preview logs there. Settings exposes the folder path, Apply, and Open in Finder/Open folder. On startup the app copies legacy settings once; old takes remain selectable and can be imported without overwriting same-name files. Relative export destinations resolve under the data folder, and Open/Show commands pass paths as single arguments without a shell.

## Red tests

The first test run included one test-type typo (corrected before implementation); the missing storage API was the intended red. Later red runs verified the missing settings preservation and export destination API before those were implemented.

The first integration build also failed while the screenshot entry point was declared but not yet implemented; the complete diagnostic observed was:

```text
error[E0425]: cannot find function `screenshots_e5` in this scope
   --> crates/sbf-app/src/main.rs:46:16
    |
 46 |         return screenshots_e5(PathBuf::from(&args[2]));
    |                ^^^^^^^^^^^^^^
...
580 | fn screenshots_e4(dir: PathBuf) -> Result<(), String> {
    | ----------------------------------------------------- similarly named function `screenshots_e4` defined here
    |
help: a function with a similar name exists
    |
 46 -         return screenshots_e5(PathBuf::from(&args[2]));
 46 +         return screenshots_e4(PathBuf::from(&args[2]));
    |

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sbf-app` (bin "sbf-app") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

### `storage-e5-red.txt`

```text
Running as unit: run-p2765160-i11146608.scope; invocation ID: 58c4bbcc019c45adb88eec66672a8f2f
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0432]: unresolved import `sbf_app::storage`
 --> crates/sbf-app/tests/storage_e5.rs:1:14
  |
1 | use sbf_app::storage::{
  |              ^^^^^^^ could not find `storage` in `sbf_app`

error[E0308]: mismatched types
   --> crates/sbf-app/tests/storage_e5.rs:101:63
    |
101 |     assert_eq!(mac.get_args().collect::<Vec<_>>(), vec!["-R", path.as_os_str()]);
    |                                                               ^^^^^^^^^^^^^^^^ expected `&str`, found `&OsStr`
    |
    = note: expected reference `&str`
               found reference `&OsStr`

Some errors have detailed explanations: E0308, E0432.
For more information about an error, try `rustc --explain E0308`.
error: could not compile `sbf-app` (test "storage_e5") due to 2 previous errors
```

### `storage-e5-red-followup.txt`

```text
Running as unit: run-p2790185-i11165313.scope; invocation ID: 36ba893f59764826bcc8212ffcd6e8e6
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0599]: no method named `save_settings_if_missing` found for struct `DataStore` in the current scope
  --> crates/sbf-app/tests/storage_e5.rs:74:19
   |
74 |     assert!(store.save_settings_if_missing(b"current settings").unwrap());
   |                   ^^^^^^^^^^^^^^^^^^^^^^^^ method not found in `DataStore`

error[E0599]: no method named `save_settings_if_missing` found for struct `DataStore` in the current scope
  --> crates/sbf-app/tests/storage_e5.rs:75:20
   |
75 |     assert!(!store.save_settings_if_missing(b"new settings").unwrap());
   |                    ^^^^^^^^^^^^^^^^^^^^^^^^ method not found in `DataStore`

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-app` (test "storage_e5") due to 2 previous errors
```

### `storage-e5-red-export.txt`

```text
Running as unit: run-p2795523-i11224151.scope; invocation ID: 01d4feda3c204825bbc7a4f33801d52f
   Compiling sbf-app v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e3-transport/engine/crates/sbf-app)
error[E0599]: no method named `export_destination` found for struct `DataStore` in the current scope
   --> crates/sbf-app/tests/storage_e5.rs:125:22
    |
125 |     assert_eq!(store.export_destination("custom.ply").unwrap(), home.join("new place/exports/custom.ply"));
    |                      ^^^^^^^^^^^^^^^^^^ method not found in `DataStore`

error[E0599]: no method named `export_destination` found for struct `DataStore` in the current scope
   --> crates/sbf-app/tests/storage_e5.rs:126:22
    |
126 |     assert_eq!(store.export_destination(&home.join("outside.ply").display().to_string()).unwrap(), home.join("outside.ply"));
    |                      ^^^^^^^^^^^^^^^^^^ method not found in `DataStore`

error[E0599]: no method named `export_destination` found for struct `DataStore` in the current scope
   --> crates/sbf-app/tests/storage_e5.rs:127:19
    |
127 |     assert!(store.export_destination("../outside.ply").unwrap_err().contains(".."));
    |                   ^^^^^^^^^^^^^^^^^^ method not found in `DataStore`

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-app` (test "storage_e5") due to 3 previous errors
```

## Final tests

Full output: `cargo-test.txt`. The workspace has 69 passing tests (63 before E5 plus 6 new tests), zero failures. Verbatim final summary lines:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.25s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.06s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.65s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.16s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.11s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The focused E5 test run is in `storage-e5-green.txt`:

```text
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
```

Launcher stub output (`e5-launcher.txt`):

```text
launcher: no-camera, camera pair, and missing value passed
launcher: preparation delegated to app passed
```

## Screenshots and performance

`--screenshot-e5` ran on studio with the AMD Radeon 8060S RADV Vulkan adapter (`screenshots-e5.txt`). PNG total: 1,097,243 bytes, under 5 MB.

- `screenshots-e5/settings-data-folder.png`: Settings shows current folder, editable path, Apply, Open folder, and sensing setup location.
- `screenshots-e5/old-location-take.png`: take selector shows a selected "Old location" take with the full path and import/reveal buttons. The popup itself is closed in the screenshot.

The final release build output is in `e5-release-build.txt`. The final 10 cm, 226,981-dot, 300% CPU quota Wayland/Vulkan run is in `e5-release-window-10cm.txt`: 59.1 fps first second, 59.8–59.9 fps thereafter, within 5% of E2's 59 fps. The eight-second timed run ended with the expected timeout exit 124.

## Deviations and limits

- One initial test file had a Rust assertion type error alongside the intended missing-module failure; it was fixed before implementing the module.
- The sensing log path and window wiring were verified with a stub and screenshots, but their tests were added after the first implementation pass rather than red first.
- The old-take screenshot shows the selected entry in the closed selector. Attempts to capture the opened egui popup in headless mode produced clipped text, so the final screenshot uses the readable selected state.
- Open in Finder, Mac Metal rendering, and live camera behaviour were not tested on studio. They require the coordinator or user on the Mac. No camera or Swift build was attempted.

No files outside the E5 ownership were changed. No dependency was added, and no push was made.
