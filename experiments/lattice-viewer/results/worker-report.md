# Lattice viewer worker report

Outcome: succeeded as a time-boxed prototype spike on `spike/lattice-viewer`. The original spike commits are `1804dcecf11c6b6cc48e56bc834c8852980bed58` and `487a2b860bdde37c40e8668c8f3995d0ab7ef3a4`; the rest-dot visibility correction is the subsequent commit. No push or merge was made.

## Verification

- `systemd-run --user --scope -p CPUQuota=600% cargo test --release --manifest-path experiments/lattice-viewer/Cargo.toml`
- Complete latest output: `experiments/lattice-viewer/results/test-studio.txt` (committed).
- Final summary line and failures are in that file and in the worker_done report. The compile-time red check for the new opacity default was confirmed before implementing it; its temporary output was discarded after the green run.
- `cargo fmt --check`, `bash -n run-viewer-mac.sh` and `git diff --check` passed. The git hook scanned commits and reported no leaks.
- Lattice-bench was not modified, so its eight existing tests were not rerun for this correction.

## Screenshots

These exact commands, from the repository root under the studio 600% CPU quota, produced the four committed 1600 × 900 PNGs after 180 steps (3 seconds of simulated motion):

```sh
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-10cm.png --frames 180 --spacing 0.1 --mode bounce
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/persist-10cm.png --frames 180 --spacing 0.1 --mode persist
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-20cm.png --frames 180 --spacing 0.2 --mode bounce
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-5cm.png --frames 180 --spacing 0.05 --mode bounce
```

The offscreen renderer selected AMD Radeon 8060S (RADV Vulkan). For 10 cm bounce/persist respectively, mean simulation step was 0.829/0.591 ms and CPU render submission 2.711/1.322 ms. At 20 cm bounce these were 0.114/0.653 ms; at 5 cm bounce, 2.865/7.913 ms. The screen default rest opacity is 0.10 at 10 cm, 0.20 at 20 cm, 0.0316 at 7.5 cm and 0.00625 at 5 cm, with dot-size multiplier 1.0. The density scaling keeps the 5 cm volume from turning into solid blue fog. The shader gives near dots a little more size and brightness, while displaced dots remain warmer and brighter. Stable screen-space jitter and distance fade reduce projected-grid moire without moving the simulated dots; residual interference remains at 5 cm.

An interactive five-second studio Wayland run at 10 cm reached 59.3–59.7 fps before this shader change (`results/interactive-wayland-studio.txt`). The corrected 5 cm window path ran for seven seconds on Wayland at 59.7–60.0 fps, with 2.86–3.47 ms simulation work and 4.02–4.49 ms CPU render submission per displayed frame (`results/interactive-5cm-studio.txt`). These render numbers exclude GPU completion. The invisible Xvfb display could not provide a Vulkan presentation adapter.

## Mac and open checks

From the repository root in the Mac's own Terminal:

```sh
./experiments/lattice-viewer/run-viewer-mac.sh
./experiments/lattice-viewer/run-viewer-mac.sh --live --device 0
```

Only `experiments/lattice-viewer/**` changed. Mac Metal rendering, real MediaPipe camera alignment, and hands-on mouse and trackpad controls still need user verification. The coordinator can update its own `PLAN.md` and `experiments/README.md` from these findings.
