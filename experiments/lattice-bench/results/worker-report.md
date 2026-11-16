# Lattice benchmark worker report

Recorded 2026-11-17 00:15:45 CET. Outcome: succeeded for the studio spike; Mac validation remains for the coordinator.

## Summary

I created the standalone Rust crate with deterministic single-thread, rayon, and wgpu simulation, synthetic dancer input, headless instanced point rendering, unit tests, and benchmark outputs. The studio's AMD Radeon 8060S ran every 600-step spacing on Vulkan within the 25 fps isolated budget; 5 cm also fits a 60 fps budget with 25% reserve on rayon and GPU compute. The coordinator still needs to run the same benchmark on the M3 Max before choosing the authoritative simulation path.

## Test evidence

Command: `cargo test --release` from `experiments/lattice-bench/`.
Full output: `results/test-studio.txt`.
Library suite summary: `test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s`
Final runner summary line: `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`

## Studio results

Adapter: AMD Radeon 8060S Graphics (RADV STRIX_HALO); backend: Vulkan. CPU quota: 200%. Each timing cell is mean/p95 milliseconds. Full results: `results/uglycat-rog-z13-1794870809.md` and matching CSV.

| Spacing (m) | Dots | Snapshot MiB | CPU single | CPU rayon | GPU compute | GPU readback | Render only | Max position difference (m) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.2 | 29,791 | 1.36 | 0.656/0.784 | 0.283/0.311 | 0.068/0.070 | 0.133/0.223 | 0.060/0.065 | 0.000000119 |
| 0.1 | 226,981 | 10.39 | 2.189/2.240 | 1.454/1.596 | 0.101/0.112 | 0.514/0.666 | 0.160/0.191 | 0.000000238 |
| 0.075 | 531,441 | 24.33 | 4.496/4.577 | 2.892/3.095 | 0.166/0.247 | 1.357/1.745 | 0.316/0.382 | 0.000000238 |
| 0.05 | 1,771,561 | 81.10 | 13.148/13.337 | 8.101/8.666 | 0.927/1.004 | 7.412/8.044 | 0.912/0.995 | 0.000000238 |

## Coordinator follow-up

After syncing the branch to the Mac, run exactly:

```sh
ssh mac 'cd ~/GitRepos/spacebodyflow/experiments/lattice-bench && cargo run --release -- --spacings 0.2,0.1,0.075,0.05 --steps 600 --out results/'
```

No spacing failed on the studio. Mac numbers have not been measured. The default 6 m volume is the benchmarked configuration; other `--volume` sizes use the fixed 6 m mask/projection and are for functional exploration, not comparable performance. `PLAN.md` and the spike register were left to the coordinator as required.
