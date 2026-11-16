# Lattice viewer worker report

Outcome: succeeded as a time-boxed prototype spike. Commit: `1804dcecf11c6b6cc48e56bc834c8852980bed58` on `spike/lattice-viewer`. The worktree was clean after commit, and there was no push or merge.

## Verification

- `systemd-run --user --scope -p CPUQuota=600% cargo test --release --manifest-path experiments/lattice-viewer/Cargo.toml`
- Complete output: `experiments/lattice-viewer/results/test-studio.txt` (committed).
- Verbatim final line: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- Failures: none. The compiler warned that parsed `frame` and `t_send_ns` fields are currently unused.
- `cargo fmt --check` passed. The shell launcher passed `bash -n`. `git diff --cached --check` passed before commit. The git hook scanned the commit and reported no leaks.
- Lattice-bench was not modified, so its existing tests were not rerun for this spike.

## Screenshots and measured performance

The following exact commands produced the two committed 1600 × 900 PNGs after 180 steps, or 3 seconds of simulated motion, at 10 cm spacing (226,981 dots):

```sh
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-10cm.png --frames 180 --spacing 0.1 --mode bounce
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/persist-10cm.png --frames 180 --spacing 0.1 --mode persist
```

On the studio AMD Radeon 8060S Vulkan adapter under the 600% CPU quota: bounce mean simulation step 0.513 ms, CPU render submission 1.378 ms, maximum displacement 1.391 m, total wall 0.226 s; persist 0.458 ms, 1.354 ms, 2.411 m, 0.214 s. The CPU render number does not include GPU completion or PNG readback. Full logs: `results/screenshot-bounce.txt` and `results/screenshot-persist.txt`.

The five-second interactive studio Wayland run reached 59.3–59.7 fps with 0.43–1.15 ms simulation work and 0.37–0.68 ms render submission per displayed frame at 10 cm; see `results/interactive-wayland-studio.txt`. A synthetic 60-packet camera-space UDP sender reached 28.8–29.7 accepted pose packets/s; see `results/live-udp-studio.txt`. The run used a five-second timeout, so exit 124 is expected. The invisible `DISPLAY=:99` Xvfb server had no Vulkan presentation adapter; see `results/interactive-studio.txt`.

## Mac commands

From the repository root in the Mac's own Terminal:

```sh
./experiments/lattice-viewer/run-viewer-mac.sh
./experiments/lattice-viewer/run-viewer-mac.sh --live --device 0
```

The second command starts the existing MediaPipe source with `--target 127.0.0.1:9601 --skip-calibration --device 0` and stops it when the viewer exits. Camera indices can change; the user should select the current index.

## Scope, limits and follow-up

Only `experiments/lattice-viewer/**` changed. `lattice-bench`, `pose-spike`, `PLAN.md`, `experiments/README.md` and `tests/manual/` were untouched. The screenshot uses the same 3D world pipeline but omits the egui control overlay. The live path was checked with synthetic joint datagrams, not the Mac camera. A person still needs to verify mouse and trackpad controls, Metal rendering, MediaPipe camera permission, real live-pose alignment and actual M3 Max frame times. The high default sensitivity is for visible motion in this spike, not a calibrated physical model; the resulting maximum displacement exceeded a metre. The coordinator can add the findings and spike-register status to its own `PLAN.md` and `experiments/README.md`.
