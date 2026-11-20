# X1: Export (`sbf-export`)

Workflow: full TDD (global rules Section 5): for every behaviour, write the test, run it and see it fail, then implement.

## Context

spacebodyflow turns a dancer's movement into forces on a regular 3D dot lattice and records it on a timeline. At any time point the user exports the lattice state, without the dancer, as a 3D model for Blender, Rhino, Unreal or 3D printing. Read `PLAN.md` in full first, especially Decisions (2026-11-20: the two STL forms) and "Build phase" > "Contracts" (Snapshot, volume frame, export units). The contracts are binding; if one is unworkable, stop and ask the coordinator.

## Target

A library crate `engine/crates/sbf-export` in the workspace `engine/` (members `crates/*`, toolchain 1.98.1). It depends on no other spacebodyflow crate. It defines the `Snapshot` type exactly as the contract says (`volume_size_m: [f32; 3]`, `spacing_m: f32`, `rest`, `position`, `velocity`: `Vec<[f32; 3]>` of equal length, volume frame, metres and m/s) and validates it (equal lengths, finite values, positive spacing).

Selection, shared by all formats: all dots, or only displaced dots (|position - rest| above a threshold in metres, default a stated fraction of the spacing).

1. **PLY** (binary little-endian; ASCII optional): vertex x, y, z (metres), vx, vy, vz, and displacement magnitude, for the selected dots.
2. **glTF 2.0 binary (.glb)**: one mesh with a `POINTS` primitive (POSITION, and a COLOR_0 or custom attribute encoding displacement if you justify it), metres, y up (glTF and the volume frame both use y up; say how the axes map).
3. **STL, dots as cubes** (binary STL): an axis-aligned cube per selected dot, edge length settable (default a stated fraction of the spacing), in millimetres.
4. **STL, closed surface** (binary STL): a watertight, consistently oriented (outward normals) surface around the displaced dots, for 3D printing. Method: build a scalar field on a grid (for example each displaced dot contributes within a radius), threshold it, and polygonise with marching cubes, padding the grid so the surface closes at the volume boundary. The method details are yours; the invariants are: every edge is shared by exactly two triangles, no degenerate triangles, normals point outward (signed volume positive), and output is in millimetres. Settable: field radius and iso level, with defaults that give one connected-looking shape for a typical swept region.
5. Optional, only if time allows after all of the above: OBJ points or cubes.

Every exporter writes through a writer or to a path, and returns counts (dots, vertices, triangles) for the UI. An empty selection, or a surface with no triangles, is an error with a clear message, never an empty file.

## Tests (red first)

Write each file and parse it back in the test (your own minimal readers, or a pinned dev-dependency such as a glTF parser):

- PLY: header, vertex count, values round-trip, little-endian.
- glb: valid header and chunk lengths, JSON parses, accessor count and min/max match the selection, buffer length and alignment correct.
- STL cubes: triangle count = 12 x selected dots, mm scale (a dot at 1 m appears at 1000), byte length = 84 + 50 x triangles.
- STL surface: watertight (each edge shared by exactly two triangles), outward normals, a single displaced dot gives a closed blob whose size follows the radius, a sphere-shaped region gives a volume within a stated tolerance of the analytic value, a region touching the volume boundary still closes.
- Adversarial: mismatched array lengths, NaN or infinite values, zero or negative spacing, threshold that selects nothing, a 5 cm full-volume snapshot (1,771,561 dots) exported without running out of memory (report time and file sizes).

## Constraints

- Ownership: only `engine/crates/sbf-export/**` and, if unavoidable, `engine/Cargo.toml` / `engine/Cargo.lock`. Do not edit `PLAN.md`, `experiments/**`, `sensing/**`, `docs/**`, or another crate. A parallel worker creates `engine/crates/sbf-core`; expect a `Cargo.lock` merge, which the coordinator resolves.
- Exact version pins (`=x.y.z`) for every dependency; prefer few dependencies.
- Every cargo build and test runs under `systemd-run --user --scope -p CPUQuota=600% cargo ...` (the studio host powers off near 85 C).
- Tests live in `engine/crates/sbf-export/tests/` with a README covering how to run and what each suite covers. Generated test files go to a temp directory, not the repo.
- English only. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (put all of this in your report)

- The first red run's summary line, then the final `cargo test` summary for the crate; complete output saved to `engine/crates/sbf-export/results/cargo-test.txt`; every failure quoted in full.
- Export times and file sizes at 10 cm and 5 cm for each format (full volume, and a synthetic displaced region), saved under `engine/crates/sbf-export/results/`.
- The public API in a short list for the E2 spec.
- If you can, one sample surface STL from a synthetic region checked by an independent tool available on studio (for example `admesh` or a Python script using a pinned mesh library in a temp venv), with its output; say what you used.
- Deviations from this spec or from TDD, stated honestly.
