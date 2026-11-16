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
