# One-camera tracking check on the Mac

Why: the user asked for a one-camera mode on 2026-11-22. With one camera, depth comes from the feet on the floor: the ankle rays meet the floor, and each joint is placed on its own image ray at a depth relative to the ankles taken from MediaPipe's 3D landmarks. Known limits: a jump reads as moving away from the camera; a person whose feet are hidden keeps their last depth for up to 1 s, then is dropped; the 3D pose is MediaPipe's estimate, so depth detail (arms towards the camera) is approximate.

## Setup

1. Camera fixed, ideally 2 m or higher and looking down at the taped area, the whole area in view including the floor at the far edge. Lens step done if the camera is wide-angle (`tests/manual/lens-calibration.md`).
2. Start `./engine/run-app-mac.sh`, Input: Cameras, Camera A: the camera, Camera B: "None (one camera)". The Input bar shows "one camera".
3. Calibrate: only camera A is shown; click at least mark 0 and three more; Calibrate; RMS green (under 3 px) or within the tolerance you set; Accept.

## Steps and expectations

1. Start, Single. Walk to each taped corner and stand still for 2 s. Expected: "1 tracked, 0 outside"; the dancer in the 3D view stands at that corner (within about 15 cm); the live preview (top right) shows the skeleton on you.
2. Walk across the area at normal speed. Expected: one id, no jumps in position larger than a step.
3. Step out across the tape and back. Expected: tracked 0 with the "outside" note, then 1 again.
4. Jump in place. Expected (known limit): the dancer moves away from the camera during the jump and returns on landing. Record how far.
5. Crouch, then stand. Expected: the body goes down and up in place.
6. Two people, Multi: both tracked with distinct ids while they do not hide each other's feet.

## Record

Pair fps (the `pair_rate=` in the log equals the processed frame rate here), position error at the corners, the jump displacement, id changes, and any red message verbatim. Log: `sensing/runs/mono-*/run.log`.
