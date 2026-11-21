# E7: Fluid shape exports (a smooth form at one time, and a motion trail over a time range)

Workflow: production feature, full TDD (global rules Section 5) for the geometry, the range model and the option handling; rendering verified by the screenshot mode (studio Vulkan, coordinator on the Mac with Metal) and by the user on the Mac.

## Context

Read `PLAN.md` in full first (Decisions, "Build phase" > "Contracts", E1 to E6 task notes) and `docs/specs/e6-playback-export-fixes.md`. User request (2026-11-21, zh_TW, translated): "Is there a fluid-modified export option, turning it into a smooth, flowing 3D shape?" Asked to choose, the user chose both of:

- **A. Fluid form at one time**: the displaced dots at the current time become one continuous, smooth, melted-looking surface (like liquid or clay), closed and printable.
- **B. Motion trail over a range**: between a start and an end time, the paths the dots moved through become a smooth flowing shape that shows how the body pushed the cloud.

Build A first and commit it, then B, in the same branch.

Today: `sbf-export` has `export_stl_surface` (marching tetrahedra over spheres of `surface_radius_m` around the selected dots, Smooth or Blocky), which at 10 cm spacing looks granular, not fluid. Export already uses the current state: in Playback, the state at the playhead (the file name carries the seconds). The user's take for local checks: `~/.local/share/spacebodyflow-oracle/20261121T135506-371616000Z.sbftake` (never commit it).

## Target

### A. Fluid form (new export kind "Fluid surface")

1. A smooth implicit field from the selected dots (all or displaced only, as today), whose extracted surface reads as one continuous body rather than beads: neighbouring dots merge, thin gaps close at high smoothness, and the surface has no visible grid steps or facets at the default settings.
2. One user control, **Smoothness** (0 to 1, default chosen by you and justified with renders), plus an optional **Detail** (grid resolution, with the resulting cell size and the estimated triangle count shown before export). Optionally weight dots by their displacement so the most pushed regions dominate; if you add it, make it a checkbox, default decided with renders.
3. **Remove small pieces**: islands below a volume threshold (settable, default small) are dropped, so the print has no dust.
4. Output: STL (mm) for printing; also PLY and glb (metres) of the same mesh for previewing in Finder / Quick Look and Blender.
5. **Preview in the app**: an Export option "Preview shape" draws the fluid mesh in the 3D view (semi-transparent or shaded, dots dimmed), recomputed off the UI thread when the time or an option changes (debounced), with a busy indicator; the view stays interactive. Turning it off restores the normal view.

Invariants for every A output: closed and every directed edge matched by its reverse when vertices are compared by written f32 positions; consistent outward orientation (positive signed volume); no zero-area triangles at output precision; deterministic (same snapshot and options give the same bytes); units as the Contracts (STL mm, PLY and glTF metres). Smoothing must not break closure (topology-preserving smoothing, or extraction from an already smooth field).

### B. Motion trail (new export kind "Motion trail", Playback only)

1. **Range on the timeline**: In and Out markers (buttons "Set In", "Set Out", "Clear range", and the keys I and O when no text field has focus), drawn as a highlighted span on the scrub bar; the range is clamped to the take and In < Out is enforced with a visible message.
2. Built by replaying the take over the range on a copy of the timeline (never moving the user's playhead), sampling every k steps (settable, default chosen by you).
3. Two styles:
   - **Swept volume** (default): one smooth, closed shape: the union over the range of the fluid field of the moving dots, with the same Smoothness and Remove small pieces controls as A. Printable.
   - **Flow lines**: smooth tubes along the paths of the dots that moved more than a threshold over the range (Catmull-Rom or similar through the samples), tube radius settable, the number of paths capped with the cap and the number dropped shown; each tube closed. For Blender and Rhino.
4. Same formats as A; the Preview shape toggle works for B too.
5. Long ranges: progress, a Cancel button, memory bounded (state the bound); never blocks the UI thread.

Invariants for B: the same mesh invariants as A for both styles (each flow-line tube closed); the export of a range on a take is deterministic; the replay gives bit-identical lattice states to `Timeline::seek_step` at the sampled steps (test it).

## Performance budgets (release, studio under the 300 % quota; state the Mac estimate if you cannot measure it)

- A at default settings on a 10 cm, 6 x 6 x 6 m volume with the synthetic dancer: under 5 s, and at 5 cm under 20 s; the triangle count shown before export within 20 % of the actual.
- B, Swept volume over 10 s of take at 10 cm: under 30 s, with progress.
- Live fps at 10 cm with Preview shape off stays within 5 % of 59; with it on, report the fps.

## Tests (red first)

- `sbf-export`: field and extraction (a single dot gives a near-sphere with volume within 5 % of the analytic value of your kernel's iso surface; two close dots merge into one component at high smoothness and stay two at low; the invariants above; Remove small pieces drops exactly the islands under the threshold; determinism), flow-line tubes (closed, count cap, threshold), formats and units (STL mm, PLY/glb metres, scale factor tested).
- `sbf-core` or `sbf-app` (wherever the replay lives): range replay matches `seek_step` bit for bit at sampled steps; range validation (In >= Out, outside the take, empty take).
- `sbf-app`: range model and key handling (I/O ignored while typing), option validation, triangle estimate, preview job debounce and cancel, export naming (`<take>-<in>-<out>-trail-<style>.<ext>` for B).
- Adversarial: Smoothness, Detail, radius or sampling values that are NaN, negative or huge are refused with a message, never a hang or an out-of-memory; a range export cancelled half-way leaves no partial file.

## Screenshots and renders

Extend the screenshot mode (stub data, no camera): (a) Preview shape on for A at the default Smoothness and at 0 and 1, (b) the range on the scrub bar with In and Out, (c) Preview shape for B Swept volume and Flow lines on the user's take if present locally, else on a synthetic take. Under 5 MB in total, in `engine/crates/sbf-app/results/screenshots-e7/`. These renders are how the coordinator and the user judge "fluid"; say what each shows.

## Constraints

- Ownership: `engine/crates/sbf-core/**` (only for replay over a range, if needed), `engine/crates/sbf-export/**`, `engine/crates/sbf-app/**`, `engine/Cargo.lock` (Cargo's changes). Do not edit `PLAN.md`, `docs/**`, `experiments/**`, `sensing/**`.
- New dependencies only if clearly better than writing it (exact pins, state why); prefer none.
- Every cargo command under `systemd-run --user --scope -p CPUQuota=300% ...` with `CARGO_BUILD_JOBS=4`; fps with the release build only.
- No camera; do not claim Mac, Finder, Quick Look or slicer behaviour.
- English UI. No emoji in markdown. Commit A, then B, on your branch, with messages that say why. Do not push.

## Acceptance (in your report)

- Red lines and the final `cargo test --workspace` summary lines (78 passed, 1 ignored before you); complete outputs under the crates' `results/`; every failure quoted in full.
- A table of the user's take exports at 2.0 s for A (Smoothness 0, default, 1) and for B over 0.5 to 3.5 s (both styles): triangles, bytes, time, components, closed check result.
- The measured budgets above.
- The screenshot list with what each shows.
- Deviations, stated honestly.
