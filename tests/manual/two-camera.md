# Two-camera Mac verification

Run on the Mac's local Terminal, not SSH. No frames or video are saved by the source. Use bright, stable lighting. Fix both cameras on tripods, 60 to 90 degrees apart around the 2 x 2 m area, with every mark and the whole dancer visible in both. Disable OBSBOT tracking, pan, and zoom. Keep all mounts and zoom unchanged after calibration.

## Tape and measure

Measure floor coordinates in metres with a tape measure. Label 0 at the origin. The example uses eight floor marks and one height mark:

```text
z=2   3 -------- 6 -------- 2
       |                     |
z=1   7         8           5       8 is at x=1,z=1,y=1.5 on a fixed stand
       |                     |
z=0   0 -------- 4 -------- 1
       x=0       x=1         x=2
```

Write `sensing/marks.json` from the example in the README. Make mark 8's measured height and floor position exact. At least four floor marks are required; six to eight spread across the floor plus a height mark is recommended. Record any camera lens mode and resolution. Printed calibration RMS should ideally stay under 3 px; over 5 px requires checking clicks, marks, lens mode, and camera movement before measuring.

## Setup and calibration

From the repo root on the Mac:

```sh
./sensing/run-mac.sh --list-cameras
./sensing/run-mac.sh --cam-a 'FIRST UNIQUE ID' --cam-b 'SECOND UNIQUE ID' --marks sensing/marks.json --calibrate
./sensing/run-mac.sh --cam-a 'FIRST UNIQUE ID' --cam-b 'SECOND UNIQUE ID' --marks sensing/marks.json
```

Read each opened name and uniqueID and compare with the list. In each live window wait for exposure to settle, click marks in file order, use `r` to reset if needed, Enter to accept all clicks, or Esc to cancel. Calibration files in `sensing/runs/calibration/` are reused on the run. Keep the cameras fixed. If either cannot open, follow the printed list command and macOS Camera privacy settings; never measure with only one camera.

## Capture and budgets

In a second local Terminal, start the existing receiver before the source. Keep its output path:

```sh
cargo build --release --manifest-path experiments/pose-spike/receiver/Cargo.toml
./experiments/pose-spike/receiver/target/release/pose-receiver listen --bind 127.0.0.1:9600
```

For mark accuracy, stand with ankle midpoint over each taped floor mark for 5 seconds, without moving the cameras. Note the start/end seconds from the first received pose into `sensing/runs/mark-windows.csv`, using the same columns as `experiments/pose-spike/marks-example.csv`. Stand still for a separate 10 second window, with both wrists and hips visible. Move for 30 seconds with forearms and shins visible. Stop the source and receiver. Run:

```sh
./experiments/pose-spike/receiver/target/release/pose-receiver summarize PATH/TO/pose.csv --static-window 40..50 --marks sensing/runs/mark-windows.csv
./sensing/run-mac.sh --analyze sensing/runs/stereo-YYYYMMDDTHHMMSSZ/joints.csv --static-window 40..50 --move-window 50..80 --marks sensing/runs/mark-windows.csv
```

Adjust the window values to the measured times. The receiver provides tracking loss, processing latency, static joint jitter, and horizontal mark error; `sensing` analysis adds bone-length variation, individual wrist/hip jitter, and the stricter 10 cm mark-error budget. The receiver CSV does not contain elbows or knees, so analyze the source's joint CSV for bone lengths. Record the one-second log metrics, receiver summary, and analysis output without including real names. Pass thresholds: pair rate at least 25/s, processing latency p95 at most 60 ms, median horizontal pelvis or ankle-midpoint error at each mark at most 10 cm, wrist and hip 3D jitter at most 3 cm in the static 10 seconds, forearm and shin bone-length standard deviation at most 3 cm in the 30-second movement, and tracking loss below 5%. Do not infer pass from synthetic tests. If a metric is N/A or a camera moved, recalibrate or repeat that section.
