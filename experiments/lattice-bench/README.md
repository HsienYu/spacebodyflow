# Lattice benchmark spike

A standalone Rust crate measuring a 6 × 6 × 6 m dot lattice driven by a deterministic 15-capsule dancer. This is a prototype, not engine code. Each dot has a 48-byte rest position, current position, and velocity; positions are `f32`. A 0.5 m cell mask limits capsule checks to nearby candidates. The CPU single-thread and rayon paths use the same per-dot function. The wgpu WGSL path uses the same capsule inputs and cell masks. Bounce applies a spring and damping; restitution reduces damping to allow more overshoot. Persist removes the spring, leaving a displaced dot where drag stops it. The fixed step is 1/60 s.

The dancer turns, crouches, jumps, and swings limbs. Tip speeds approach 5 m/s. One rendered frame is a headless 1920×1080 RGBA8 target with one instanced point per dot. No window, display server, or presentation is needed. GPU timings are wall-clock times through queue completion; the readback measurement maps and copies the full dot buffer to the CPU. The render measurement is render-only, without a compute step. Synthetic pose generation is outside each timed interval; GPU input buffer writes and cell-mask construction are inside its compute intervals. All modes start at rest and replay the same pose sequence.

## Run

Linux studio (from the repository root):

```sh
cd experiments/lattice-bench
cargo test --release
systemd-run --user --scope -p CPUQuota=200% cargo run --release -- --spacings 0.2,0.1,0.075,0.05 --steps 600 --out results/
```

macOS (from the repository root on the Mac; the checked-out code must include this crate):

```sh
cd experiments/lattice-bench
cargo test --release
cargo run --release -- --spacings 0.2,0.1,0.075,0.05 --steps 600 --out results/
```

From the studio, the coordinator can run the Mac benchmark headlessly after syncing the branch:

```sh
ssh mac 'cd ~/GitRepos/spacebodyflow/experiments/lattice-bench && cargo run --release -- --spacings 0.2,0.1,0.075,0.05 --steps 600 --out results/'
```

`rust-toolchain.toml` pins Rust 1.98.1. `cargo`/rustup may download that toolchain on a host lacking it. The output is a hostname-and-Unix-timestamp `.md` table and `.csv` under `results/`. The backend is forced to Vulkan on Linux and Metal on macOS. `--volume W,H,D` can change CPU lattice dimensions; the spatial mask and render projection are optimized for the default 6 m cube, so non-default volumes are for basic functional exploration rather than comparable benchmark numbers.

## Findings

Studio host, AMD Radeon 8060S Graphics (RADV STRIX_HALO), Vulkan, 600 steps, CPU quota 200%:

| Spacing (m) | Dots | Snapshot MiB | CPU single mean/p95 ms | CPU rayon mean/p95 ms | GPU compute mean/p95 ms | GPU readback mean/p95 ms | Render only mean/p95 ms | Max position difference (m) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.2 | 29791 | 1.36 | 0.656/0.784 | 0.283/0.311 | 0.068/0.070 | 0.133/0.223 | 0.060/0.065 | 0.000000119 |
| 0.1 | 226981 | 10.39 | 2.189/2.240 | 1.454/1.596 | 0.101/0.112 | 0.514/0.666 | 0.160/0.191 | 0.000000238 |
| 0.075 | 531441 | 24.33 | 4.496/4.577 | 2.892/3.095 | 0.166/0.247 | 1.357/1.745 | 0.316/0.382 | 0.000000238 |
| 0.05 | 1771561 | 81.10 | 13.148/13.337 | 8.101/8.666 | 0.927/1.004 | 7.412/8.044 | 0.912/0.995 | 0.000000238 |

The complete values are in `results/uglycat-rog-z13-1794870809.md` and its matching CSV. Peak observed CPU temperature during the quota-limited runs stayed below 85°C.

A 25% frame-time reserve gives targets of 30 ms at 25 fps and 12.5 ms at 60 fps. These isolated simulation and render timings leave substantial room at 25 fps at every measured spacing. At 60 fps, the 5 cm CPU single-thread p95 exceeds the 12.5 ms target; rayon and GPU compute fit it. The complete future pipeline still needs pose inference, data transfer, recording and UI, so these numbers are ceilings for this isolated workload, not a finished application frame rate.

Readback has a pronounced cost at fine spacing; keeping GPU state resident is preferable if the GPU becomes authoritative. However, a CPU-authoritative rayon simulation also fits the isolated 60 fps budget at 5 cm on this host, and it avoids GPU-to-CPU transfer for recording and export. The Mac measurement is needed before selecting an authoritative path.

A full state snapshot is 48 bytes per dot. One keyframe each second for 10 minutes (600 snapshots), without compression or metadata, needs:

| Spacing | Dots | Snapshot | 600 keyframes |
|---:|---:|---:|---:|
| 0.2 m | 29,791 | 1.36 MiB | 0.80 GiB |
| 0.1 m | 226,981 | 10.39 MiB | 6.09 GiB |
| 0.075 m | 531,441 | 24.33 MiB | 14.25 GiB |
| 0.05 m | 1,771,561 | 81.10 MiB | 47.52 GiB |

The GPU and CPU position comparison is reported after the full 600-step trajectory. Their arithmetic need not be bit-identical; this run measures the difference rather than assuming it.

## Verification

`results/test-studio.txt` contains the complete `cargo test --release` output. The committed `results/bench-studio.txt` is the console record, and the 600-step Markdown/CSV files are the machine-readable result. Rust unit tests are colocated in `src/lib.rs` by ecosystem convention. They cover deterministic repeatability, rayon parity, persist displacement, bounce return, out-of-reach dots, zero-influencer rest, custom volume dimensions, and dancer activity.
