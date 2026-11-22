# Lens (checkerboard) calibration check on the Mac

Why: the two cameras are wide-angle action cameras through Cam Link 4K with no linear lens mode. Without a lens model the floor calibration came out at 13 and 29 px RMS (2026-11-22) and stereo matching refused every pairing. This protocol checks that a checkerboard lens step fixes that. Run it on the Mac with the release app; nothing here runs over SSH.

## Setup

1. Print `sensing/checkerboard-9x6-A3.pdf` at 100 % (no "fit to page") on A3, or `sensing/checkerboard-9x6-A3.svg` from a browser at 100 %. Glue it flat to a rigid board (foam board or card). Measure one square: it should be 35 mm; the size does not need to be exact for the lens step.
2. Keep the cameras' zoom, resolution and lens settings exactly as they will be used. Any change needs a new lens step.
3. Start `./engine/run-app-mac.sh`, Input: Cameras, select A and B, open Calibrate.

## Steps

1. In the Lens section press "Capture board frames". Hold the board in front of camera A only, about 1 to 2 m away, and move it slowly for about 30 seconds: all four corners and the centre of the image, tilted left/right and up/down by about 30 degrees, near and far. Keep it sharp (move slowly, good light). Then do the same for camera B. Press "Stop capturing".
   - Expected: the frame counters for A and B rise (at most 80 each).
2. Press "Compute lens".
   - Expected within about a minute: for each camera "Lens A: RMS x px, board in n of m frames, coverage c %". Pass: RMS under 1 px, board found in at least 15 frames, coverage at least 60 %.
   - If it fails, the message is shown in red (for example the board found in too few frames): capture again with slower moves and better light.
3. Press Calibrate (the clicked floor points are kept; no need to click again).
   - Expected: both cameras green (RMS under 3 px), at most 5 px. Record both values and the per-mark errors.
4. Accept, Start the cameras, Single, walk into the taped area.
   - Expected: "1 tracked, 0 outside" within a second or two; no red warning. Record the pair fps and the log line from `sensing/runs/stereo-*/run.log`.
5. Walk out across the tape and back. Expected: tracked drops to 0 with the "outside" note, then returns.

## Record

Before/after RMS per camera, lens RMS, frames found, coverage, pair fps, and any red message verbatim. No personal data in the notes.
