import argparse
import json
import socket
import time
from datetime import datetime, timezone
from pathlib import Path

import cv2
import mediapipe as mp
import numpy as np
from mediapipe.tasks import python
from mediapipe.tasks.python import vision
from calibration import calibrate, normalized_image_points, place_joints

NAMES = {0: 'nose', 2: 'left_eye', 5: 'right_eye', 7: 'left_ear', 8: 'right_ear',
         11: 'left_shoulder', 12: 'right_shoulder', 13: 'left_elbow', 14: 'right_elbow',
         15: 'left_wrist', 16: 'right_wrist', 23: 'left_hip', 24: 'right_hip',
         25: 'left_knee', 26: 'right_knee', 27: 'left_ankle', 28: 'right_ankle'}
EDGES = [(11, 12), (11, 13), (13, 15), (12, 14), (14, 16), (23, 24), (23, 25), (25, 27), (24, 26), (26, 28)]


def parse_pairs(text):
    points = []
    for pair in text.split(';'):
        x, z = pair.split(',')
        points.append((float(x), float(z)))
    if len(points) != 4:
        raise ValueError('room marks must have four x,z pairs')
    return points


def get_clicks(frame, cap=None):
    """Show the camera live while the user clicks the 4 floor marks.

    A single still frame was often black on the Mac, because the camera's
    auto-exposure had not settled yet; a live view lets the user wait until
    the floor is visible. Keys: Enter confirms, r resets, Esc skips."""
    points = []
    name = 'Click floor marks 0,1,2,3 (live); Enter confirm, r reset, Esc skip'
    def click(event, x, y, _flags, _param):
        if event == cv2.EVENT_LBUTTONDOWN and len(points) < 4:
            points.append((x, y))
    cv2.namedWindow(name); cv2.setMouseCallback(name, click)
    while True:
        if cap is not None:
            ok, live = cap.read()
            if ok and live is not None and live.shape == frame.shape:
                frame = live
        shown = frame.copy()
        for index, (x, y) in enumerate(points):
            cv2.circle(shown, (x, y), 6, (0, 255, 0), -1)
            cv2.putText(shown, str(index), (x + 8, y), cv2.FONT_HERSHEY_SIMPLEX, .9, (0, 255, 0), 2)
        cv2.imshow(name, shown)
        key = cv2.waitKey(15) & 0xff
        if key == 27: cv2.destroyWindow(name); return None
        if key in (ord('r'), ord('R')): points.clear()
        if key == 13 and len(points) == 4: cv2.destroyWindow(name); return points


def save_calibration(clicks, frame_size, fov=None):
    width, height = frame_size
    pixels = ';'.join(f'{x},{y}' for x, y in clicks)
    normalized = ';'.join(f'{x:.8f},{y:.8f}' for x, y in normalized_image_points(clicks, frame_size))
    output = (f'frame size: {width}x{height}\n'
              f"--image-points '{pixels}'\n"
              f"--image-points-normalized '{normalized}'\n"
              + (f"--fov {fov:.1f}\n" if fov is not None else ""))
    run_dir = Path(__file__).resolve().parent.parent / 'runs' / f"mediapipe-{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')}"
    run_dir.mkdir(parents=True, exist_ok=False)
    path = run_dir / 'calibration.txt'
    path.write_text(output, encoding='utf-8')
    print(output, end='')
    print(f'Calibration saved: {path}')


def open_capture(source):
    """Open a camera index or video file; on macOS use AVFoundation explicitly."""
    import sys
    if isinstance(source, int) and sys.platform == 'darwin':
        return cv2.VideoCapture(source, cv2.CAP_AVFOUNDATION)
    return cv2.VideoCapture(source)


def read_first_frame(cap, timeout_s=5.0):
    """macOS cameras often return no frame right after opening (warm-up, or the
    first-run permission prompt), so retry for a few seconds before giving up."""
    deadline = time.monotonic() + timeout_s
    while True:
        ok, frame = cap.read()
        if ok and frame is not None:
            return frame
        if time.monotonic() >= deadline:
            return None
        time.sleep(0.1)


