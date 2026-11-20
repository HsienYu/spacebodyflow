# E1 worker report

Machine: studio Linux, AMD Ryzen AI MAX+ 395 with Radeon 8060S. Every Cargo build, test, formatting run and measurement used `systemd-run --user --scope -p CPUQuota=300%`; `CARGO_BUILD_JOBS=4` was set. This quota was the coordinator's correction for three workers sharing the host. Rust toolchain: 1.98.1.

## Verification

First red run, verbatim summary: `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`

Final crate test, verbatim integration summary: `test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.13s`

The complete last full-suite output is `cargo-test.txt`; unit and doc test summaries each have zero tests. All expected red runs and measured outputs are preserved in this directory.

## Ten-minute synthetic take and live step

| Spacing | Dots | 600-step live mean/p95 | 10-minute recording time | File size | Seek at step 26,330 |
|---|---:|---:|---:|---:|---:|
| 10 cm | 226,981 | 1.352 / 1.917 ms | 47.223 s | 156,215,414 bytes (148.979 MiB) | 76.097 ms |
| 5 cm | 1,771,561 | 8.046 / 10.306 ms | 266.377 s | 1,136,336,228 bytes (1,083.695 MiB) | 320.646 ms |

Raw runs: `measure-10cm.txt`, `measure-5cm.txt`. The 10 cm file is below 200 MB and seek is below 250 ms at the measured 300% quota. The lattice-bench studio baselines at 200% were 1.45 ms (10 cm) and 8.10 ms (5 cm); these are different quota and implementation measurements. The default keyframe interval is 60 steps (one second), giving the observed 10 cm seek budget while keeping the compressed take below the file budget. The sparse keyframe threshold is exactly zero for bit-identical seek state. The 5 cm result has no specified size or seek limit.

## Public API for E2

- `Settings`, `PlacementMode`, `SimMode`: versioned JSON settings, `validate`, 2,000,000-dot cap.
- `Lattice`, `Capsule`: read-only rest, position and velocity slices; fixed 60 Hz `step` with single-thread or rayon operation.
- `Packet`, `Joint`, `Space`, `PacketError`, `parse_packet`, `PoseTracker`, `UdpPoseReceiver`, `dancer`: v0 input, placement and synthetic source.
- `Engine`: `new`, `set_settings`, `align`, `step_with_pose`, `step_from_receiver`, `step_synthetic`, `start_recording`, `stop_recording`; `lattice`, `influencers`, `dancer_position`, `settings`.
- `Take`: `settings`, `steps`, `keyframes`, `save`, `load`, `duration_seconds`. Each `StepRecord` has the applied step index, pose, capsules and sim parameters.
- `Timeline`: `new`, `seek_step`, `seek_seconds`, `jog`, `set_speed`, `play`, `pause`, `advance`; exposes lattice, current influencers and dancer position.

## Deviations and limits

- `engine/Cargo.toml` was unchanged. `engine/Cargo.lock` was created by Cargo and needs the coordinator's merge with the export worker's lockfile.
- The UDP receiver was implemented before its test, a TDD order deviation. The separate test then verified latest-pose delivery and malformed-datagram counting; this is recorded honestly rather than described as red-first.
- Camera-space vertical coordinates are preserved from the input pose. The stream contract does not define a camera-space vertical axis or absolute height; the app/sensing source should supply a consistent camera-space convention. Room-space placement follows the defined volume-frame translation.
- The 5 cm take is 1.08 GiB; loading it currently buffers compressed and uncompressed data in memory. The 10 cm use case meets the specified file budget.

## Expected red failures, complete runner output

### first-red.txt

