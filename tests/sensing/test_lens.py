"""Lens (checkerboard) calibration for wide-angle cameras without a linear mode.

2026-11-22: the user's two action cameras gave 13 and 29 px floor-calibration RMS because the
pinhole model had no distortion term, and stereo matching then refused every pairing.
"""
import json
import sys
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import (calibrate, calibrate_lens, find_board, load_calibration,  # noqa: E402
                  undistort_pixels)
import main  # noqa: E402

SIZE = (1920, 1080)
F = 700.  # about 108 degrees horizontal: a wide action camera
K = np.array([[F, 0, 960.], [0, F, 540.], [0, 0, 1.]])
DIST = np.array([-0.30, 0.10, 0.0005, -0.0003, -0.015])
PATTERN = (9, 6)
SQUARE = 0.035
BOARD = np.array([[x * SQUARE, y * SQUARE, 0.] for y in range(PATTERN[1]) for x in range(PATTERN[0])])
FLOOR = [[0, 0, 0], [2.4, 0, 0], [2.4, 0, 1.7], [0, 0, 1.7],
         [1.2, 0, 0], [2.4, 0, .85], [1.2, 0, 1.7], [0, 0, .85]]


def board_poses(n, seed=1):
    """Board poses in front of the camera that keep every corner inside the image."""
    rng = np.random.default_rng(seed)
    poses = []
    while len(poses) < n:
        rvec = rng.uniform(-.5, .5, 3)
        tvec = np.array([rng.uniform(-.7, .5), rng.uniform(-.45, .3), rng.uniform(.6, 1.4)])
        p, _ = cv2.projectPoints(BOARD, rvec, tvec, K, DIST)
        p = p.reshape(-1, 2)
        if (p[:, 0] > 30).all() and (p[:, 0] < SIZE[0] - 30).all() and (p[:, 1] > 30).all() and (p[:, 1] < SIZE[1] - 30).all():
            poses.append((rvec, tvec, p))
    return poses


def views(n, noise=.2, seed=1):
    rng = np.random.default_rng(seed + 100)
    return [p + rng.normal(0, noise, p.shape) for _, _, p in board_poses(n, seed)]


def floor_camera():
    center = np.array([-1.0, 2.2, -1.2])
    target = np.array([1.2, 0, .85])
    fwd = target - center; fwd /= np.linalg.norm(fwd)
    right = np.cross([0, 1, 0], fwd); right /= np.linalg.norm(right)
    down = np.cross(fwd, right)
    R = np.stack((right, down, fwd))
    return R, -R @ center


def project(points, R, t, dist=DIST):
    rvec, _ = cv2.Rodrigues(R)
    p, _ = cv2.projectPoints(np.asarray(points, float), rvec, t, K, dist)
    return p.reshape(-1, 2)


def render(rvec, tvec):
    """A distorted camera image of the printed board (white border), as the camera would see it."""
    sq_px = 40
    cols, rows = PATTERN[0] + 1, PATTERN[1] + 1
    border = sq_px
    flat = np.full((rows * sq_px + 2 * border, cols * sq_px + 2 * border), 255, np.uint8)
    for r in range(rows):
        for c in range(cols):
            if (r + c) % 2 == 0:
                flat[border + r * sq_px:border + (r + 1) * sq_px, border + c * sq_px:border + (c + 1) * sq_px] = 0
    # Board plane coordinates (m) of the flat image pixels: inner corner (0,0) at (border+sq, border+sq).
    scale = SQUARE / sq_px
    origin = border + sq_px
    plane = np.array([[(0 - origin) * scale, (0 - origin) * scale, 0],
                      [(flat.shape[1] - origin) * scale, (0 - origin) * scale, 0],
                      [(flat.shape[1] - origin) * scale, (flat.shape[0] - origin) * scale, 0],
                      [(0 - origin) * scale, (flat.shape[0] - origin) * scale, 0]])
    ideal, _ = cv2.projectPoints(plane, rvec, tvec, K, None)
    H = cv2.getPerspectiveTransform(np.float32([[0, 0], [flat.shape[1], 0], [flat.shape[1], flat.shape[0]], [0, flat.shape[0]]]),
                                    np.float32(ideal.reshape(-1, 2)))
    pinhole = cv2.warpPerspective(flat, H, SIZE, borderValue=128)
    ys, xs = np.mgrid[0:SIZE[1], 0:SIZE[0]].astype(np.float32)
    pts = np.stack((xs.ravel(), ys.ravel()), 1).reshape(-1, 1, 2)
    und = cv2.undistortPoints(pts, K, DIST, P=K).reshape(SIZE[1], SIZE[0], 2)
    return cv2.remap(pinhole, und[..., 0], und[..., 1], cv2.INTER_LINEAR, borderValue=128)


