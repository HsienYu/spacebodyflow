# E7 swept volume and flow tube follow-up

Workflow: Full TDD. This is a production correction to B.3, with new failing tests before implementation. All Cargo commands used `CARGO_BUILD_JOBS=4 systemd-run --user --scope -p CPUQuota=300%`; all fps and geometry timing measurements used release builds. No camera or Mac check was performed. The coordinator owns `PLAN.md`.

## Changes and red tests

Swept volume now compares each sampled dot position to its position at In. At each sample, `Displaced only` uses its threshold in metres as the distance from In; `All` uses a zero threshold, so an unchanged pre-In displacement is excluded in both modes. The In sample itself contributes no field point. The Export panel explains the movement threshold.

`swept_range_excludes_preexisting_static_dot_and_keeps_range_mover` was added before changing the code. It uses synthetic keyframes with one old static displacement and a separate dot that moves between In and Out. On the old code, its failure was:

```text
thread 'swept_range_excludes_preexisting_static_dot_and_keeps_range_mover' (658817) panicked at crates/sbf-app/tests/trail_e7.rs:238:9:
pre-In static dot leaked into swept volume: min_x=-2.3667634
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test swept_range_excludes_preexisting_static_dot_and_keeps_range_mover ... FAILED

failures:

failures:
    swept_range_excludes_preexisting_static_dot_and_keeps_range_mover

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.34s

error: test failed, to rerun pass `-p sbf-app --test trail_e7`
```

Green line: `test swept_range_excludes_preexisting_static_dot_and_keeps_range_mover ... ok` and `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.05s`.

Flow lines now use Catmull-Rom center samples and a 16-sided circle swept through projected parallel-transport frames. The same ring coordinates are shared by adjacent triangles, with a center-fan cap at each end. Coincident and near-coincident sampled positions are dropped before constructing rings. Per-vertex radial normals smooth the shading along and around the path. This replaces the dense implicit-fluid extraction for each path; the still-fluid mesh algorithm is unchanged.

`flow_tube_is_compact_closed_and_robust_to_stationary_stretches` was added before changing the tube builder. It includes repeated stationary samples, bounds the triangle count, parses the written STL to check directed-edge closure and positive volume, and checks deterministic bytes. On the old code, its failure was:

