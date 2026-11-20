# E4 Mac camera and centre check

Run locally on the Mac with two fixed cameras, measured taped floor marks, and the release app. Do not run camera checks over SSH. Keep both camera IDs, their actual delivered frame sizes, and the calibration RMS values in a private local note; report only non-personal measurements and failures to the coordinator.

1. Start `./engine/run-app-mac.sh`, choose Cameras, Refresh, and select distinct cameras. Open Calibrate. Confirm that the sensing source stops, both previews appear within the preparation period, and the actual image dimensions match each helper's `Opened` log line. Preparation can take minutes on first use, but the window must stay responsive.
2. Edit the floor marks, Save, and confirm the file has the measured coordinates. Click each preview in mark order; drag a point, Undo, Clear, and hide a mark while leaving at least four floor marks. Hold Shift and scroll or pinch to zoom; without Shift the preview must remain at its current zoom.
3. Click Calibrate. Record each camera's RMS, worst mark, per-mark errors, and whether the reprojected crosses line up with the tape. Redo a bad fit, then Accept a fit with RMS under 3 px if practical. Start sensing again and confirm a live room-space stream.
4. With the dancer moving, press Set center and walk into the middle during the default three-second countdown. Move deliberately during the one-second sample and confirm a refusal with Retry. Hold still on retry and confirm the stored room pelvis and time appear in Dancer. Restart the source and app; confirm the same offset remains. Clear center and confirm the next room pose auto-aligns.
5. Press Back during previews and close the window during a second preview session. Confirm the capture helpers and their child processes terminate. Run the old terminal `--calibrate` path once only if comparison is needed.

Pass criteria: no helper remains after Back or exit; the preview matches the physical camera names; calibrated room coordinates and Set center remain stable after restart; release fps at 10 cm stays within 5% of 59 fps. Record Mac Metal rendering and live camera behaviour as observed only after executing these steps.