def test_calibrate_lens_recovers_a_wide_camera():
    result = calibrate_lens(views(20), PATTERN, SIZE)
    Kf = np.asarray(result['intrinsics'])
    assert abs(Kf[0, 0] - F) / F < .015
    assert abs(Kf[0, 2] - 960) < 15 and abs(Kf[1, 2] - 540) < 15
    assert abs(result['distortion'][0] - DIST[0]) < .03
    assert result['rms_px'] < .5
    assert result['views'] == 20
    assert 0 < result['coverage_pct'] <= 100


def test_calibrate_lens_refuses_too_few_views_and_bad_input():
    with pytest.raises(ValueError, match='board'):
        calibrate_lens(views(5), PATTERN, SIZE)
    bad = views(12)
    bad[3] = bad[3].copy(); bad[3][0, 0] = np.nan
    with pytest.raises(ValueError):
        calibrate_lens(bad, PATTERN, SIZE)
    with pytest.raises(ValueError):
        calibrate_lens([v[:10] for v in views(12)], PATTERN, SIZE)


def test_undistort_pixels_inverts_the_lens():
    R, t = floor_camera()
    distorted = project(FLOOR, R, t)
    ideal = project(FLOOR, R, t, None)
    assert np.abs(undistort_pixels(distorted, K, DIST) - ideal).max() < .05
    assert np.array_equal(undistort_pixels(ideal, K, []), ideal)
    assert undistort_pixels(np.zeros((0, 2)), K, DIST).shape == (0, 2)


def test_floor_calibration_with_the_lens_is_accurate_and_without_it_is_not():
    R, t = floor_camera()
    clicks = project(FLOOR, R, t).tolist()
    plain = calibrate(FLOOR, clicks, SIZE)
    fixed = calibrate(FLOOR, clicks, SIZE, K=K, dist=DIST)
    assert fixed['rms_px'] < .5
    assert plain['rms_px'] > 1.5 and plain['rms_px'] > 10 * fixed['rms_px']  # the failure the user saw
    assert fixed['distortion'] == pytest.approx(DIST.tolist())
    assert np.allclose(fixed['rotation'], R, atol=1e-3)
    assert np.allclose(fixed['translation'], t, atol=1e-2)


def test_calibration_file_distortion_is_validated(tmp_path):
    R, t = floor_camera()
    base = calibrate(FLOOR, project(FLOOR, R, t).tolist(), SIZE, K=K, dist=DIST)
    base.update(camera_name='Cam', camera_id='id-a')
    path = tmp_path / 'c.json'
    path.write_text(json.dumps(base))
    assert load_calibration(path)['distortion'] == pytest.approx(DIST.tolist())
    old = dict(base); del old['distortion']
    path.write_text(json.dumps(old))
    assert load_calibration(path)['distortion'] == []
    for bad in ([float('nan')] * 5, [0.1] * 3, 'x', [1e9] * 5):
        broken = dict(base); broken['distortion'] = bad
        path.write_text(json.dumps(broken).replace('NaN', 'NaN'))
        with pytest.raises(ValueError):
            load_calibration(path)


def test_find_board_on_a_rendered_distorted_frame():
    rvec, tvec, corners = board_poses(1, seed=7)[0]
    image = render(rvec, tvec)
    found = find_board(image, PATTERN)
    assert found is not None and found.shape == (54, 2)
    # The inner-corner grid is symmetric under a half turn, so either order is a valid view.
    assert min(np.abs(found - corners).max(), np.abs(found[::-1] - corners).max()) < 1.5
    assert find_board(np.full((1080, 1920), 128, np.uint8), PATTERN) is None


def test_lens_from_frames_writes_the_lens_file(tmp_path, capsys):
    frames = tmp_path / 'frames'
    frames.mkdir()
    for i, (rvec, tvec, _) in enumerate(board_poses(12, seed=3)):
        cv2.imwrite(str(frames / f'{i:03d}.png'), render(rvec, tvec))
    for i in range(3):
        cv2.imwrite(str(frames / f'blank-{i}.png'), np.full((1080, 1920), 90, np.uint8))
    (frames / 'notes.txt').write_text('ignored')
    result = main.lens_from_frames(frames, 'id-a', 'Cam Link 4K', PATTERN, root=tmp_path)
    assert result['views'] == 12 and result['frames'] == 15
    assert result['rms_px'] < 1
    assert abs(result['intrinsics'][0][0] - F) / F < .05
    written = json.loads(main.lens_path('id-a', tmp_path).read_text())
    assert written['camera_id'] == 'id-a' and written['image_size'] == list(SIZE)
    assert json.loads(capsys.readouterr().out.strip().splitlines()[-1])['views'] == 12


def test_lens_from_frames_fails_clearly_with_too_few_boards(tmp_path):
    frames = tmp_path / 'frames'
    frames.mkdir()
    for i, (rvec, tvec, _) in enumerate(board_poses(3, seed=4)):
        cv2.imwrite(str(frames / f'{i}.png'), render(rvec, tvec))
    with pytest.raises(ValueError, match='3 of 3'):
        main.lens_from_frames(frames, 'id-a', 'Cam', PATTERN, root=tmp_path)
    assert not main.lens_path('id-a', tmp_path).exists()


