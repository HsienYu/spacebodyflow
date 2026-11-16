import cv2
import numpy as np
import pytest
from calibration import calibrate, floor_point, place_joints, normalized_image_points, pixel_image_points
import main as mediapipe_main


def test_known_pose_and_floor_projection():
    room = np.array([[0, 0], [2, 0], [2, 2], [0, 2]], dtype=float)
    width, height, fov = 1280, 720, 60
    focal = width / (2 * np.tan(np.deg2rad(fov) / 2))
    camera = np.array([[focal, 0, width / 2], [0, focal, height / 2], [0, 0, 1]], dtype=float)
    rotation = np.diag([1., -1., -1.])
    rvec, _ = cv2.Rodrigues(rotation)
    tvec = np.array([[0.], [1.], [4.]])
    object_points = np.column_stack((room[:, 0], np.zeros(4), room[:, 1]))
    image, _ = cv2.projectPoints(object_points, rvec, tvec, camera, None)
    h, solved_rotation, _ = calibrate(image.reshape(4, 2), room, (width, height), fov)
    assert np.allclose(floor_point(h, image[2, 0]), room[2], atol=1e-4)
    assert np.allclose(solved_rotation.T @ solved_rotation, np.eye(3), atol=1e-5)
    world = np.zeros((33, 3)); world[23] = [0, -1, 0]; world[24] = [0, -1, 0]
    joints = place_joints(world, image[2, 0], h, solved_rotation)
    assert np.allclose(joints[27, [0, 2]], room[2], atol=1e-4)
    assert np.isclose(joints[23, 1], 1, atol=1e-4)


def test_rejects_collinear_marks():
    marks = [[0, 0], [1, 0], [2, 0], [3, 0]]
    with pytest.raises(ValueError, match="degenerate or collinear"):
        calibrate(marks, [[0, 0], [1, 0], [1, 1], [0, 1]], (640, 480))


def test_rejects_bad_fov():
    marks = [[0, 0], [1, 0], [1, 1], [0, 1]]
    with pytest.raises(ValueError, match="field of view"):
        calibrate(marks, marks, (640, 480), 0)


def test_normalized_points_scale_to_actual_frame_size():
    clicked = np.array([[0, 0], [1280, 0], [1280, 720], [320, 360]])
    normalized = normalized_image_points(clicked, (1280, 720))
    assert np.allclose(normalized, [[0, 0], [1, 0], [1, 1], [.25, .5]])
    assert np.allclose(pixel_image_points(normalized, (1920, 1080)),
                       [[0, 0], [1920, 0], [1920, 1080], [480, 540]])


def test_normalized_points_reject_out_of_range():
    with pytest.raises(ValueError, match="0..1"):
        pixel_image_points([[0, 0], [1.01, 0], [1, 1], [0, 1]], (1280, 720))


def test_calibration_text_is_reusable_without_images(tmp_path, monkeypatch, capsys):
    source = tmp_path / 'mediapipe' / 'main.py'
    source.parent.mkdir()
    monkeypatch.setattr(mediapipe_main, '__file__', str(source))
    mediapipe_main.save_calibration([(0, 0), (1280, 0), (1280, 720), (320, 360)], (1280, 720))
    printed = capsys.readouterr().out
    assert "frame size: 1280x720" in printed
    assert "--image-points-normalized '0.00000000,0.00000000;1.00000000,0.00000000;1.00000000,1.00000000;0.25000000,0.50000000'" in printed
    files = list((tmp_path / 'runs').glob('mediapipe-*/calibration.txt'))
    assert len(files) == 1
    assert files[0].read_text() in printed


def _project(room, fov, width, height, pitch_deg=-25.0, cam_height=1.5, cam_back=4.0, yaw_deg=8.0):
    """Synthetic camera: at (1, cam_height, -cam_back) looking toward +z, pitched down."""
    focal = width / (2 * np.tan(np.deg2rad(fov) / 2))
    camera = np.array([[focal, 0, width / 2], [0, focal, height / 2], [0, 0, 1]], dtype=float)
    p, y = np.deg2rad(pitch_deg), np.deg2rad(yaw_deg)
    # room->camera: flip y (camera y down), then pitch about x, then yaw about y
    flip = np.diag([1., -1., 1.])
    rx = np.array([[1, 0, 0], [0, np.cos(p), -np.sin(p)], [0, np.sin(p), np.cos(p)]])
    ry = np.array([[np.cos(y), 0, np.sin(y)], [0, 1, 0], [-np.sin(y), 0, np.cos(y)]])
    rotation = rx @ flip @ ry
    centre = np.array([1., cam_height, -cam_back])
    tvec = (-rotation @ centre).reshape(3, 1)
    rvec, _ = cv2.Rodrigues(rotation)
    object_points = np.column_stack((room[:, 0], np.zeros(len(room)), room[:, 1]))
    image, _ = cv2.projectPoints(object_points, rvec, tvec, camera, None)
    return image.reshape(-1, 2)


