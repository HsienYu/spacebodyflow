# Plan: spacebodyflow

Workflow: Hybrid verification (Section 7) -- user classified it as hardware / real-time (2026-11-16). Develop on studio, test on the Mac.

## Requirements (user, 2026-11-16)

- Track a dancer's skeleton with a camera first; WiFi CSI sensing is the next stage.
- The software defines a 3D volume and the point-cloud resolution.
- Between play and stop it records the direction limbs move through the cloud and how they push the cloud's flow.
- Two cloud modes: bounce (adjustable sensitivity and restitution), and persist (points stay where a limb moved them).
- A timeline records start to end and supports jog/shuttle scrubbing to study body-cloud relations.
- Other visualisations besides the point cloud.
- The 3D state at any time point, without the dancer, exports as a 3D model.
- Standalone application, real-time capable for live performance.
- Language: to be chosen with the user.

## Decisions (user, 2026-11-17)

- Sensing, stage 1: one ordinary RGB camera. The user sets the dancer's initial position and the volume size; room position comes from that calibration plus the pose model (monocular gives no absolute depth by itself).
- Point cloud: a regular 3D lattice of dots filling the defined volume, no image texture. Default volume 6 x 6 x 6 m; density and recording length are user settings.
- One dancer.
- Core engine in Rust. Sensing is a separate, swappable source behind a versioned stream; later sources: WiFi CSI or mmWave (comparison given to the user 2026-11-17, not decided).
- Performance machine: undecided; testing on the Mac (Apple M3 Max, 36 GB, macOS 27.2.1).
- Export consumers: any of Blender, Rhino, Unreal, 3D print -- support PLY and glTF at least, OBJ likely.
- Frame rate 25-60 fps; latency as low as possible.
- UI language: English only (user, 2026-11-17); no zh_TW strings needed in the app.
- Toolchain note: Mac rustc 1.89.0, studio 1.98.1; pin with rust-toolchain.toml.

## Decisions (user, 2026-11-20)

- lattice-viewer judged usable by the user ("上次的測試可以使用蠻好的"); 5 cm interactive fps not reported.
- Stage-1 sensing: two RGB cameras with triangulation, replacing monocular (closes the multi-camera decision of 2026-11-17).
- Calibration: taped floor marks at measured distances, not a printed ChArUco board.
- Cameras: any two of the MacBook built-in camera, an iPhone (Continuity Camera), an OBSBOT, or a USB webcam; the user picks them in the software by name ("都有可能 要可以選擇"). OBSBOT auto-tracking and zoom must be off; cameras stay fixed after calibration.
- Next build: the app sets the volume size and the dancer's initial position, records a take on a timeline, and exports STL in addition to PLY and glTF.
- STL export offers both: (a) each dot as a small cube, size settable, all dots or only displaced ones (for Blender and Rhino); (b) a closed, watertight surface around the displaced dots (for 3D printing).
- The dancer must not stay locked to the centre of the volume: the dancer moves through the volume as they move in the room; locking stays available as an option (user, mid-turn 2026-11-20: "舞者目前是鎖定在中心 要可以解鎖").
- App layout (user, after the first E2 screenshots): camera input, record and takes, timeline and export belong in a bottom transport bar with record, play, pause and stop; cameras are selected and started inside the app; the 3D view must zoom and rotate.
- Calibration gets its own screen in the app; the dancer walks to the middle and the operator sets the centre from there (user, 2026-11-20). Contract change: the placement offset is persisted in `Settings` (`room_to_volume_m`); when set, no auto-align on the first pose.
- Trackpad navigation only while Shift is held (user, 2026-11-20): Shift + two-finger scroll orbits, Shift + pinch zooms, Shift + Option + two-finger scroll pans; without Shift the trackpad does not move the view. Mouse unchanged.
- ~~No single-camera quick-test mode (user, 2026-11-21, "不需要")~~ superseded 2026-11-22: the user asked for one-camera use ("也要可以使用一台"). One camera is a supported mode (camera B None): depth from the feet on the floor plus MediaPipe world landmarks; known limit, jumps read as moving away from the camera.
- Live camera preview in the main view (user, 2026-11-22, "主要的 view 需要也有即時影像的 preview"): sensing sends small JPEG previews with the skeleton to the app.
- REC starts from a clean volume (user, 2026-11-21, after the first Mac trial): every dot returns to rest before recording, so a take holds only what happens while recording; a Reset dots button does the same in Live.
- The user previews exports in Finder / Quick Look (2026-11-21). Coordinator decision: PLY and glTF gain a Cubes geometry (default) that previews there; Points stays as an option for point-cloud tools.
- Export at a time point: already the playhead in Playback (told the user 2026-11-21). Fluid exports (user, 2026-11-21: "有變成流體修飾過的匯出選項嗎？變成一個流暢的3d形狀", chose both): (A) a smooth, closed fluid surface of the dots at one time, with Smoothness; (B) a motion trail over an In/Out range on the timeline (swept volume, or flow-line tubes). In-app Preview shape added so smoothness can be tuned without exporting.
- Tracking area and people (user, 2026-11-21: "動態追蹤只需要發生在校正框線內, 然後要可以切換追蹤單人或多人"; supersedes "One dancer" of 2026-11-17): motion tracking happens only inside the floor area enclosed by the taped calibration marks; people outside are ignored. A switch between Single and Multi. Single: the first person to enter is tracked until they leave, others ignored even if nearer the centre. Multi: up to 4 people at once (settable 1 to 4). Multi-person fps on the Mac is measured and reported first; the user sets the ceiling after seeing it.
- Classification (coordinator): engine features (volume, initial position, lattice sim, timeline, recording, export) are kept product work, so full TDD (Section 5) in a new crate, porting spike code through tests; two-camera sensing is hybrid (Section 7): calibration and triangulation math under tests, the camera path under a manual protocol.

