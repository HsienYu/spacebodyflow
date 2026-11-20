# Spike register

Every spike, with its status: `active`, `promoted`, `discarded` or `stale` (global rules Section 6). Spike code never moves into the engine without going through TDD.

| Spike | Directory | Branch | Started | Status | Question it answers |
|---|---|---|---|---|---|
| lattice-bench | `experiments/lattice-bench/` | `spike/lattice-bench` (merged to main, branch deleted 2026-11-20) | 2026-11-17 | active | How dense can the 6 x 6 x 6 m dot lattice be at 25-60 fps on studio and the M3 Max, and should the authoritative sim run on the CPU or the GPU? |
| pose-spike | `experiments/pose-spike/` | `spike/pose`, `spike/pose-2` (merged to main, branches deleted 2026-11-20) | 2026-11-17 | active | Which monocular pose path (MediaPipe, Apple Vision 3D) gives the best fps, latency and jitter on the Mac with an ordinary camera, and does floor calibration put the dancer in room coordinates well enough? |
| lattice-viewer | `experiments/lattice-viewer/` | `spike/lattice-viewer` (merged to main, branch deleted 2026-11-20) | 2026-11-17 | active | What does the body pushing the lattice look like live, and which density and parameter ranges read well? |
