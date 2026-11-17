# Lattice viewer spike

Workflow: time-boxed prototype with hybrid runtime verification. This standalone Rust crate reuses `lattice-bench`'s CPU rayon simulation through a path dependency. It shows the 6 × 6 × 6 m lattice, a synthetic dancer or live pose stream v0, a floor grid, wireframe volume and limb capsules. The CPU owns the simulation state; each rendered frame uploads the current dots to wgpu. The simulation advances at a fixed 60 Hz, independently of the window redraw interval. This is a viewer spike, with no timeline, recording or export.

## Mac setup and run

From the `spacebodyflow` repository root on the M3 Max, run in the Mac's own Terminal. Install Rust toolchain 1.98.1 via rustup before running; Cargo pins dependencies with this crate's `Cargo.lock`. The live launcher uses the pose-spike `.venv` and MediaPipe source, prepares its pinned Python requirements and verified model if needed, and stops MediaPipe when the viewer exits. Camera permission must be granted to Terminal. `--device N` chooses the current OpenCV camera index; its order can change between runs.

```sh
./experiments/lattice-viewer/run-viewer-mac.sh
./experiments/lattice-viewer/run-viewer-mac.sh --live --device 0
```

The first command runs the synthetic dancer. The second starts MediaPipe with `--target 127.0.0.1:9601 --skip-calibration` and opens the viewer with live pose selected. The separate viewer binary accepts `--pose-port 9601` (default) for another sender. It listens only on loopback. Live packets contain joint coordinates only; the viewer does not save them or receive camera images. The MediaPipe source displays its own camera preview and does not record frames.

## Controls

- Left drag: orbit around the volume centre. Right drag: pan. Mouse wheel: zoom. Mac trackpad two-finger scroll: pan; pinch: zoom. Reset view restores the starting camera.
- Bounce / Persist selects the spring or settled-displacement mode. Sensitivity, stiffness, damping, restitution, influence radius scale, Rest dot opacity and Dot size are adjustable. Spacing choices are 20, 10, 7.5 and 5 cm; a change rebuilds the lattice. Reset lattice clears displacement; Pause / Resume stops or starts fixed-step simulation.
- Synthetic dancer / Live pose selects the influence source. For live pose, adjust the camera pelvis anchor, room offset and mirror toggle in the panel. `space: room` coordinates are used directly plus the offset. `space: camera` coordinates have y flipped to up, with the pelvis placed at the anchor, default `(3, 1, 3)` m. Missing or low-confidence joints omit their skeleton edges. Velocities are smoothed, limited to 6 m/s, and reset after a 250 ms gap or tracking loss.
- Readouts show fps, CPU simulation work per displayed frame, CPU render submission time, dot count, packet rate and age, plus malformed and wrong-version packet counts. The render number is submission time, not GPU completion time.

Default spacing is 10 cm (226,981 dots). Rest dot opacity defaults to 0.10 at 10 cm, 0.20 at 20 cm, 0.0316 at 7.5 cm and 0.00625 at 5 cm; it scales with spacing to the fourth power, capped at 0.20, because the denser projected layers otherwise form an opaque fog. Dot size defaults to 1.0 as a multiplier on the perspective-scaled billboard radius. The panel keeps automatic opacity scaling on spacing changes until the opacity slider is moved. `--rest-opacity` (0–0.2) and `--dot-size` (0.4–2.5) override these defaults in both the window and screenshot mode. Near dots are slightly larger and brighter; displaced dots retain the warm, high-opacity tint.

Default spacing is 10 cm (226,981 dots). Default sensitivity 18, stiffness 12, damping 5, restitution 0.65 and capsule radius about 0.42 m produce conspicuous motion: after 180 fixed steps, the screenshots measured 1.39 m maximum displacement in bounce and 2.41 m in persist. These values are for visibility during this spike, not calibrated physical response. The old bench sensitivity 1 moved dots by about 4 cm. At 5 cm the lattice holds 1,771,561 dots and can be more expensive to draw.

## Test and screenshot protocol

From the crate directory, run `cargo test --release`. Unit tests cover packet validation, coordinate mapping, skeleton edges, missing joints, endpoint velocity, gap reset, speed clamp and dot counts after spacing changes. The complete studio output is in `results/test-studio.txt`.

These exact commands, run from the repository root under the studio CPU quota, produced the committed images at 1600 × 900 after 180 synthetic steps (3 seconds of simulated motion):

```sh
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-10cm.png --frames 180 --spacing 0.1 --mode bounce
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/persist-10cm.png --frames 180 --spacing 0.1 --mode persist
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-20cm.png --frames 180 --spacing 0.2 --mode bounce
systemd-run --user --scope -p CPUQuota=600% experiments/lattice-viewer/target/release/lattice-viewer --screenshot experiments/lattice-viewer/results/bounce-5cm.png --frames 180 --spacing 0.05 --mode bounce
```

Screenshot mode uses the same 3D pipeline as the window, without the control overlay. It accepts `--yaw` and `--pitch` in degrees. A PNG write error makes the command fail. The default camera is yaw 35°, pitch 22°.

## Findings

On the studio Linux host, wgpu selected the AMD Radeon 8060S (RADV Vulkan). The screenshot runs used 180 simulation steps and a 600% CPU quota. At 10 cm (226,981 dots), bounce averaged 0.829 ms per simulation step and 2.711 ms CPU render submission; persist averaged 0.591 ms and 1.322 ms. At 20 cm (29,791 dots), bounce averaged 0.114 ms and 0.653 ms; at 5 cm (1,771,561 dots), 2.865 ms and 7.913 ms. Render submission is CPU time only; the 5 cm offscreen command took 0.627 s including setup, GPU completion, readback and PNG writing. Full logs are in `results/screenshot-*.txt`.

An interactive 5 second synthetic run under the same quota on the studio Wayland display started successfully on Vulkan. Four one-second logs in `results/interactive-wayland-studio.txt` showed 59.3–59.7 fps, 0.43–1.15 ms simulation work and 0.37–0.68 ms CPU render submission per displayed frame. A 60-packet synthetic UDP run on the same display reached 28.8–29.7 accepted packets/s (`results/live-udp-studio.txt`); its viewer was intentionally stopped by a five-second timeout (exit 124). The invisible Xvfb display could not provide a Vulkan presentation adapter (`results/interactive-studio.txt`); this is a display limitation, not a simulation or offscreen-render failure.

The four images show the rest lattice, with near dots brighter and larger and hot displaced dots and capsules visible through it. A regular 3D grid projects many layers onto the same pixels; raising uniform alpha created a solid fog and diagonal moire. Small stable screen-space jitter and exponential distance fading reduce those bands without changing simulation positions. Some interference remains at 5 cm, where individual points are below pixel scale at the default camera distance; the lower default opacity leaves the dancer visible rather than making the volume solid. In a five-second interactive Wayland run at 5 cm and the 600% CPU quota, six one-second logs showed 59.7–60.0 fps, 2.86–3.47 ms simulation work and 4.02–4.49 ms CPU render submission per displayed frame (`results/interactive-5cm-studio.txt`). The maximum displacement is larger than a physically plausible body push and should be tuned after a real camera session. Interactive mouse/trackpad control and live MediaPipe input have not been visually verified by a person. Metal behavior, camera permission, actual Mac frame times and live-pose alignment need a Mac run. The live source's uncalibrated camera coordinates are hip-centred, so the anchor is a visual placement control rather than a measured room position. At extreme parameter values, a dot can leave the 6 m volume; the bench's spatial mask then falls back to checking all capsules, which can cost more time.
