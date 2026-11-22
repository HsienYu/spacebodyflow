"""One-camera preview that shows what the tracker decided (user, 2026-11-22: "單人模式還是會捉到多人
並且不在區域內"). MediaPipe looks for up to three people even in single mode, so the tracker can pick
the one inside the tape; the preview now draws the person who drives the space in colour, everyone
else in grey, the taped area as seen by the calibration, and each detected foot point green (inside)
or red (outside). If the drawn tape does not lie on the real tape, the calibration is off."""
import json
import socket
import struct
import sys
import time
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import MonoTracker, TrackingArea, encode_preview, project_floor  # noqa: E402
from test_core import K, FLOOR, project  # noqa: E402
from test_mono import AREA, frames, observe  # noqa: E402
from test_multi import A, skeleton  # noqa: E402
import core  # noqa: E402
import main  # noqa: E402

HEADER = struct.Struct('<4sBBIHH')


def test_each_detection_gets_a_status_and_a_floor_point():
    single = MonoTracker(K, A, AREA, 'single', 1, ankle_height=.04)
    out = None
    paths = [((.5, .5), (.6, .6)), ((1.5, 1.5), (1.4, 1.4)), ((4.5, 1.), (4.5, 1.))]
    for t, views, worlds in frames(paths, 5):
        out = single.process(views, worlds, t)
    status = [v['status'] for v in out['views']]
    assert status == ['tracked', 'ignored', 'outside']
    assert np.allclose(out['views'][0]['floor'], [.6, .6], atol=.06)
    assert np.allclose(out['views'][2]['floor'], [4.5, 1.], atol=.1)
    # No ankles and no earlier track: nothing can be placed.
    view, world = observe(skeleton(1., 1.))
    for n in ('left_ankle', 'right_ankle'):
        del view[n]
    fresh = MonoTracker(K, A, AREA, 'single', 1)
    got = fresh.process([view], [world], 0)['views']
    assert got == [{'status': 'unplaced', 'floor': None}]
    assert fresh.process([], [], 1)['views'] == []


def test_a_person_walking_out_is_reported_outside():
    tr = MonoTracker(K, A, AREA, 'multi', 4, ankle_height=.04)
    out = None
    for t, views, worlds in frames([((1., 1.), (4.5, 1.))], 40):
        out = tr.process(views, worlds, t)
    assert [v['status'] for v in out['views']] == ['outside']
    assert out['people'] == []


def test_floor_points_project_like_the_camera_and_behind_is_nan():
    R, t = A
    pts = np.array([[0., 0.], [2., 0.], [1., 1.5]])
    got = project_floor(pts, K, R, t)
    want = project(np.column_stack([pts[:, 0], np.zeros(3), pts[:, 1]]), R, t)
    assert np.allclose(got, want, atol=1e-6)
    C = -R.T @ t
    forward = R.T @ np.array([0., 0., 1.])
    behind = C - 5 * forward
    assert np.isnan(project_floor(np.array([[behind[0], behind[2]]]), K, R, t)).all()
    # With a lens model the points land where the real (distorted) camera sees them.
    dist = np.array([-.2, .05, 0, 0, 0])
    rvec, _ = cv2.Rodrigues(R)
    real, _ = cv2.projectPoints(np.column_stack([pts[:, 0], np.zeros(3), pts[:, 1]]), rvec, t, K, dist)
    assert np.allclose(project_floor(pts, K, R, t, dist), real.reshape(-1, 2), atol=1e-6)


def decode(packet):
    return cv2.imdecode(np.frombuffer(packet[HEADER.size:], np.uint8), cv2.IMREAD_COLOR).astype(int)


POSE = {'left_shoulder': ((800., 400.), .9), 'right_shoulder': ((1120., 400.), .9),
        'left_hip': ((820., 650.), .9), 'right_hip': ((1100., 650.), .9)}


def test_ignored_people_are_grey_and_the_tracked_person_is_coloured():
    black = np.zeros((1080, 1920, 3), np.uint8)
    band = (slice(97, 104), slice(215, 265))  # the scaled shoulder line, y 100
    tracked = decode(encode_preview(black, [POSE], 0, 1, styles=['tracked']))[band]
    ignored = decode(encode_preview(black, [POSE], 0, 1, styles=['ignored']))[band]
    b, g, r = (tracked[..., k].max() for k in range(3))
    assert g > 150 and g > r + 60 and g > b + 60          # green
    spread = (ignored.max(axis=2) - ignored.min(axis=2)).max()
    assert ignored.max() > 80 and spread < 40               # grey


