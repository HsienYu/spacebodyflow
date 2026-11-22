"""One-camera mode (user, 2026-11-22: "也要可以使用一台"). Depth comes from the floor: the ankle
rays meet the floor plane; each joint sits on its own pixel ray at a depth relative to the
ankles taken from MediaPipe's world landmarks (camera-aligned, metric). Jumps read as moving
away from the camera; that limit is documented, not hidden."""
import json
import sys
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import MonoTracker, TrackingArea, lift_mono  # noqa: E402
from test_core import K, FLOOR, project  # noqa: E402
from test_multi import A, skeleton  # noqa: E402
import main  # noqa: E402

AREA = TrackingArea.from_marks(FLOOR, .3)


def observe(body, pose=A):
    """Pixels and MediaPipe-like world landmarks (camera axes, hip-centred) of a room skeleton."""
    R, t = pose
    view = {n: (project([p], *pose)[0], .9) for n, p in body.items()}
    hips = body['pelvis']
    world = {n: ((R @ (p - hips)), .9) for n, p in body.items()}
    return view, world


def close(joints, body, tol):
    got = {j['name']: np.array([j['x'], j['y'], j['z']]) for j in joints}
    return all(np.linalg.norm(got[n] - body[n]) < tol for n in body if n in got) and len(got) >= len(body) - 1


def test_lift_recovers_the_skeleton_from_one_camera():
    body = skeleton(1.2, 1.4)
    view, world = observe(body)
    person = lift_mono(view, world, K, *A, ankle_height=.04)
    assert person is not None
    assert close(person['joints'], body, .06)
    assert np.allclose(person['floor'], [1.2, 1.4], atol=.06)


def test_hidden_ankles_need_a_prior_depth():
    body = skeleton(1., 1.)
    view, world = observe(body)
    for n in ('left_ankle', 'right_ankle'):
        del view[n]
    assert lift_mono(view, world, K, *A) is None
    first = lift_mono(*observe(body), K, *A, ankle_height=.04)
    again = lift_mono(view, world, K, *A, prior_depth=first['depth'], ankle_height=.04)
    assert again is not None and close(again['joints'], {k: v for k, v in body.items() if 'ankle' not in k}, .08)


def test_bad_landmarks_and_rays_above_the_horizon_are_refused():
    body = skeleton(1., 1.)
    view, world = observe(body)
    world['pelvis'] = (np.array([np.nan, 0, 0]), .9)
    assert lift_mono(view, world, K, *A) is None
    view, world = observe(body)
    view['left_ankle'] = (np.array([640., -5000.]), .9)
    view['right_ankle'] = (np.array([640., -5000.]), .9)
    assert lift_mono(view, world, K, *A) is None


def frames(paths, steps=30):
    """Several people walking straight lines; yields per-frame (views, worlds)."""
    for f in range(steps):
        views, worlds = [], []
        for (x0, z0), (x1, z1) in paths:
            s = f / max(1, steps - 1)
            v, w = observe(skeleton(x0 + (x1 - x0) * s, z0 + (z1 - z0) * s))
            views.append(v); worlds.append(w)
        yield f * 33_000_000, views, worlds


def test_one_person_keeps_one_id_while_walking():
    tr = MonoTracker(K, A, AREA, 'single', 1, ankle_height=.04)
    ids = set()
    for t, views, worlds in frames([((.4, .4), (1.6, 1.6))]):
        out = tr.process(views, worlds, t)
        assert len(out['people']) == 1
        ids.add(out['people'][0]['id'])
    assert ids == {0}


def test_outside_people_are_counted_not_tracked_and_multi_keeps_two():
    tr = MonoTracker(K, A, AREA, 'multi', 4, ankle_height=.04)
    out = None
    for t, views, worlds in frames([((.5, .5), (.6, .6)), ((1.5, 1.5), (1.4, 1.4)), ((4.5, 1.), (4.5, 1.))], 10):
        out = tr.process(views, worlds, t)
    assert len(out['people']) == 2 and out['outside'] == 1
    assert len({p['id'] for p in out['people']}) == 2
    single = MonoTracker(K, A, AREA, 'single', 1, ankle_height=.04)
    for t, views, worlds in frames([((.5, .5), (.6, .6)), ((1.5, 1.5), (1.4, 1.4))], 5):
        out = single.process(views, worlds, t)
    assert [p['id'] for p in out['people']] == [0]
    assert MonoTracker(K, A, AREA).process([], [], 0)['people'] == []