def test_estimates_fov_from_marks_when_flag_is_wrong():
    room = np.array([[0, 0], [2, 0], [2, 2], [0, 2]], dtype=float)
    image = _project(room, fov=75, width=1920, height=1080)
    report = {}
    h, rotation, _ = calibrate(image, room, (1920, 1080), 60, report=report)
    assert report["fov_estimated"] == pytest.approx(75, abs=0.5)
    assert report["fov_used"] == pytest.approx(75, abs=0.5)
    assert report["max_reprojection_px"] < 0.5
    assert not report["warning"]
    assert np.allclose(floor_point(h, image[2]), room[2], atol=1e-4)


def test_inconsistent_marks_warn_instead_of_failing():
    room = np.array([[0, 0], [2, 0], [2, 2], [0, 2]], dtype=float)
    image = _project(room, fov=75, width=1920, height=1080)
    image[1] += [150, -90]  # a badly misplaced click; a free focal length absorbs small errors
    report = {}
    h, _, _ = calibrate(image, room, (1920, 1080), 60, report=report)
    assert report["max_reprojection_px"] > 5
    assert "reprojection" in report["warning"]
    for clicked, mark in zip(image, room):  # the floor mapping itself stays exact
        assert np.allclose(floor_point(h, clicked), mark, atol=1e-4)


def test_falls_back_to_flag_when_fov_is_not_estimable():
    """Camera straight above the floor: the view is fronto-parallel, so the
    homography carries no focal-length information."""
    room = np.array([[0, 0], [2, 0], [2, 2], [0, 2]], dtype=float)
    width, height, fov = 1920, 1080, 70
    focal = width / (2 * np.tan(np.deg2rad(fov) / 2))
    camera = np.array([[focal, 0, width / 2], [0, focal, height / 2], [0, 0, 1]], dtype=float)
    rotation = np.array([[1., 0, 0], [0, 0, 1], [0, -1, 0]])  # camera z = room -y (looking down)
    centre = np.array([1., 3., 1.])
    rvec, _ = cv2.Rodrigues(rotation)
    tvec = (-rotation @ centre).reshape(3, 1)
    object_points = np.column_stack((room[:, 0], np.zeros(4), room[:, 1]))
    image, _ = cv2.projectPoints(object_points, rvec, tvec, camera, None)
    report = {}
    calibrate(image.reshape(4, 2), room, (width, height), fov, report=report)
    assert report["fov_estimated"] is None
    assert report["fov_used"] == pytest.approx(fov)


def _write_video(path, frames=12, size=(320, 240)):
    writer = cv2.VideoWriter(str(path), cv2.VideoWriter_fourcc(*'MJPG'), 30, size)
    assert writer.isOpened()
    for i in range(frames):
        frame = np.full((size[1], size[0], 3), (i * 20) % 255, dtype=np.uint8)
        writer.write(frame)
    writer.release()


@pytest.mark.parametrize("extra", [["--skip-calibration"]])
def test_full_run_on_video_sends_one_datagram_per_frame(tmp_path, monkeypatch, extra):
    """End-to-end smoke test of main() without a camera or a display: the
    skip-calibration path once crashed with UnboundLocalError on `ok`."""
    from pathlib import Path
    import socket as socketlib
    if not (Path(mediapipe_main.__file__).with_name('pose_landmarker_full.task')).exists():
        pytest.skip("pose model not downloaded (run get_model.sh)")
    video = tmp_path / "synthetic.avi"
    _write_video(video)
    listener = socketlib.socket(socketlib.AF_INET, socketlib.SOCK_DGRAM)
    listener.bind(("127.0.0.1", 0)); listener.settimeout(2)
    port = listener.getsockname()[1]
    for name in ("imshow", "destroyAllWindows", "namedWindow"):
        monkeypatch.setattr(mediapipe_main.cv2, name, lambda *a, **k: None)
    monkeypatch.setattr(mediapipe_main.cv2, "waitKey", lambda *a, **k: -1)
    monkeypatch.setattr("sys.argv", ["main.py", "--video", str(video), "--target", f"127.0.0.1:{port}", *extra])
    mediapipe_main.main()
    received = []
    try:
        while True:
            received.append(listener.recv(65536))
    except socketlib.timeout:
        pass
    listener.close()
    assert len(received) == 12
    import json
    first = json.loads(received[0])
    assert first["v"] == 0 and first["space"] == "camera" and first["frame"] == 0
