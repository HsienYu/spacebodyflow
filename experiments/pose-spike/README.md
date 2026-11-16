# Pose source comparison spike

Workflow: time-boxed prototype plus hybrid manual verification. This directory is isolated from production. It compares one RGB camera through MediaPipe Pose Landmarker and Apple Vision 3D. Both send pose stream v0 JSON to the Rust UDP receiver; the receiver writes joint-coordinate CSV only, without frames or video.

## Mac setup and run

Run from the Mac's own Terminal, because camera access is denied to SSH sessions. Have Rust with toolchain 1.98.1, Swift 6.4.2, Xcode tools, and `/opt/homebrew/bin/python3.11` installed. The launcher creates `.venv`, installs exact Python versions, verifies the official model SHA-256, builds both binaries, and starts a receiver and source. Escape stops MediaPipe; Ctrl-C stops either source. The printed CSV path and summarize command refer to the run just recorded.

```sh
./experiments/pose-spike/run-mac.sh mediapipe --marks '0,0;2,0;2,2;0,2' --fov 60
./experiments/pose-spike/run-mac.sh apple-vision --marks '0,0;2,0;2,2;0,2' --image-points 'u0,v0;u1,v1;u2,v2;u3,v3' --fov 60
```

For Apple Vision, obtain image pixel coordinates from a 1280x720 camera still or preview, in top-left image coordinates, in the same order as room marks. The CLI image points must match the active camera resolution; use `--device 'Exact Camera Name'` if needed. This CLI entry is the time-boxed substitute for a click window. MediaPipe shows the first frame and asks for four clicks in order, then Enter; Escape skips calibration. Skipping calibration gives `space: camera`. To skip Apple Vision calibration, omit both point flags.

The receiver can run separately: `receiver/target/release/pose-receiver listen --bind 127.0.0.1:9600`. Each source accepts `--target 127.0.0.1:9600`. The receiver creates `runs/<source>-<UTC timestamp>/pose.csv`; runs are gitignored. If two runs start in the same second with one receiver, use separate runs after stopping the receiver.

## Calibration and summary

Tape four non-collinear floor marks and enter their room `(x,z)` coordinates in metres. Mark 0 is the room origin; x and z lie on the floor, y points up. Enter the image points in the same order. The default room square is `0,0;2,0;2,2;0,2`. MediaPipe estimates the ankle midpoint's floor position by image homography, then rotates its metre-scale world landmarks with a floor-plane camera pose from `solvePnP` and an approximate focal length set by `--fov`. Apple Vision uses a planar homography pose decomposition with the same approximate field of view. Both are monocular approximations, not measured absolute depth. Keep the camera fixed after calibration.

The summary uses seconds from the first **received** packet for `--static-window` and the mark file's `start_s,end_s`. Edit a copy of `marks-example.csv` with the actual mark windows. Example:

```sh
./experiments/pose-spike/receiver/target/release/pose-receiver summarize experiments/pose-spike/runs/mediapipe-YYYYMMDDTHHMMSSZ/pose.csv --static-window 0..10 --marks experiments/pose-spike/marks-example.csv
```

The receiver prints budget and PASS/FAIL for pose rate (25 fps), processing latency median/p95 (40/60 ms), static hip/wrist 3D jitter (3/5 cm), median horizontal hip error per floor mark (20 cm), and tracking loss (strictly below 5%). Empty-joint frames count as tracking loss; malformed and wrong-version datagrams are counted and skipped. Frame sequence gaps are diagnostic. Glass-to-glass latency needs the optional phone filming protocol. See `tests/manual/pose-latency.md` in the project root.

Timestamps: MediaPipe uses `time.monotonic_ns()` just after OpenCV returns a frame, because OpenCV gives no host-monotonic camera exposure timestamp. Apple Vision uses `DispatchTime.now().uptimeNanoseconds` at sample-buffer callback entry, because the CoreMedia presentation timestamp is not proven to share that clock. Both set send time just before JSON send. Receiver time is Unix epoch nanoseconds for CSV ordering; it is not used in processing-latency subtraction. Camera buffering before callback is thus excluded from measured processing latency.

MediaPipe model: Google's [official full float16 task bundle](https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_full/float16/latest/pose_landmarker_full.task), SHA-256 `4eaa5eb7a98365221087693fcc286334cf0858e2eb6e15b506aa4a7ecdcec4ad` as downloaded on 2026-11-17. The script refuses a changed bundle. MediaPipe full model may miss the 25 fps target on CPU. Calibration quality depends heavily on mark clicks, field-of-view estimate, and visible ankles. Apple Vision's 3D joints and camera axes require live validation; its coordinate transform is provisional.

## Findings

On the studio Linux host, the receiver's Rust unit tests and synthetic Python calibration tests were run; outputs are in `results/`. The official MediaPipe model checksum was measured. No studio camera was used, no frames were recorded, and neither the Swift package nor actual Mac camera throughput was verified. The coordinator must build Swift on the M3 Max and correct any macOS API or Swift 6 concurrency errors before the user executes the manual protocol. No fps, latency, jitter, position error, or tracking-loss claim can be made yet for either camera source.