def test_lens_path_is_per_camera_id_and_safe():
    a = main.lens_path('0x2000000fd90066', Path('/r'))
    b = main.lens_path('0x12000000fd90066', Path('/r'))
    assert a != b and a.parent == b.parent == Path('/r/runs/lens')
    hostile = main.lens_path('../../etc/passwd', Path('/r'))
    assert hostile.parent == Path('/r/runs/lens') and '/' not in hostile.name


def test_load_lens_checks_camera_and_image_size(tmp_path):
    path = main.lens_path('id-a', tmp_path)
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps({'v': 1, 'camera_id': 'id-a', 'image_size': [1920, 1080],
                                'intrinsics': K.tolist(), 'distortion': DIST.tolist(), 'rms_px': .3}))
    Kl, dl = main.load_lens('id-a', SIZE, tmp_path)
    assert np.allclose(Kl, K) and np.allclose(dl, DIST)
    assert main.load_lens('id-b', SIZE, tmp_path) is None  # no lens for that camera
    with pytest.raises(ValueError, match='image size'):
        main.load_lens('id-a', (1280, 720), tmp_path)
    forged = json.loads(path.read_text()); forged['camera_id'] = 'id-z'
    path.write_text(json.dumps(forged))
    with pytest.raises(ValueError):
        main.load_lens('id-a', SIZE, tmp_path)


def test_calibrate_from_clicks_uses_each_cameras_lens(tmp_path):
    R, t = floor_camera()
    clicks = project(FLOOR, R, t).tolist()
    marks = tmp_path / 'marks.json'
    marks.write_text(json.dumps({'marks': [{'x': x, 'y': y, 'z': z} for x, y, z in FLOOR]}))
    for cam in ('id-a', 'id-b'):
        p = main.lens_path(cam, tmp_path); p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(json.dumps({'v': 1, 'camera_id': cam, 'image_size': list(SIZE),
                                 'intrinsics': K.tolist(), 'distortion': DIST.tolist(), 'rms_px': .3}))
    path = tmp_path / 'clicks.json'
    path.write_text(json.dumps({'cameras': [
        {'uniqueID': c, 'name': 'Cam Link 4K', 'image_size': list(SIZE), 'clicks': clicks} for c in ('id-a', 'id-b')]}))
    main.calibrate_from_clicks(path, marks, 'id-a', 'id-b', 60., tmp_path)
    for cam in ('id-a', 'id-b'):
        cal = load_calibration(main.calibration_path({'id': cam, 'name': 'Cam Link 4K'}, tmp_path))
        assert cal['rms_px'] < .5 and cal['lens'] is True
        assert cal['distortion'] == pytest.approx(DIST.tolist())


def test_landmarks_are_undistorted_before_triangulation():
    lm = SimpleNamespace(x=.78, y=.74, visibility=.9)
    pose = [SimpleNamespace(x=.5, y=.5, visibility=.9) for _ in range(33)]
    pose[23] = lm; pose[24] = lm  # hips -> pelvis
    found = SimpleNamespace(pose_landmarks=[pose])
    raw = main.landmarks(found, SIZE)[0]
    fixed = main.landmarks(found, SIZE, main.undistorter(K, DIST))[0]
    corner = np.array([[.78 * SIZE[0], .74 * SIZE[1]]])
    expected = undistort_pixels(corner, K, DIST)[0]
    assert np.allclose(fixed['left_hip'][0], expected, atol=.05)
    assert np.allclose(fixed['pelvis'][0], expected, atol=.05)
    assert not np.allclose(raw['left_hip'][0], expected, atol=1)
    assert main.undistorter(K, []) is None


def test_pixels_the_lens_model_cannot_map_are_marked_not_guessed():
    # Beyond the model's valid radius OpenCV returns the input unchanged; never use that silently.
    out = undistort_pixels(np.array([[1728., 972.], [1100., 600.]]), K, DIST)
    assert np.isnan(out[0]).all() and np.isfinite(out[1]).all()
    lm = SimpleNamespace(x=.9, y=.9, visibility=.9)
    pose = [SimpleNamespace(x=.5, y=.5, visibility=.9) for _ in range(33)]
    pose[23] = lm
    values = main.landmarks(SimpleNamespace(pose_landmarks=[pose]), SIZE, main.undistorter(K, DIST))[0]
    assert 'left_hip' not in values and 'pelvis' not in values and 'nose' in values
    with pytest.raises(ValueError, match='lens'):
        calibrate(FLOOR, [[1728., 972.]] + project(FLOOR, *floor_camera())[1:].tolist(), SIZE, K=K, dist=DIST)
