# Calibration tests

Run from `experiments/pose-spike/mediapipe` after the local environment is installed:

```sh
../.venv/bin/python -m pytest -q tests
```

`test_calibration.py` checks the floor homography, camera-pose rotation, ankle floor anchoring, and rejection of collinear marks and an invalid field of view. It uses synthetic points and creates no camera frames or video. There are no fixtures or mocks. The tests cover the prototype's four-mark room-placement requirement; camera accuracy still needs the Mac manual protocol.
