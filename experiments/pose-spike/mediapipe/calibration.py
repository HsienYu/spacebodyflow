"""Floor geometry. Room axes: x/z on floor, y up; OpenCV camera axes: x right, y down, z forward."""
import cv2
import numpy as np


def normalized_image_points(image_points, image_size):
    """Top-left origin, x right and y down, divided by the frame width/height."""
    points = np.asarray(image_points, dtype=np.float64)
    width, height = image_size
    if points.shape != (4, 2) or width <= 0 or height <= 0 or not np.isfinite(points).all():
        raise ValueError("four finite image points and positive frame size are required")
    result = points / np.array([width, height])
    if np.any(result < 0) or np.any(result > 1):
        raise ValueError("image points must be inside the frame")
    return result


def pixel_image_points(normalized_points, image_size):
    points = np.asarray(normalized_points, dtype=np.float64)
    width, height = image_size
    if points.shape != (4, 2) or width <= 0 or height <= 0 or not np.isfinite(points).all() or np.any(points < 0) or np.any(points > 1):
        raise ValueError("four normalized points in 0..1 and positive frame size are required")
    return points * np.array([width, height])


def estimate_focal(image_points, room_points, image_size):
    """Focal length (pixels) from one floor homography, assuming square pixels,
    zero skew and the principal point at the image centre (Zhang's constraints:
    the homography's first two columns are orthogonal and equal in length after
    removing the intrinsics). Returns None when the view is too close to
    fronto-parallel for the focal length to be observable."""
    width, height = image_size
    centred = np.asarray(image_points, dtype=np.float64) - [width / 2, height / 2]
    g = cv2.getPerspectiveTransform(np.asarray(room_points, dtype=np.float32), centred.astype(np.float32))
    (a1, a2), (b1, b2), (c1, c2) = g[0, :2], g[1, :2], g[2, :2]
    # u = 1/f^2:  u*(a1a2 + b1b2) + c1c2 = 0  and  u*(a1^2+b1^2-a2^2-b2^2) + (c1^2-c2^2) = 0
    lhs = np.array([a1 * a2 + b1 * b2, a1 * a1 + b1 * b1 - a2 * a2 - b2 * b2])
    rhs = -np.array([c1 * c2, c1 * c1 - c2 * c2])
    scale = np.dot(lhs, lhs)
    if scale <= 0 or np.max(np.abs(rhs)) * width * width < 1e-6 * np.sqrt(scale):
        return None
    u = float(np.dot(lhs, rhs) / scale)
    if not np.isfinite(u) or u <= 0:
        return None
    focal = 1 / np.sqrt(u)
    fov = np.rad2deg(2 * np.arctan(width / (2 * focal)))
    return focal if 20 <= fov <= 150 else None


def calibrate(image_points, room_points, image_size, fov_degrees=60.0, report=None):
    """Floor homography (image -> room) plus camera pose.

    The focal length is estimated from the marks when observable; otherwise
    fov_degrees is used. A poor pose fit is reported in `report["warning"]`
    instead of raising, because the floor mapping itself is exact for any four
    non-collinear marks and is what places the dancer on the floor."""
    image = np.asarray(image_points, dtype=np.float64)
    room = np.asarray(room_points, dtype=np.float64)
    if image.shape != (4, 2) or room.shape != (4, 2) or not np.isfinite(image).all() or not np.isfinite(room).all():
        raise ValueError("exactly four finite image and room points are required")
    for points in (image, room):
        if abs(cv2.contourArea(points.astype(np.float32))) < 1e-4:
            raise ValueError("floor marks are degenerate or collinear")
    width, height = image_size
    if width <= 0 or height <= 0 or not 1 < fov_degrees < 179:
        raise ValueError("invalid image size or field of view")
    estimated = estimate_focal(image, room, image_size)
    focal = estimated if estimated is not None else width / (2 * np.tan(np.deg2rad(fov_degrees) / 2))
    camera_matrix = np.array([[focal, 0, width / 2], [0, focal, height / 2], [0, 0, 1]], dtype=np.float64)
    homography = cv2.getPerspectiveTransform(image.astype(np.float32), room.astype(np.float32))
    object_points = np.column_stack((room[:, 0], np.zeros(4), room[:, 1]))
    ok, rvec, tvec = cv2.solvePnP(object_points, image, camera_matrix, None, flags=cv2.SOLVEPNP_ITERATIVE)
    if not ok:
        raise ValueError("camera pose estimation failed")
    rotation, _ = cv2.Rodrigues(rvec)
    projected, _ = cv2.projectPoints(object_points, rvec, tvec, camera_matrix, None)
    reprojection = float(np.max(np.linalg.norm(projected.reshape(4, 2) - image, axis=1)))
    fov_used = float(np.rad2deg(2 * np.arctan(width / (2 * focal))))
    warning = ""
    if reprojection > 5:
        warning = (f"camera pose fits the marks poorly (max reprojection {reprojection:.1f} px): "
                   "check the tape forms the --marks shape and the clicks follow mark order; "
                   "floor position is still exact, body orientation may be tilted")
    if report is not None:
        report.update(fov_estimated=None if estimated is None else fov_used, fov_used=fov_used,
                      max_reprojection_px=reprojection, warning=warning)
    return homography, rotation, tvec


def floor_point(homography, image_point):
    p = cv2.perspectiveTransform(np.asarray(image_point, dtype=np.float64).reshape(1, 1, 2), homography)[0, 0]
    if not np.isfinite(p).all():
        raise ValueError("floor projection is invalid")
    return p


def place_joints(world_landmarks, image_ankle_midpoint, homography, rotation):
    """Landmarks have MediaPipe x right, y down, z forward; anchor ankle midpoint to floor."""
    world = np.asarray(world_landmarks, dtype=np.float64)
    if world.ndim != 2 or world.shape[1] != 3 or world.shape[0] <= 28:
        raise ValueError("expected MediaPipe world landmarks including both ankles")
    ankle = (world[27] + world[28]) / 2
    floor = floor_point(homography, image_ankle_midpoint)
    delta = (rotation.T @ (world - ankle).T).T
    return delta + np.array([floor[0], 0, floor[1]])
