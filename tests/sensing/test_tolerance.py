"""Calibration tolerance for quick tests (user, 2026-11-22: "我們應該先可以設定容忍值 因為這樣我才
可以快速測試下"). With 13 and 29 px calibration RMS every pairing and every joint was refused;
a tolerance lets the user try tracking before the calibration is good."""
import sys
from pathlib import Path

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import JointTracker, MultiPersonTracker, TrackingArea, matching_threshold_px  # noqa: E402
from test_core import K, FLOOR  # noqa: E402
from test_multi import A, B, skeleton, view  # noqa: E402


def rotated(pose, degrees):
    """The same camera with its orientation wrong by `degrees`: a calibration error."""
    R, t = pose
    center = -R.T @ t
    small, _ = cv2.Rodrigues(np.array([np.radians(degrees), 0, 0]))  # pitch: across the epipolar lines
    R2 = small @ R
    return R2, -R2 @ center  # turned in place, same camera centre


B_WRONG = rotated(B, 2.0)  # about 31 px of epipolar error at f 900 px, like the user's camera B


def test_default_threshold_unchanged_and_tolerance_raises_the_cap():
    assert matching_threshold_px((13.3, 28.8)) == pytest.approx(8 + 1.5 * np.hypot(5, 5))
    assert matching_threshold_px((13.3, 28.8), tolerance_px=30) == pytest.approx(8 + 1.5 * np.hypot(13.3, 28.8))
    assert matching_threshold_px((2., 3.), tolerance_px=30) == pytest.approx(8 + 1.5 * np.hypot(2, 3))
    for bad in (0, -1, float('nan'), 101):
        with pytest.raises(ValueError):
            matching_threshold_px((1., 1.), tolerance_px=bad)


def test_joint_residual_follows_the_tolerance():
    body = skeleton(1., 1.)
    ua = view(body, A)['pelvis'][0]; ub = view(body, B)['pelvis'][0]
    strict = JointTracker(K, A, B_WRONG, K)
    assert strict.update('pelvis', ua, .9, ub, .9, 0) is None
    loose = JointTracker(K, A, B_WRONG, K, max_residual_px=60.)
    joint = loose.update('pelvis', ua, .9, ub, .9, 0)
    assert joint is not None and abs(joint['y'] - 1.0) < .3


def run(tolerance):
    p = MultiPersonTracker(K, A, K, B_WRONG, TrackingArea.from_marks(FLOOR, .5), 'single', 1,
                           calibration_rms_px=(3., 25.), tolerance_px=tolerance)
    out = None
    for f in range(10):
        body = skeleton(1., 1.)
        out = p.process([view(body, A, .5, f)], [view(body, B, .5, 50 + f)], f * 33_000_000)
    return out


def test_a_poor_calibration_tracks_nobody_by_default_and_one_person_with_tolerance():
    assert run(None)['people'] == []
    people = run(30.)['people']
    assert len(people) == 1 and len(people[0]['joints']) >= 4
    pelvis = next(j for j in people[0]['joints'] if j['name'] == 'pelvis')
    assert abs(pelvis['x'] - 1.) < .4 and abs(pelvis['z'] - 1.) < .4


def test_tracker_refuses_a_bad_tolerance():
    with pytest.raises(ValueError):
        MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'single', 1, tolerance_px=0)
