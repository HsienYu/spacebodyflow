# Calibration tests

Run from `experiments/pose-spike/mediapipe` after the local environment is installed:

```sh
../.venv/bin/python -m pytest -q tests
```

`test_calibration.py` checks the floor homography, camera-pose rotation, ankle floor anchoring, normalized point scaling across frame sizes, the reusable calibration text, and rejection of invalid marks or coordinates. It uses synthetic points and creates no camera frames or video. The calibration text test writes only to a pytest temporary directory. The tests cover the prototype's four-mark room-placement requirement; camera accuracy still needs the Mac manual protocol.
