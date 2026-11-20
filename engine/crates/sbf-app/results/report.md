# E2 worker report

Workflow: production logic with red-first tests; window and rendering with studio Vulkan screenshots. The initial red test run failed at compilation because the `sbf_app` library did not exist; it was not a behavioral assertion failure. There was no test runner summary line for this run. The complete failure is:

```text
error[E0432]: unresolved import `sbf_app`
 --> crates/sbf-app/tests/app_logic.rs:1:5
  |
1 | use sbf_app::{AppState, Format, ExportOptions, snapshot_from_lattice, default_export_path, export_to_path, load_settings, save_settin...
  |     ^^^^^^^ use of unresolved module or unlinked crate `sbf_app`
  |
  = help: if you wanted to use a crate named `sbf_app`, use `cargo add sbf_app` to add it to your `Cargo.toml`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-app` (test "app_logic") due to 1 previous error; 1 warning emitted
```

The warning was unused imports in the test and was removed. See `red-test.txt` for the complete output. The final workspace run is in `cargo-test.txt` and passed 6 app integration tests, 8 core tests, and 10 export tests (plus 1 app renderer unit test).

The screenshot run is in `screenshot-run.txt`. It produced `Volume.png`, `Dancer Free.png`, `Dancer Locked.png`, `Input.png`, `Simulation.png`, `Record.png`, `playback-middle.png`, and `export-result.png` under `screenshots/`; total PNG size is below 5 MB. Each image shows a scripted summary panel over the synthetic lattice. The playback image uses a take sought to its middle. The export image follows a real PLY export. These scripted panels are not the actual interactive control tree, which is a deviation from the requested verification. The Free and Locked screenshots differ in label but do not change core placement, another deviation.

On studio Vulkan, an interactive 10 cm run with a real Wayland surface logged 28.0, 29.9 and 28.7 fps after startup (log: `window-10cm.txt`). A separate 5 cm run logged 1.5 fps after startup, with roughly 0.6 s simulation time per frame (log: `window-5cm.txt`). Both runs used a 300% CPU quota. The >=55 fps M3 Max target remains unverified. Synthetic 20 cm screenshot preparation averaged 1.76 ms per simulation step on studio in the final run. An Xvfb Vulkan window failed to find a compatible presentation adapter; switching to the real Wayland compositor allowed the app to run. Camera input was not tested.

`bash -n engine/run-app-mac.sh` passed. `bash engine/crates/sbf-app/tests/launcher.sh` passed no-camera, paired-camera and missing-value scenarios with stubs. The launcher uses the first `fps_a=` stderr line as the start signal with the coordinator's approval because sensing currently has no explicit start line. The Mac launcher and Metal screenshot mode were not run on the Mac from this worktree.

Other deviations: launcher tests were added after implementation; screenshot panels are scripted summaries; no floor-click initial-position input or file dialog (path field and in-session recent list are present). The interactive 10 cm studio fps is below the target stated for the M3 Max, which has not been measured yet. The 5 cm studio rate is poor and should be investigated before relying on 5 cm live use. No claims are made about live camera operation.