```text
Running as unit: run-p1981735-i10341975.scope; invocation ID: 8560b9f5e1774a84865c2123f0e1046d
    Updating crates.io index
     Locking 24 packages to latest Rust 1.98.1 compatible versions
      Adding serde v1.0.228 (available: v1.0.229)
      Adding serde_core v1.0.228 (available: v1.0.229)
      Adding serde_derive v1.0.228 (available: v1.0.229)
      Adding serde_json v1.0.145 (available: v1.0.154)
   Compiling proc-macro2 v1.0.107
   Compiling crossbeam-utils v0.8.23
   Compiling crossbeam-epoch v0.9.21
   Compiling unicode-ident v1.0.27
   Compiling quote v1.0.47
   Compiling crossbeam-deque v0.8.8
   Compiling serde_core v1.0.228
   Compiling crc32fast v1.5.5
   Compiling rayon-core v1.13.0
   Compiling cfg-if v1.0.5
   Compiling adler2 v2.0.1
   Compiling serde v1.0.228
   Compiling syn v2.0.119
   Compiling serde_json v1.0.145
   Compiling simd-adler32 v0.3.10
   Compiling miniz_oxide v0.9.1
   Compiling either v1.19.0
   Compiling memchr v2.8.3
   Compiling ryu v1.0.23
   Compiling itoa v1.0.19
   Compiling rayon v1.12.0
   Compiling flate2 v1.1.11
   Compiling serde_derive v1.0.228
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.71s
     Running unittests src/lib.rs (target/debug/deps/sbf_core-d6795a6ed46f2ae2)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/core.rs (target/debug/deps/core-fc0e81850fefd3e2)

running 1 test
test contract_defaults ... FAILED

failures:

---- contract_defaults stdout ----

thread 'contract_defaults' (1982856) panicked at crates/sbf-core/tests/core.rs:6:5:
assertion `left == right` failed
  left: [1.0, 1.0, 1.0]
 right: [6.0, 6.0, 6.0]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    contract_defaults

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### settings-red.txt

```text
Running as unit: run-p1984650-i10308565.scope; invocation ID: fbd30876b6104311bdb3a48368c8e48b
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:16:18
   |
16 |     assert_eq!(s.validate().unwrap(), 61usize.pow(3));
   |                  ^^^^^^^^ method not found in `Settings`

error[E0599]: no associated function or constant named `from_json` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:17:26
   |
17 |     assert_eq!(Settings::from_json(&s.to_json().unwrap()).unwrap(), s);
   |                          ^^^^^^^^^ associated function or constant not found in `Settings`

error[E0599]: no method named `to_json` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:17:39
   |
17 |     assert_eq!(Settings::from_json(&s.to_json().unwrap()).unwrap(), s);
   |                                       ^^^^^^^ method not found in `Settings`

error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:20:19
   |
20 |         assert!(x.validate().is_err());
   |                   ^^^^^^^^ method not found in `Settings`

error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:22:19
   |
22 |         assert!(x.validate().is_err());
   |                   ^^^^^^^^ method not found in `Settings`

error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:25:15
   |
25 |     assert!(x.validate().is_err());
   |               ^^^^^^^^ method not found in `Settings`

error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:27:18
   |
27 |     assert_eq!(x.validate().unwrap(), 121usize.pow(3));
   |                  ^^^^^^^^ method not found in `Settings`

error[E0599]: no method named `validate` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:29:15
   |
29 |     assert!(x.validate().unwrap_err().contains("cap"));
   |               ^^^^^^^^ method not found in `Settings`

error[E0599]: no associated function or constant named `from_json` found for struct `Settings` in the current scope
  --> crates/sbf-core/tests/core.rs:30:23
   |
