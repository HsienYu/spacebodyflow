# Manual protocol: pose latency and room position (Mac, ordinary camera)

Written before implementation (Section 7). Executed by the user at the Mac's own terminal, because macOS denies camera access to processes started over SSH.

## Setup

1. Mac (M3 Max) on power, other camera apps closed (OBS, Zoom, OBSBOT).
2. Camera: built-in FaceTime HD, or a USB webcam on a tripod at about 1.5 m height, looking at the floor area. Record which.
3. Mark 4 floor points with tape at known room coordinates (metres), for example a 2 x 2 m square: (0,0), (2,0), (2,2), (0,2). Record the coordinates used.
4. Mark the dancer's start position on the floor.
5. Lighting as close to the performance as possible; record it (daylight, room lights, stage light).

## Actions

For each pose source (MediaPipe, Apple Vision 3D):

1. Run the source with its run script; click or enter the 4 floor points when asked (floor calibration).
2. Stand at the start mark for 10 s (static).
3. Walk to each of the 4 floor marks and stand 5 s on each.
4. 30 s of free movement: arm sweeps, a turn, a crouch, a jump, one fast arm swing.
5. Stop; the source writes its log (CSV) under `experiments/pose-spike/runs/<source>-<timestamp>/`.

## Expected behaviour and budgets

| Measure | How | Target |
|---|---|---|
| Pose rate | frames with a skeleton per second, from the log | >= 25 fps, aim 30+ |
| Processing latency | capture timestamp to stream-send timestamp, median and p95 | median <= 40 ms, p95 <= 60 ms |
| Static jitter | joint position standard deviation during step 2 (room coords) | <= 3 cm for hips, <= 5 cm for wrists |
| Room position error | estimated hip floor position vs each tape mark during step 3 | <= 20 cm |
| Tracking loss | frames without a skeleton during step 4 | < 5 % |
| Glass-to-glass latency (optional) | film the dancer and the preview window with a phone at 240 fps, count frames between a hand clap and its on-screen skeleton | record only |

## Evidence

Paste the source's summary output (fps, latency median/p95, jitter, position error, loss) per source into PLAN.md, with camera, lighting and date. Keep the raw CSV logs out of git if they exceed 5 MB.