def test_area_outline_and_foot_points_are_drawn():
    black = np.zeros((1080, 1920, 3), np.uint8)
    outline = np.array([[200., 900.], [1700., 900.], [1700., 1000.], [200., 1000.], [200., 900.]])
    img = decode(encode_preview(black, [], 0, 1, outline_px=outline,
                                feet=[((400., 500.), True), ((1400., 500.), False)]))
    line = img[223:227, 100:400]                            # y 900 * 0.25 = 225
    assert line[..., 2].max() > 150 and line[..., 1].max() > 150 and line[..., 0].max() < 120  # yellow
    inside = img[122:128, 97:103]; outside = img[122:128, 347:353]
    assert inside[..., 1].max() > 150 and inside[..., 2].max() < 120   # green
    assert outside[..., 2].max() > 150 and outside[..., 1].max() < 120  # red
    # Points the camera cannot see (NaN) are skipped, not drawn or crashed on.
    assert encode_preview(black, [], 0, 1, outline_px=np.full((3, 2), np.nan), feet=[((np.nan, 1.), True)])


def test_run_mono_sends_the_annotated_preview(tmp_path, monkeypatch):
    import argparse
    monkeypatch.setattr(main, 'HERE', tmp_path)
    marks = tmp_path / 'marks.json'
    marks.write_text(json.dumps({'marks': [{'x': x, 'y': y, 'z': z} for x, y, z in FLOOR]}))
    clicks = tmp_path / 'clicks.json'
    clicks.write_text(json.dumps({'cameras': [{'uniqueID': 'id-a', 'name': 'Cam', 'image_size': [1280, 720],
                                               'clicks': project(FLOOR, *A).tolist()}]}))
    main.calibrate_from_clicks(clicks, marks, 'id-a', None, 71.075, tmp_path)
    drawn = []
    real_encode = core.encode_preview

    def spy(frame, poses, side, number, **overlay):
        drawn.append(overlay)
        return real_encode(frame, poses, side, number, **overlay)

    class FakeCapture:
        def __init__(self, device): self.device = device; self.proc = SimpleNamespace(poll=lambda: 0)
        def read(self): return time.monotonic_ns(), np.zeros((720, 1280, 3), np.uint8)
        def close(self): pass

    def fake_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None,
                    preview=None, with_world=False, with_frame=False, ready=None):
        assert with_world and with_frame and preview is None
        for t, views, worlds in frames([((1., 1.), (1.2, 1.2)), ((4.5, 1.), (4.5, 1.))], 6):
            output.put((side, (t + 1, (views, worlds, np.zeros((720, 1280, 3), np.uint8), views))))
            time.sleep(.12)
        time.sleep(.3); stop.set()

    monkeypatch.setattr(main, 'Capture', FakeCapture)
    monkeypatch.setattr(main, 'worker', fake_worker)
    monkeypatch.setattr(main, 'devices', lambda: [{'id': 'id-a', 'name': 'Cam'}])
    monkeypatch.setattr(core, 'encode_preview', spy)
    rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); rx.bind(('127.0.0.1', 0)); rx.settimeout(3)
    prx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); prx.bind(('127.0.0.1', 0)); prx.settimeout(3)
    args = argparse.Namespace(cam_a='id-a', cam_b=None, list_cameras=False, calibrate=False, calibrate_from_clicks=None,
                              lens_from_frames=None, marks=marks, fov=71.075, target='%s:%d' % rx.getsockname(),
                              preview_target='%s:%d' % prx.getsockname(), no_preview=False, people='single',
                              max_people=1, area_margin=.3, stream_version=1, match_threshold_px=None,
                              tolerance_px=None, pair_ms=17.)
    main.run(args)
    packet = prx.recv(65536)
    assert HEADER.unpack_from(packet)[0] == b'SBFP'
    assert drawn and drawn[-1]['styles'] == ['tracked', 'outside']
    assert len(drawn[-1]['outline_px']) >= 8
    assert [inside for _, inside in drawn[-1]['feet']] == [True, False]
    rx.close(); prx.close()