30 |     assert!(Settings::from_json(r#"{"version":2}"#).is_err());
   |                       ^^^^^^^^^ associated function or constant not found in `Settings`

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sbf-core` (test "core") due to 9 previous errors
```

### lattice-red.txt

```text
Running as unit: run-p1988822-i10436724.scope; invocation ID: c41e637ee34440f68fb83b248b13b6b0
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
error[E0432]: unresolved import `sbf_core::lattice`
 --> crates/sbf-core/tests/core.rs:2:15
  |
2 | use sbf_core::lattice::{Capsule, Lattice};
  |               ^^^^^^^ could not find `lattice` in `sbf_core`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-core` (test "core") due to 1 previous error
```

### pose-red.txt

```text
Running as unit: run-p1991600-i10356631.scope; invocation ID: 28b2e294e43b444c8368418775dccc8a
warning: method `restore` is never used
  --> crates/sbf-core/src/lattice.rs:33:19
   |
19 | impl Lattice {
   | ------------ method in this implementation
...
33 |     pub(crate) fn restore(&mut self, index: usize, pos: [f32;3], vel: [f32;3]) {
   |                   ^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sbf-core` (lib) generated 1 warning
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
error[E0432]: unresolved import `sbf_core::pose`
 --> crates/sbf-core/tests/core.rs:3:15
  |
3 | use sbf_core::pose::{parse_packet, Packet, Joint, Space, PoseTracker, PacketError, dancer};
  |               ^^^^ could not find `pose` in `sbf_core`

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-core` (test "core") due to 1 previous error
```

### record-red.txt

```text
Running as unit: run-p2005118-i10361942.scope; invocation ID: 0d1d5c7eca64485d9188205c906775ae
warning: unused variable: `sn`
   --> crates/sbf-core/src/pose.rs:168:39
    |
168 |     let turn=0.65*(t*0.55).sin();let (sn,cs)=turn.sin_cos();
    |                                       ^^ help: if this is intentional, prefix it with an underscore: `_sn`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: unused variable: `cs`
   --> crates/sbf-core/src/pose.rs:168:42
    |
168 |     let turn=0.65*(t*0.55).sin();let (sn,cs)=turn.sin_cos();
    |                                          ^^ help: if this is intentional, prefix it with an underscore: `_cs`

warning: unused variable: `crouch`
   --> crates/sbf-core/src/pose.rs:169:9
    |
169 |     let crouch=0.45*(t*1.2).sin().max(0.0);let jump=0.35*(t*1.8).sin().max(0.0);
    |         ^^^^^^ help: if this is intentional, prefix it with an underscore: `_crouch`

warning: unused variable: `jump`
   --> crates/sbf-core/src/pose.rs:169:48
    |
169 |     let crouch=0.45*(t*1.2).sin().max(0.0);let jump=0.35*(t*1.8).sin().max(0.0);
    |                                                ^^^^ help: if this is intentional, prefix it with an underscore: `_jump`

warning: method `restore` is never used
  --> crates/sbf-core/src/lattice.rs:33:19
   |
19 | impl Lattice {
   | ------------ method in this implementation
...
33 |     pub(crate) fn restore(&mut self, index: usize, pos: [f32;3], vel: [f32;3]) {
   |                   ^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sbf-core` (lib) generated 5 warnings (run `cargo fix --lib -p sbf-core` to apply 4 suggestions)
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
error[E0432]: unresolved imports `sbf_core::Engine`, `sbf_core::Take`, `sbf_core::Timeline`
 --> crates/sbf-core/tests/core.rs:4:16
  |
4 | use sbf_core::{Engine, Take, Timeline};
  |                ^^^^^^  ^^^^  ^^^^^^^^ no `Timeline` in the root
  |                |       |
  |                |       no `Take` in the root
  |                no `Engine` in the root
  |
  = help: consider importing one of these structs instead:
          std::io::Take
          std::iter::Take
          core::iter::Take

For more information about this error, try `rustc --explain E0432`.
error: could not compile `sbf-core` (test "core") due to 1 previous error
```

### refine-red.txt

```text
Running as unit: run-p2013472-i10362215.scope; invocation ID: 98096058f10d42d2a2c33a854a029324
warning: unused variable: `sn`
   --> crates/sbf-core/src/pose.rs:168:39
    |
168 |     let turn=0.65*(t*0.55).sin();let (sn,cs)=turn.sin_cos();
    |                                       ^^ help: if this is intentional, prefix it with an underscore: `_sn`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: unused variable: `cs`
   --> crates/sbf-core/src/pose.rs:168:42
    |
168 |     let turn=0.65*(t*0.55).sin();let (sn,cs)=turn.sin_cos();
    |                                          ^^ help: if this is intentional, prefix it with an underscore: `_cs`

warning: unused variable: `crouch`
   --> crates/sbf-core/src/pose.rs:169:9
    |
169 |     let crouch=0.45*(t*1.2).sin().max(0.0);let jump=0.35*(t*1.8).sin().max(0.0);
    |         ^^^^^^ help: if this is intentional, prefix it with an underscore: `_crouch`

warning: unused variable: `jump`
   --> crates/sbf-core/src/pose.rs:169:48
    |
169 |     let crouch=0.45*(t*1.2).sin().max(0.0);let jump=0.35*(t*1.8).sin().max(0.0);
    |                                                ^^^^ help: if this is intentional, prefix it with an underscore: `_jump`

warning: `sbf-core` (lib) generated 4 warnings (run `cargo fix --lib -p sbf-core` to apply 4 suggestions)
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
error[E0609]: no field `step_index` on type `StepRecord`
   --> crates/sbf-core/tests/core.rs:123:34
    |
123 |         assert_eq!(take.steps[0].step_index,0);
    |                                  ^^^^^^^^^^ unknown field
    |
    = note: available fields are: `pose`, `influencers`, `mode`, `sensitivity`, `stiffness` ... and 3 others

error[E0609]: no field `step_index` on type `StepRecord`
   --> crates/sbf-core/tests/core.rs:124:35
    |
124 |         assert_eq!(take.steps[34].step_index,34);
    |                                   ^^^^^^^^^^ unknown field
    |
    = note: available fields are: `pose`, `influencers`, `mode`, `sensitivity`, `stiffness` ... and 3 others

For more information about this error, try `rustc --explain E0609`.
error: could not compile `sbf-core` (test "core") due to 2 previous errors
```

### partial-pose-red.txt

```text
Running as unit: run-p2053849-i10450986.scope; invocation ID: 1320aec84d1e42d3b859807577c3d8b0
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.68s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test
test pose_rejects_hostile_packets_and_tracks_velocity ... FAILED

failures:

---- pose_rejects_hostile_packets_and_tracks_velocity stdout ----

thread 'pose_rejects_hostile_packets_and_tracks_velocity' (2054259) panicked at crates/sbf-core/tests/core.rs:95:27:
called `Result::unwrap()` on an `Err` value: "pose needs pelvis or both hips"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pose_rejects_hostile_packets_and_tracks_velocity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### camera-setting-red.txt

```text
Running as unit: run-p2068347-i10358650.scope; invocation ID: 153f423dfdb54c37ad06d9140b03ccb0
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.25s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test
test free_align_locked_camera_and_synthetic ... FAILED

failures:

---- free_align_locked_camera_and_synthetic stdout ----

thread 'free_align_locked_camera_and_synthetic' (2068504) panicked at crates/sbf-core/tests/core.rs:117:36:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    free_align_locked_camera_and_synthetic

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### initial-position-red.txt

```text
Running as unit: run-p2081990-i10483498.scope; invocation ID: 25445df4adc24dc386bed029b30c92bd
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.25s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test
test free_align_locked_camera_and_synthetic ... FAILED

failures:

---- free_align_locked_camera_and_synthetic stdout ----

thread 'free_align_locked_camera_and_synthetic' (2082205) panicked at crates/sbf-core/tests/core.rs:123:5:
assertion `left == right` failed
  left: 3.0
 right: 4.0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    free_align_locked_camera_and_synthetic

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### reason-red.txt

```text
Running as unit: run-p2087351-i10467296.scope; invocation ID: 3be53365819d4bec9bd701cb0bd43930
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.27s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test
test pose_rejects_hostile_packets_and_tracks_velocity ... FAILED

failures:

---- pose_rejects_hostile_packets_and_tracks_velocity stdout ----

thread 'pose_rejects_hostile_packets_and_tracks_velocity' (2087564) panicked at crates/sbf-core/tests/core.rs:170:5:
assertion `left == right` failed
  left: Err(NonFinite)
 right: Err(Malformed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pose_rejects_hostile_packets_and_tracks_velocity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### missing-version-red.txt

```text
Running as unit: run-p2091656-i10399641.scope; invocation ID: 7e6143217f3a496886adc240cdfe6732
   Compiling sbf-core v0.1.0 (/home/uglycat/orca/workspaces/spacebodyflow/sbf-e1-core/engine/crates/sbf-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running tests/core.rs (target/debug/deps/core-f7f9a618a1c96523)

running 1 test
test pose_rejects_hostile_packets_and_tracks_velocity ... FAILED

failures:

---- pose_rejects_hostile_packets_and_tracks_velocity stdout ----

thread 'pose_rejects_hostile_packets_and_tracks_velocity' (2092075) panicked at crates/sbf-core/tests/core.rs:150:5:
assertion `left == right` failed
  left: Err(WrongVersion)
 right: Err(Malformed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pose_rejects_hostile_packets_and_tracks_velocity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sbf-core --test core`
```

### Timeline fractional-speed failure (tool transcript)

The first `refine-green.txt` run was overwritten by its successful rerun. Its failure block from the tool transcript is quoted here verbatim:

```text
failures:

---- record_seek_and_timeline_are_exact_in_both_modes stdout ----

thread 'record_seek_and_timeline_are_exact_in_both_modes' (2015443) panicked at crates/sbf-core/tests/core.rs:141:45:
assertion `left == right` failed
  left: 0
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    record_seek_and_timeline_are_exact_in_both_modes

test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sbf-core --test core`
```