def test_world_landmarks_from_a_mediapipe_result():
    lm = [SimpleNamespace(x=.1 * i, y=-.2, z=.05, visibility=.9) for i in range(33)]
    result = SimpleNamespace(pose_world_landmarks=[lm])
    w = main.world_landmarks(result)[0]
    assert np.allclose(w['left_hip'][0], [2.3, -.2, .05])
    assert np.allclose(w['pelvis'][0], [(2.3 + 2.4) / 2, -.2, .05])


def test_calibrate_from_clicks_with_one_camera(tmp_path):
    marks = tmp_path / 'marks.json'
    marks.write_text(json.dumps({'marks': [{'x': x, 'y': y, 'z': z} for x, y, z in FLOOR]}))
    clicks = project(FLOOR, *A).tolist()
    path = tmp_path / 'clicks.json'
    path.write_text(json.dumps({'cameras': [{'uniqueID': 'id-a', 'name': 'Cam', 'image_size': [1280, 720], 'clicks': clicks}]}))
    main.calibrate_from_clicks(path, marks, 'id-a', None, 71.075, tmp_path)
    assert main.calibration_path({'id': 'id-a', 'name': 'Cam'}, tmp_path).exists()
    with pytest.raises(ValueError):
        main.calibrate_from_clicks(path, marks, 'id-a', 'id-b', 71.075, tmp_path)


def test_one_camera_messages_are_valid_v1_with_their_own_source():
    import socket
    from core import PoseSender, validate_message
    rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); rx.bind(('127.0.0.1', 0))
    sender = PoseSender(rx.getsockname())
    tr = MonoTracker(K, A, AREA, 'single', 1, ankle_height=.04)
    _, views, worlds = next(frames([((1., 1.), (1., 1.))], 1))
    out = tr.process(views, worlds, 0)
    msg = sender.send(0, out['people'], detected=out['detected'], outside=out['outside'], stream_version=1, source='mediapipe-mono')
    validate_message(msg)
    assert msg['source'] == 'mediapipe-mono' and len(msg['people']) == 1
    bad = dict(msg, source='other')
    with pytest.raises(ValueError):
        validate_message(bad)
    sender.close(); rx.close()


def test_run_mono_end_to_end_with_a_fake_camera(tmp_path, monkeypatch):
    """The one-camera loop from the camera to UDP, with the camera and MediaPipe faked."""
    import argparse
    import socket
    import threading
    import time
    monkeypatch.setattr(main, 'HERE', tmp_path)
    marks = tmp_path / 'marks.json'
    marks.write_text(json.dumps({'marks': [{'x': x, 'y': y, 'z': z} for x, y, z in FLOOR]}))
    clicks = tmp_path / 'clicks.json'
    clicks.write_text(json.dumps({'cameras': [{'uniqueID': 'id-a', 'name': 'Cam', 'image_size': [1280, 720],
                                               'clicks': project(FLOOR, *A).tolist()}]}))
    main.calibrate_from_clicks(clicks, marks, 'id-a', None, 71.075, tmp_path)

    class FakeCapture:
        def __init__(self, device): self.device = device; self.proc = SimpleNamespace(poll=lambda: 0)
        def read(self): return time.monotonic_ns(), np.zeros((720, 1280, 3), np.uint8)
        def close(self): pass

    def fake_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None, preview=None, with_world=False, with_frame=False, ready=None):
        assert with_world and side == 'a'
        for t, views, worlds in frames([((1., 1.), (1.2, 1.2))], 6):
            output.put((side, (t + 1, (views, worlds))))
        time.sleep(.5); stop.set()

    monkeypatch.setattr(main, 'Capture', FakeCapture)
    monkeypatch.setattr(main, 'worker', fake_worker)
    monkeypatch.setattr(main, 'devices', lambda: [{'id': 'id-a', 'name': 'Cam'}])
    rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); rx.bind(('127.0.0.1', 0)); rx.settimeout(3)
    args = argparse.Namespace(cam_a='id-a', cam_b=None, list_cameras=False, calibrate=False, calibrate_from_clicks=None,
                              lens_from_frames=None, marks=marks, fov=71.075, target='%s:%d' % rx.getsockname(),
                              preview_target='127.0.0.1:9', no_preview=True, people='single', max_people=1,
                              area_margin=.3, stream_version=1, match_threshold_px=None, tolerance_px=None, pair_ms=17.)
    main.run(args)
    msg = json.loads(rx.recv(65536))
    assert msg['source'] == 'mediapipe-mono' and msg['v'] == 1
    # The default ankle height (0.07 m) against the synthetic 0.04 m ankles moves the person a few cm only.
    assert len(msg['people']) == 1
    assert (tmp_path / 'runs').is_dir()
    rx.close()