```text
thread 'flow_tube_is_compact_closed_and_robust_to_stationary_stretches' (659061) panicked at crates/sbf-export/tests/fluid_e7.rs:82:5:
flow tube is too dense: 4116 triangles
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test flow_tube_is_compact_closed_and_robust_to_stationary_stretches ... FAILED

failures:

failures:
    flow_tube_is_compact_closed_and_robust_to_stationary_stretches

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sbf-export --test fluid_e7`
```

Green line: `test flow_tube_is_compact_closed_and_robust_to_stationary_stretches ... ok` and `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s`.

## Local take, B over In 0.5 s to Out 3.5 s

The untracked local take was read from `SBF_ORACLE_TAKE`. The replay sample interval was 30 steps, with the app default selection, smoothness, tube radius and path cap. The table is from `e7-followup-oracle-table.txt`; its `ok` column means each written file was parsed, checked for positive signed volume and zero-area triangles, and had every directed edge matched once by its reverse using written f32 positions. STL positions are millimetres; PLY and GLB positions are metres.

| Style | Format | Triangles | Bytes | Total seconds | Components | Check |
|---|---|---:|---:|---:|---:|---|
| Swept | STL | 398,856 | 19,942,884 | 1.106 | 1 | ok |
| Swept | PLY | 398,856 | 33,902,994 | 1.579 | 1 | ok |
| Swept | GLB | 398,856 | 28,718,400 | 1.305 | 1 | ok |
| Flow lines | STL | 337,472 | 16,873,684 | 0.872 | 300 | ok |
| Flow lines | PLY | 337,472 | 28,685,354 | 1.272 | 300 | ok |
| Flow lines | GLB | 337,472 | 24,298,752 | 1.043 | 300 | ok |

Swept bounding box, in mm: x `393.9..2989.6`, y `-1020.3..2964.0`, z `1086.7..2691.7`. This differs from the previously reported still-form x extent `-114.6..3955.1` mm, and from the previous 1,297,040-triangle swept mesh. The new swept mesh has 398,856 triangles. Flow-line bounding box, in mm: x `660.1..2632.8`, y `-838.9..2739.0`, z `1272.7..2501.1`. Flow lines fell from 1,546,080 to 337,472 triangles (about 4.6 times fewer). The independent written-STL check in `oracle_e7.rs` completed for both B STL files: zero unmatched directed edges, zero zero-area triangles, and positive signed volume.

## Screenshots

The seven PNGs in `screenshots-e7/` total 2,256,100 bytes, below the 5 MB limit. `trail-flow-lines-preview.png` shows all 300 exported paths over the local take. `trail-flow-lines-closeup.png` shows three actual curved paths selected for diagnostic display from the same sampled take, magnified with playback dots hidden so the continuous joins and circular cross sections are visible. `trail-swept-preview.png` shows the reduced motion-only swept form. The close-up selection is diagnostic only; exports retain the specified longest-path selection. The screenshot command output is `e7-followup-screenshots.txt`. A synthetic fallback screenshot run also passed; output is `e7-followup-synthetic-screenshots.txt`, with images in ignored `crates/sbf-app/target/e7-synthetic-screenshots/`.

The first close-up screenshot attempt failed because wgpu rejects a zero-length dot buffer. The diagnostic screenshot path now uploads one offscreen sentinel dot when the playback dots are hidden. The complete emitted failure was:

```text
thread 'main' (668566) panicked at /home/uglycat/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/wgpu-30.0.2/src/backend/wgpu_core.rs:1280:26:
wgpu error: Validation Error

Caused by:
  In Device::create_bind_group, label = 'view'
    Buffer with 'CPU dot upload' label binding size is zero

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```

## Performance and final tests

The 10 cm release synthetic 10-second swept build used 21 samples, 520,836 triangles and 0.501 s mesh time; output is `e7-followup-release-bench.txt`. The release window fps at 10 cm on studio Wayland/Vulkan stabilized at 59.7–59.9 with preview off and 59.7–59.9 with preview on, within 5% of 59. Logs: `e7-followup-fps-off.txt` and `e7-followup-fps-on.txt`. Each window was deliberately stopped after 9 seconds by `timeout` (`exit=124`).

The first fps attempt inherited `DISPLAY=:99` and could not present Vulkan on that Xvfb display. Retrying with the running Wayland display succeeded. Complete emitted failure:

```text
MESA: info: vulkan: No DRI3 support detected - required for presentation
Note: you can probably enable DRI3 in your Xorg config

thread 'main' (674395) panicked at crates/sbf-app/src/main.rs:2996:10:
called `Result::unwrap()` on an `Err` value: "No suitable graphics adapter found; noop not requested, vulkan not compatible with provided surface, metal not requested, dx12 not requested, gl not requested, webgpu not requested"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
exit=101
```

The complete first-attempt output is `e7-followup-fps-off-attempt1.txt`.

Final `cargo test --workspace`: **99 passed, 0 failed, 4 ignored**. The complete stdout and stderr are `e7-followup-workspace-tests.txt`; the final nonempty Rust suite summary line is:

```text
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
```

The other three doc-test binaries each reported `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`. The local oracle run reported `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 52.12s`. The release performance run reported `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.01s`. No final suite failures occurred.

Deviation: the diagnostic close-up shows three deliberately selected curved paths from the local take instead of the default 300 longest paths; the full-view screenshot shows the default selection. Mac, Finder/Quick Look and actual 3D print behavior remain for the coordinator/user to check.
