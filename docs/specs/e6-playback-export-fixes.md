# E6: Playback, recording and export fixes from the user's first Mac trial

Workflow: bug fixes in production code, full TDD (global rules Section 5): every fix starts with a test that fails on current `main` for the reason below, quoted in your report.

## Context

Read `PLAN.md` in full first (Decisions, "Build phase" > "Contracts", the E1 to E5 task notes). The user tried the app on the Mac on 2026-11-21 and reported (zh_TW, translated): "export has nothing in it and does not follow the file format; after opening a take, dragging the timeline does not show the take, it falls back to the live simulation". The coordinator reproduced every cause below on studio with the user's own take. The take file is not in the repository; a copy is at `~/.local/share/spacebodyflow-oracle/20261121T135506-371616000Z.sbftake` (10 cm, 3 x 3 x 3 m, Persist, Locked, 250 steps, synthetic dancer). Use it only as a local oracle; never commit it. Build small synthetic fixtures for the tests.

## Causes and required fixes

### 1. Opening a take does not load the take's first frame (`sbf-core`)

`Timeline::new` builds `Lattice::new(&take.settings)` (all dots at rest) and never restores keyframe 0. Measured on the user's take: right after `Timeline::new`, 0 dots displaced; after `seek_step(0)`, 11,588 displaced (max 2.84 m). PLAY from open simulates from the rest grid (after 60 steps: 1,045 displaced, whereas `seek_step(60)` gives about 11,589). The first scrub then jumps to the real state, which the user read as "back to live". Export right after opening exports the wrong (rest) state.

Invariants:
- `Timeline::new(take).lattice()` is bit-identical to the lattice after `seek_step(0)` on the same take.
- Playing from open for N steps gives the bit-identical lattice that `seek_step(N)` gives (the E1 bit-identical-seek guarantee, now from open too), for N across at least two keyframe intervals.

### 2. REC must start from a clean volume (`sbf-core` and `sbf-app`; user decision 2026-11-21)

In Persist mode, dots pushed during live simulation before REC become frame 0 of the take. User decision: REC first returns every dot to rest (position = rest, velocity = 0), so a take contains only what happens while recording. Add a "Reset dots" button (Simulation panel) that does the same in Live, refused while recording or in Playback with the reason shown.

Invariants: keyframe 0 of a new take equals the rest lattice; nothing else in the take format changes (old takes still load); the live engine's settings and placement offset are untouched by the reset.

### 3. Export destination sticks to the previous file name (`sbf-app`)

`start_export` writes the computed path back into `self.export_path`, and the next export uses a non-empty field as the destination. A second export in another format reuses the old file name: `create_new` fails with "File exists", and after the user deletes the file the new format's bytes are written under the old extension.

Required behaviour (move the decision into `lib.rs` so it is testable without a window):
- The default destination is recomputed for every export from the current take or "live", the current time and the current format.
- The destination field is a user override only when the user typed in it; after an export, the field shows the written path but does not become an override.
- If an override's extension does not match the format, the correct extension is used (replace a known export extension, otherwise append).
- An existing file is never overwritten and never an error by itself: add `-2`, `-3`, ... before the extension.

### 4. STL surface with "Displaced only" fails (`sbf-export`)

On the user's take at 2.0 s with the app defaults (displaced only, default threshold, smooth surface), `export_stl_surface` returns `invalid export option: degenerate triangle at output precision`, and `export_to_path` removes the partial file, so the surface the user wants for 3D printing is never written. Likely source: the tetrahedral extraction emits zero-area triangles where the iso surface passes through or very near a grid vertex; find and fix the actual cause.

Invariants: the output is closed and every directed edge is matched by its reverse when vertices are compared by their written f32 millimetre positions (the coordinator's independent check from X1); no zero-area triangles at output precision; the smooth sphere volume error stays within 5 % at 5 cm; units stay millimetres. Regression test: a small synthetic snapshot that reproduces the failure on current `main` (derive it; check it against the user's take, which must then export successfully with every option combination in the app's Export group).

### 5. PLY and glTF show nothing in Finder / Quick Look (`sbf-export`, `sbf-app`; coordinator decision from the user's answer)

The user previews exports in Finder / Quick Look. PLY and glTF currently hold points only, with no faces, so they show nothing there (and Blender shows only loose vertices). Add a geometry choice for PLY and glTF: "Cubes" (each selected dot as a small closed cube mesh, edge from the existing cube-edge option, metres) and "Points" (the current output, unchanged bytes). Default "Cubes". The UI says in one short line that Points is for point-cloud tools (Blender geometry nodes, CloudCompare) and does not preview in Quick Look. Colour by displacement stays where the format carries it.

## Also

- A visible mode label over the 3D view: "LIVE" or "PLAYBACK <take name> <time>", so the user always knows what is shown.
- After each export the bar shows the format, counts, size and path, and an error is shown in the bar in full.

## Tests (red first)

- `sbf-core`: items 1 and 2 invariants; old take files still load.
- `sbf-export`: item 4 regression and invariants; item 5 cube geometry for PLY and glb (counts, closed cubes, metres; glb validated as the X1 tests do) and Points bytes unchanged from current `main` for a fixed fixture.
- `sbf-app`: destination logic (fresh default per export, format switch, typed override kept, extension fixed, numbered suffix on collision, `..` still refused); REC resets dots; Reset dots refused while recording or in Playback; export from Playback right after Open exports the take's state, not the rest grid.
- Adversarial: an override naming an existing file is not overwritten; an override with a misleading double extension (`a.stl.ply` for STL) ends in `.stl`.

## Constraints

- Ownership: `engine/crates/sbf-core/**`, `engine/crates/sbf-export/**`, `engine/crates/sbf-app/**`, `engine/Cargo.lock` (Cargo's own changes). Do not edit `PLAN.md`, `docs/**`, `experiments/**`, `sensing/**`, `tests/**` outside the crates.
- No new dependencies unless unavoidable (then exact pins).
- Every cargo command under `systemd-run --user --scope -p CPUQuota=300% ...` with `CARGO_BUILD_JOBS=4`; fps with the release build only; release fps at 10 cm on studio stays within 5 % of 59.
- No camera access; do not claim Mac or Quick Look behaviour (the coordinator and the user check it).
- English UI. No emoji in markdown. Commit on your branch with messages that say why. Do not push.

## Acceptance (in your report)

- For each item 1 to 5, the red test name and its failure line on current `main`, then the green run.
- Final `cargo test --workspace` summary lines (69 before you); complete output under the crates' `results/`; every failure quoted in full.
- The user's take exported in every format and option combination (a table: format, geometry, selection, counts, bytes, ok or error), and the STL directed-edge check result for the surface files.
- Release fps at 10 cm on studio.
- Deviations, stated honestly.