def list_devices(max_index=6):
    for i in range(max_index):
        cap = open_capture(i)
        if not cap.isOpened():
            print(f'device {i}: not available')
            continue
        frame = read_first_frame(cap, timeout_s=3.0)
        if frame is None:
            print(f'device {i}: opens but delivers no frames (virtual camera not running, or no permission)')
        else:
            print(f'device {i}: {frame.shape[1]}x{frame.shape[0]} frames OK')
        cap.release()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--video', type=Path)
    parser.add_argument('--device', type=int, default=0)
    parser.add_argument('--marks', default='0,0;2,0;2,2;0,2')
    parser.add_argument('--skip-calibration', action='store_true')
    parser.add_argument('--calibrate-only', action='store_true')
    parser.add_argument('--fov', type=float, default=60)
    parser.add_argument('--target', default='127.0.0.1:9600')
    parser.add_argument('--list-devices', action='store_true', help='probe camera indices 0-5 and exit')
    args = parser.parse_args()
    if args.calibrate_only and args.skip_calibration:
        parser.error('--calibrate-only and --skip-calibration cannot be combined')
    if args.list_devices:
        list_devices()
        return
    cap = open_capture(str(args.video) if args.video else args.device)
    if not cap.isOpened(): raise RuntimeError('Cannot open camera or video')
    frame = read_first_frame(cap)
    if frame is None:
        raise RuntimeError(
            'No frame from the camera within 5 s. Check System Settings > Privacy & Security > Camera '
            'allows your terminal app (then restart the terminal), close other apps using the camera, '
            'or pick another camera: run with --list-devices, then --device N.')
    ok = True  # the first frame is already in hand
    geometry = None
    if not args.skip_calibration:
        clicks = get_clicks(frame, None if args.video else cap)
        if clicks:
            report = {}
            geometry = calibrate(clicks, parse_pairs(args.marks), (frame.shape[1], frame.shape[0]), args.fov, report=report)
            source = 'estimated from the marks' if report['fov_estimated'] is not None else 'from --fov'
            print(f"Calibration: horizontal FOV {report['fov_used']:.1f} deg ({source}), "
                  f"max reprojection {report['max_reprojection_px']:.1f} px")
            if report['warning']:
                print(f"WARNING: {report['warning']}")
            save_calibration(clicks, (frame.shape[1], frame.shape[0]), report['fov_used'])
        elif args.calibrate_only:
            cap.release()
            cv2.destroyAllWindows()
            raise RuntimeError('Calibration was cancelled')
    if args.calibrate_only:
        cap.release()
        cv2.destroyAllWindows()
        return
    # Discard the paused calibration frame before latency measurement.
    if not args.skip_calibration:
        ok, frame = cap.read()
        if not ok: raise RuntimeError('Cannot read frame after calibration')
    host, port = args.target.rsplit(':', 1)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    options = vision.PoseLandmarkerOptions(base_options=python.BaseOptions(model_asset_path=str(Path(__file__).with_name('pose_landmarker_full.task'))), running_mode=vision.RunningMode.VIDEO, num_poses=1)
    with vision.PoseLandmarker.create_from_options(options) as landmarker:
        source_name = str(args.video) if args.video else f'camera index {args.device}'
        print(f'Streaming pose from {source_name} ({frame.shape[1]}x{frame.shape[0]}) to {host}:{port}', flush=True)
        frame_no = 0; last_ms = -1; start = time.monotonic()
        try:
            while ok:
                capture_ns = time.monotonic_ns()  # OpenCV does not expose host-clock frame capture time.
                rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
                image = mp.Image(image_format=mp.ImageFormat.SRGB, data=rgb)
                timestamp_ms = max(last_ms + 1, capture_ns // 1_000_000)
                last_ms = timestamp_ms
                result = landmarker.detect_for_video(image, timestamp_ms)
                joints = []
                if result.pose_world_landmarks and result.pose_landmarks:
                    world = result.pose_world_landmarks[0]
                    screen = result.pose_landmarks[0]
                    xyz = np.array([[p.x, p.y, p.z] for p in world])
                    if geometry:
                        ankle = ((screen[27].x + screen[28].x) * frame.shape[1] / 2,
                                 (screen[27].y + screen[28].y) * frame.shape[0] / 2)
                        xyz = place_joints(xyz, ankle, geometry[0], geometry[1])
                    for index, name in NAMES.items():
                        joints.append(dict(name=name, x=float(xyz[index, 0]), y=float(xyz[index, 1]), z=float(xyz[index, 2]), conf=float(screen[index].visibility)))
                    hip = (xyz[23] + xyz[24]) / 2
                    joints.append(dict(name='pelvis', x=float(hip[0]), y=float(hip[1]), z=float(hip[2]), conf=float(min(screen[23].visibility, screen[24].visibility))))
                    for a, b in EDGES:
                        pa = (round(screen[a].x * frame.shape[1]), round(screen[a].y * frame.shape[0]))
                        pb = (round(screen[b].x * frame.shape[1]), round(screen[b].y * frame.shape[0]))
                        cv2.line(frame, pa, pb, (0, 255, 0), 2)
                payload = dict(v=0, source='mediapipe', frame=frame_no, t_capture_ns=capture_ns,
                               t_send_ns=time.monotonic_ns(), space='room' if geometry else 'camera', joints=joints)
                sock.sendto(json.dumps(payload, separators=(',', ':')).encode(), (host, int(port)))
                fps = (frame_no + 1) / max(.001, time.monotonic() - start)
                cv2.putText(frame, f'{fps:.1f} fps', (12, 30), cv2.FONT_HERSHEY_SIMPLEX, .8, (0, 255, 0), 2)
                cv2.imshow('Pose preview', frame)
                if cv2.waitKey(1) & 0xff == 27: break
                frame_no += 1; ok, frame = cap.read()
        except KeyboardInterrupt:
            pass  # Ctrl-C is the normal way to end a run
        finally:
            cap.release(); sock.close(); cv2.destroyAllWindows()


if __name__ == '__main__': main()