## Tasks

- [done] Create repo on studio, private GitHub remote, and the Mac test checkout with push-to-checkout sync.
- [done] Goal captured (Requirements above).
- [done] Camera, scope and stack decided (Decisions above).
- [done] Spike scope agreed by the user (Spike phase below).
- [done] First manual protocol: `tests/manual/pose-latency.md`.

## Spike phase (Section 6 and 7; started 2026-11-17)

Time-box: about two working sessions per spike. At the end, report findings even if the question is only partly answered; do not expand scope silently. Findings are the deliverable; spike code is not promoted without TDD.

### Shared contract: pose stream v0 (coordinator-owned)

Every pose source sends one UDP datagram per frame to `127.0.0.1:9600` (configurable), UTF-8 JSON:

```json
{"v": 0, "source": "mediapipe|apple-vision|...", "frame": 123,
 "t_capture_ns": 0, "t_send_ns": 0,
 "space": "room|camera",
 "joints": [{"name": "left_wrist", "x": 0.0, "y": 0.0, "z": 0.0, "conf": 0.0}]}
```

- Times: the sender's monotonic clock in nanoseconds; `t_capture_ns` is the camera frame's capture time when the API gives it, otherwise the time the frame reached the process (say which in the source's notes).
- Units: metres. `room` space: origin at floor calibration point 0, x and z on the floor, y up (right-handed). `camera` space when floor calibration is not done.
- Joint names: lower_snake_case, the union of COCO-17 names plus `pelvis`, `neck`, `head` where the source has them. A source omits joints it does not produce.
- The engine turns joints into "influencers": capsules between connected joints with a radius and a velocity. Later sources (WiFi CSI, mmWave) may send influencers or points with velocity directly; that is stream v1, not now.

### Archived

Lattice model, findings (lattice-bench, pose-spike) and finished spike tasks: `docs/plan-archive/2026-11.md`.

### Tasks

- [todo] Findings and decisions: density ceiling, CPU vs GPU authoritative sim, pose path.

## Build phase (started 2026-11-20)

Engine work is kept product code: full TDD (Section 5). Two-camera sensing is hybrid (Section 7): calibration, pairing and triangulation math under tests; the camera path verified by the user on the Mac with `tests/manual/two-camera.md`. Nothing on studio, and nothing over SSH to the Mac, can open a camera, so no worker claims camera behaviour. Production code never depends on `experiments/`; spike code moves by copy, red then green. Specs: `docs/specs/`.

### Contracts (coordinator-owned)

- **Pose stream v0, unchanged**, plus (2026-11-22: one-camera sources send `"source": "mediapipe-mono"`; same schema): default UDP target and engine listen address `127.0.0.1:9600` for every source and the engine (the viewer's 9601 was a spike-only workaround). The two-camera source sends `"source": "mediapipe-stereo"`, `"space": "room"`. `conf` in [0, 1]: a joint triangulated from both cameras carries the lower of the two per-camera confidences; a joint seen by only one camera is placed on that camera's ray at the distance of its last triangulated position if that is at most 0.5 s old, with `conf` = 0.5 x the camera's confidence (so conf <= 0.5 marks a one-camera joint); otherwise it is omitted. `t_capture_ns` is the earlier of the two paired frames' arrival times.
- **Room frame** (defined by the taped marks): origin at mark 0 on the floor, x and z on the floor, y up, right-handed, metres.
- **Volume frame** (engine): origin at a floor corner of the volume, x in [0, W], y in [0, H], z in [0, D], y up, metres. Volume = room + `room_to_volume` offset (translation only in this phase; the tape x axis is the volume x axis).
- **Dancer placement** (engine):
  - `Free`: joints move with the dancer. `room_to_volume` is set by "Align": offset = initial position - current pelvis floor position (x, z; y offset 0). Default for `space: room` streams. Align happens on demand and automatically on the first pose after connect.
  - `Locked`: pelvis pinned to the initial position (x, z on the floor; pelvis height from the pose), limbs relative to it; the spike viewer's behaviour.
  - A `space: camera` stream can only be `Locked`; `Free` is refused with a visible reason.
  - Initial position: (x, z) in the volume frame, default the volume centre, settable.
  - Persisted centre (2026-11-20): `Settings.room_to_volume_m: Option<[f32; 3]>`, set by Set center (1 s pelvis average after a countdown, refused if the pelvis moved more than 0.10 m) or Align; when `Some`, it is used as is and auto-align on the first pose is skipped; `None` keeps the auto-align.
- **Snapshot** (the only input to export; defined in `sbf-export`, `sbf-core` converts into it): `volume_size_m: [f32; 3]`, `spacing_m: f32`, `rest`, `position`, `velocity`: `Vec<[f32; 3]>` of equal length, volume frame, metres and m/s. No dancer geometry.
- **Export units**: PLY and glTF in metres (glTF is metres by definition); STL in millimetres (slicers read STL as mm), with the scale factor tested.
- **Pose stream v1** (2026-11-21, for single and multi-person; v0 stays valid): one UDP datagram per frame (never one per person: the engine keeps only the latest datagram), UTF-8 JSON `{"v": 1, "source", "frame", "t_capture_ns", "t_send_ns", "space", "mode": "single|multi", "detected": n, "outside": n, "people": [{"id": u32, "joints": [...]}]}`. `joints` as v0. `people` holds only people inside the tracking area, at most the max; an empty list is valid (nobody inside: no influencers). `id` is stable for a track and never reused within a sensing session. `detected` = people seen this frame after cross-camera matching, `outside` = how many of them were rejected by the area. The engine accepts v0 (one person, id 0) and v1; any other `v` is refused as today.
- **Tracking area** (sensing implements, the app draws): the convex hull, on the floor, of the marks in `sensing/marks.json` with y = 0, in the room frame, grown by `--area-margin` metres (default 0). A person's floor point is the mean (x, z) of the two ankles when both are present, else the pelvis (x, z). Enter: floor point inside the area. Leave: floor point more than 0.10 m outside, or the track lost for more than 1.0 s. Single mode: the earliest-entered person still inside is the one sent; when they leave, the next earliest-entered inside takes over.
- **Sensing launch flags** (added): `--people single|multi` (default single) and `--max-people N` (1 to 4, default 4, ignored in single). The app passes them at Start; changing them restarts the source with a visible notice.
- **Engine with several people**: influencers from every person in the packet. Multi mode requires `Free`; `Locked` is refused with a visible reason (same pattern as camera space). Set center and the first-pose auto-align need exactly one person in the packet, else they refuse with the reason. Takes store the people; the take format version is bumped and every older take still loads (the stored `Packet` is bincode, so the old layout needs a legacy path).
- **Engine layout**: Cargo workspace `engine/` (members `crates/*`, toolchain 1.98.1). `crates/sbf-core` (volume, lattice, sim, pose input, placement, recording, timeline), `crates/sbf-export` (PLY, glTF, STL), later `crates/sbf-app` (window and UI). Each worker owns only its crate; the coordinator resolves `engine/Cargo.lock` at merge.

### Tasks

- [todo] S1 two-camera sensing (`sensing/`, `tests/sensing/`, `tests/manual/two-camera.md`): spec `docs/specs/s1-two-camera-sensing.md`. Code merged 2026-11-20 (9631e43): 17 synthetic tests rerun green by the coordinator; the Swift capture helper builds on the Mac and lists the built-in camera, the iPhone (Continuity) and virtual cameras by name and uniqueID (deprecated `devices(for:)` API, works on macOS 27.2.1). Stays [todo] until the user runs the manual protocol. Worker deviations: red run was a collection error; the UDP end-to-end and bone-analysis tests were written after their code; `tests/sensing/README.md` is thinner than Section 5 asks. Pipe capture: AVFoundation drops late frames while the pipe is full, so a frame can be about one period old when read; latency is measured from arrival in Python and excludes that.
- Finished build tasks (E1 engine core; X1 export; E2 app; E3 bottom transport bar, in-app camera control and trackpad ; E3 fix; E4 in-app calibration screen and Set center from the dancer; E5 storage location; E6 playback, recording and export fixes from the user's firs; E7 fluid shape exports; S2 sensing; E8 engine and app; Export folder picker and visible export errors; Trail range no longer blocks export; Calibration unblocked; Calibration marks preset from the volume) are in `docs/plan-archive/2026-11.md`, "Build phase finished tasks".
- [todo] Cross-vendor review of S1, E1, X1 (Claude Opus 5.5 high, since Codex writes them). Coordinator (Opus 5.5) spot-reviewed at merge: S1 core and runtime read in full, E1 placement and take-corruption tests, X1 output checked independently. A full line-by-line review is still open.
- [done] Calibration feedback (user, 2026-11-22: "可以有校正失敗的顯示", "存好的 marker 不會讀取 讓我下次可以微調"). Coordinator, Full TDD (merge ee81066): FAILED banner in red above 5 px per camera with causes; red Input-status reason while tracking (all A/B pairings refused, or people only outside the area) from the newest sensing log line; the last Calibrate's clicks restored per camera uniqueID on opening calibration (cleared with a note if the image size changed). Green: workspace 133 passed, 0 failed, 5 ignored (`engine/crates/sbf-app/results/calibration-feedback-tests.txt`).
- [todo] Lens (checkerboard) correction for the wide-angle cameras (user chose the checkerboard, 2026-11-22: "沒有線性鏡頭模式"). Hybrid (Section 7). Code done, coordinator, merge c3ed500: printable `sensing/checkerboard-9x6-A3.pdf`/`.svg` (9 x 6 inner corners, 35 mm, detection checked); app Lens row (Capture board frames every 0.5 s up to 80 per camera into `sensing/runs/lens-frames/<hex id>/`, Compute lens, Delete frames, per-camera result or red failure); sensing `--lens-from-frames` (findChessboardCornersSB, calibrateCamera k1 k2 p1 p2 k3, RMS over 2 px or fewer than 10 boards refused) writing `sensing/runs/lens/<hex id>.json`; `calibrate_from_clicks` and live landmarks undistorted with it; pixels the model cannot map are dropped or refused. Red: 12 of 12 new pytest and 4 of 4 new Rust tests failed on stubs; green: sensing 70 passed (`tests/sensing/results/lens-pytest.txt`, local), workspace 137 passed, 0 failed, 5 ignored (`engine/crates/sbf-app/results/lens-tests.txt`). Mac check of the CLI with 12 rendered distorted frames plus 2 blank: board in 11, f 692 vs 700 px, RMS 0.13 px (dummy id, files removed). Stays [todo] until the user runs `tests/manual/lens-calibration.md` with the real cameras. Deviation: an unmappable click error names its index among the clicked marks, not the mark number.
- [done] Calibration point fine-tuning and test tolerance (user, 2026-11-22: "有可能選擇單點去微調嗎？", "就算我微調 也一直會出現紅色無法通過 我們應該先可以設定容忍值"). Coordinator, Full TDD (merge d5973af). Fine-tuning: click a point to select it (yellow ring), arrows 1 px (Shift 10 px), click elsewhere moves it, Esc deselects; zoom centres on the selected point; preview height follows the camera aspect (was 240 px). Tolerance: 5 px normal, 10 to 50 px quick test, in the Input bar and the calibration screen, saved in tracking.json, changes the verdict (passes with a reduced-accuracy note) and is sent as `--tolerance-px` above 5, which raises the matching RMS cap, the per-joint residual (8 to max(8, 2N) px) and the ankle/pelvis checks (20 to max(20, 2N) px); defaults unchanged. Red: 4 of 4 point-select, 2 of 3 Rust and 4 of 4 pytest tolerance tests failed on stubs; green: workspace 144 passed, 0 failed, 5 ignored (`engine/crates/sbf-app/results/tolerance-tests.txt`), sensing 74 passed (`tests/sensing/results/tolerance-pytest.txt`, local). Synthetic check: camera B pitched 2 degrees (about 31 px) tracks nobody by default and one person with tolerance 30. Mac: release build contains it; the Mac venv shows `--tolerance-px`. Not verified with the real cameras (user).
- [todo] Live camera preview in the main view. Hybrid. Code done, coordinator, Full TDD (merge 29b03a3): sensing `encode_preview`/`PreviewSender` (480 px JPEG with skeletons, one UDP datagram, at most 10 per second per camera, `--preview-target` default 127.0.0.1:9610, `--no-preview`); app `live_preview` (zune-jpeg =0.5.15, already in the tree via image/tiff; malformed, truncated or mismatched packets refused and counted), thumbnails top-right, Display > Camera preview. Red: 4 of 4 pytest, 2 of 3 Rust (the hostile test passed on the always-error stub); green: workspace 147 passed, sensing 78 passed. Screenshot `live-preview.png` from a sensing-made packet inspected. Stays [todo] until the user sees it with the real cameras.
- [todo] One-camera mode (camera B None). Hybrid. Code done, coordinator, Full TDD (sensing 67b0032, merge c2b77fc): `lift_mono` (ankle rays to the floor at 0.07 m, joints on their own pixel rays at depth offsets from MediaPipe world landmarks, last pelvis depth for hidden ankles), `MonoTracker` (same area, entry-order and output rules), `run_mono` (source `mediapipe-mono`, same log fields), one-camera click calibration; app: "None (one camera)" for B, start without `--cam-b`, calibration screen, clicks, results, verdict, restored clicks and lens step follow the camera count. Red: 7 of 7 pytest and 4 of 4 Rust; the fake-camera smoke test found the calibration path default bound at definition time (fixed). Green: workspace 151 passed, 0 failed, 5 ignored (`engine/crates/sbf-app/results/one-camera-tests.txt`), sensing 87 passed (`tests/sensing/results/one-camera-pytest.txt`, local). Mac: release build contains it, sensing imports. Assumption to verify on the Mac: MediaPipe world landmarks are camera-aligned with z away from the camera (`tests/manual/one-camera.md` step 5 and the corner positions check it). Stays [todo] until the user runs that protocol.
- [todo] Sensing restart, annotated one-camera preview, Center on taped area (user, 2026-11-22: "單人模式還是會捉到多人 並且不在區域內 以及點擊開始後 沒有影響空間", "可以多做一個把空間移動到範圍內的功能嗎"). Full TDD for the logic, hybrid for the view. Code done, coordinator (merge bc401dd). Cause of "no effect": after Stop then Start sensing numbers frames from 0 again and `PoseTracker::ingest` refused every packet until the count passed the old one (Mac runs: 1458 frames, then restarts at 0), and the refused step also skipped the simulation step; a lower frame with a newer capture time is now a new stream. Single mode keeps MediaPipe at 3 poses so the tracker can choose the person inside the tape; the one-camera preview is now drawn after tracking (tracked in colour, others grey, taped area projected through the calibration and lens, foot points green or red). `center_on_area` and a "Center on taped area" button put the floor marks' area in the middle of the volume. Red: 2 of 3 new Rust core tests (the stale-frame guard already passed), the 3 area tests (missing function), the new pytest module (missing functions). Green: workspace 157 passed, 0 failed, 5 ignored; sensing 95 passed here and on the Mac; Mac release build done. Not checked: the button and the overlay on screen. Evidence from the user's run: pelvis height in `runs/mono-20261122T152448181669Z/joints.csv` was 0 to 0.3 m in most frames (a standing adult is 0.8 to 1.0 m), so one-camera depth is wrong for most frames; the overlay should show whether the calibration or the lift is at fault. Two-camera preview still draws every detection in colour.
- [todo] Packaged copy for another Mac (user, 2026-11-22: "可以打包編譯好"). Deployment workflow. Code done, coordinator (merge 71c660e): `scripts/package-mac.sh` builds `dist/spacebodyflow-mac-<commit>.zip` (144 MB; release app, camera helper, pose model, `marks.json`, standalone Python 3.11.18 from uv with the sensing packages, `spacebodyflow.command`, bilingual `README.txt`); `sensing/run-mac.sh` uses the bundled Python when present and skips the Swift build when only the helper is shipped. Checked on the build Mac: unpacked into a temp folder with PATH `/usr/bin:/bin`, the 5 cameras listed, no venv created, sensing suite 95 passed with the bundled Python, `otool -L` shows system libraries only for the app and helper. Built package: `~/GitRepos/spacebodyflow/dist/spacebodyflow-mac-71c660e.zip` on the Mac. Stays [todo] until it runs on the second Mac (app window and camera permission there not checked).
- [todo] User tries the app on the Mac: `./engine/run-app-mac.sh` (synthetic dancer), judge look, controls, fps at 10 and 5 cm, record, timeline, export into Blender or a slicer.
- [todo] User runs `tests/manual/two-camera.md` on the Mac with taped marks and two cameras; results recorded here.

## Handoff Log

Entries from 2026-11-16 to 2026-11-22 13:54: `docs/plan-archive/2026-11.md`.

### 2026-11-22 14:04 CET -- Claude Code (coordinator, user-driven session)
- State: User calibrated on the Mac (8 floor marks, preset 2.4 x 1.7 m, all clicked in both views) and started Single tracking; nobody was detected. Sensing log: calibration RMS 13.3 px (A) and 28.8 px (B), matching threshold 18.6 px, `people=0.0`, `refused_pairs` about equal to the per-camera detections every second, so every A/B pairing is refused as geometrically inconsistent.
- Decisions: Not a code fault in the new calibration path. Analysis of the user's clicks on studio: no floor aspect ratio fits (best B still 23 px); the four midpoints miss the corner homography's prediction by up to 33 px (A) and 71 px (B), which a pinhole model with any rectangle cannot explain. Most likely lens distortion: both feeds are action-camera live views through Cam Link 4K with the camera HUD visible and a very wide view, and the calibration model has no distortion term; B's mark 2 is at the bottom image edge (y 1068 of 1080). Untaped or mis-measured midpoints would also do it.
- Next steps: User sets both cameras to a linear / distortion-corrected lens mode and clean HDMI output (no HUD), keeps marks away from the image edges, checks the tape positions, recalibrates (green below 3 px, at most 5 px). If the cameras have no linear mode, add a radial distortion term to `sensing/core.py` `calibrate` (needs more marks than 8 or a checkerboard step) -- ask the user first. Consider surfacing `refused_pairs` and a red-RMS warning in the app status.
- Open questions: Which camera models these are and whether they have a linear lens mode.

### 2026-11-22 14:21 CET -- Claude Code (coordinator, user-driven session)
- State: Calibration feedback merged (ee81066) and lens correction merged (c3ed500), both pushed and built on the Mac (task notes). PLAN.md archived to 16.9 KB: handoffs 2026-11-21 22:00 to 2026-11-22 13:54 and the 15 finished build tasks moved verbatim to `docs/plan-archive/2026-11.md`.
- Decisions: Checkerboard frames are saved from the app's own previews (no second camera session, no OpenCV in the app); lens files are named by the hex of the camera uniqueID so Rust and Python find them without a hash dependency; the standard 5-coefficient model, since the cameras' FOV estimated about 62 to 85 degrees under the wrong model and the synthetic 108-degree test recovers f within 1.5 %.
- Next steps: User prints the board, runs `tests/manual/lens-calibration.md`, then Calibrate (points kept) and a Single tracking test. If the lens RMS stays high or edges fail, consider the rational or fisheye model.
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (2.4 x 4.0 x 1.7 m with y = 4.0 m height; the user may have meant z as height).

### 2026-11-22 14:37 CET -- Claude Code (coordinator, user-driven session)
- State: Point fine-tuning and calibration tolerance merged (d5973af), pushed, built on the Mac (task note).
- Decisions: Tolerance as presets in a combo (5, 10, 20, 30, 50 px), not a drag value, so a running sensing source restarts once per change; only values above 5 are sent, so the default sensing behaviour is byte-for-byte the same command line as before.
- Next steps: User tests tracking with a raised tolerance, then does the lens step to get back under 5 px for real use.
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (y = 4.0 m height).

### 2026-11-22 15:08 CET -- Claude Code (coordinator, user-driven session)
- State: Live camera preview (29b03a3) and one-camera mode (c2b77fc) merged, pushed, built on the Mac (task notes). Both [todo] until the user checks them with real cameras.
- Decisions: Preview frames travel from sensing (which owns the cameras) to the app as one JPEG datagram each rather than a second camera session in the app; one-camera depth from floor contact with each joint on its own image ray, so the skeleton always lines up with the image and only relative depth comes from MediaPipe.
- Next steps: User runs `tests/manual/one-camera.md` and looks at the preview while tracking; if MediaPipe world z points the other way, flip the sign in `lift_mono` (crouch and lean tests show it).
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (y = 4.0 m height).

### 2026-11-22 15:13 CET -- Claude Code (coordinator, user-driven session)
- State: User: "preview 攝影機開了就斷掉了". Cause: macOS refuses UDP datagrams larger than the socket send buffer (net.inet.udp.maxdgram 9216 bytes; measured on the Mac: 9300 bytes "Message too long"); preview JPEGs of real frames are 10 to 30 KB, so only the first dark frames arrived, and the send error was swallowed. Fixed (merge 57482f9): both senders request a 64 KB send buffer and a failed preview send prints one warning; sensing 89 passed. Verified on the Mac: a 27370-byte preview sent and received, 0 errors. Sensing must be restarted (Stop, Start) to load it; the app needs no rebuild.
- Decisions: Fix the socket rather than shrink previews below 9 KB; the same limit would have broken multi-person pose packets.
- Next steps: User restarts the camera source and checks the preview. The user's one-camera run (tolerance 50, RMS 13.8 px, no lens step) counted people mostly as outside: the floor position from a 13.8 px calibration without the lens model is likely off; the lens step and a corner check (`tests/manual/one-camera.md` step 1) come next.
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (y = 4.0 m height).

### 2026-11-22 16:37 CET -- Claude Code (coordinator, user-driven session)
- State: Restart rejection fixed, annotated one-camera preview and Center on taped area merged (bc401dd), pushed, built on the Mac (task notes). [todo] until the user checks them.
- Decisions: A restart is recognised by a lower frame number with a newer capture time (both monotonic per sender), so reordered or repeated datagrams are still refused. Centering uses the bounding box of the floor marks' hull and keeps y at 0.
- Next steps: User restarts sensing and checks the yellow outline against the real tape; if it is off, lens step and recalibration; if it matches but the feet land outside or pelvis heights stay near the floor, revisit the depth offset in `lift_mono`. User asked how to move the app to another Mac for testing: answered with options; a packaging script is not built yet.
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (y = 4.0 m height); packaging for a second Mac.

### 2026-11-22 16:42 CET -- Claude Code (coordinator, user-driven session)
- State: Packaged copy for another Mac merged (71c660e), built on the Mac at `dist/spacebodyflow-mac-71c660e.zip`, checked in a clean environment there (task notes). [todo] until it runs on the second Mac.
- Decisions: Bundle a standalone Python with the packages installed instead of a venv (venvs hold absolute paths) or a first-run pip install (needs network and Homebrew Python). Not signed or notarised; the user removes the quarantine flag once. Calibrations and lens models are not copied; `marks.json` is.
- Next steps: User copies the zip to the second Mac, follows `README.txt`, and reports whether the app window opens and the cameras start.
- Open questions: Dots leaving the volume; fluid file size; volume axes on the Mac (y = 4.0 m height); whether the second Mac is Apple Silicon (the package is arm64 only).
