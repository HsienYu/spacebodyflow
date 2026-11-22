"""Live camera preview from sensing to the app (user, 2026-11-22: "主要的 view 需要也有即時影像的
preview"). Sensing owns the cameras while tracking, so it sends small JPEG frames with the
detected skeleton drawn on them over UDP; the app shows them in the main view."""
import socket
import struct
import sys
from pathlib import Path

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import PREVIEW_MAGIC, PreviewSender, encode_preview  # noqa: E402

HEADER = struct.Struct('<4sBBIHH')


def frame(noise=False):
    rng = np.random.default_rng(1)
    if noise:
        return rng.integers(0, 255, (1080, 1920, 3), dtype=np.uint8)
    img = np.zeros((1080, 1920, 3), np.uint8)
    img[:, :, 1] = np.linspace(0, 255, 1920, dtype=np.uint8)
    return img


POSE = {'left_shoulder': ((900., 400.), .9), 'right_shoulder': ((1020., 400.), .9),
        'left_hip': ((920., 650.), .9), 'right_hip': ((1000., 650.), .9), 'nose': ((960., 300.), .9)}


def test_packet_has_header_and_a_small_jpeg_with_the_skeleton():
    packet = encode_preview(frame(), [POSE], side=1, frame_no=7)
    magic, version, side, number, w, h = HEADER.unpack_from(packet)
    assert (magic, version, side, number, w, h) == (PREVIEW_MAGIC, 1, 1, 7, 480, 270)
    assert len(packet) <= 60_000
    image = cv2.imdecode(np.frombuffer(packet[HEADER.size:], np.uint8), cv2.IMREAD_COLOR)
    assert image.shape == (270, 480, 3)
    plain = cv2.imdecode(np.frombuffer(encode_preview(frame(), [], 1, 7)[HEADER.size:], np.uint8), cv2.IMREAD_COLOR)
    # The skeleton is drawn near the scaled shoulder line (y 400 * 0.25 = 100).
    assert np.abs(image[95:105, 225:255].astype(int) - plain[95:105, 225:255].astype(int)).sum() > 1000


def test_noisy_frames_still_fit_one_datagram():
    packet = encode_preview(frame(noise=True), [], side=0, frame_no=1)
    assert packet is not None and len(packet) <= 60_000


def test_bad_input_is_refused():
    with pytest.raises(ValueError):
        encode_preview(frame(), [], side=2, frame_no=0)
    with pytest.raises(ValueError):
        encode_preview(np.zeros((10, 10), np.uint8), [], side=0, frame_no=0)
    # NaN or far-away landmarks are skipped, not drawn or crashed on.
    assert encode_preview(frame(), [{'nose': ((float('nan'), 1.), .9), 'left_hip': ((1e12, 5.), .9)}], 0, 0)


def test_sender_limits_the_rate_per_camera_and_reaches_a_socket():
    rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    rx.bind(('127.0.0.1', 0)); rx.settimeout(2)
    clock = iter([0.0, 0.05, 0.12, 0.13]).__next__
    sender = PreviewSender(rx.getsockname(), interval_s=.1, clock=clock)
    assert sender.maybe_send(0, frame(), [POSE]) is True      # t 0.00
    assert sender.maybe_send(0, frame(), [POSE]) is False     # t 0.05, too soon
    assert sender.maybe_send(0, frame(), [POSE]) is True      # t 0.12
    assert sender.maybe_send(1, frame(), [POSE]) is True      # t 0.13, other camera
    sides = sorted(HEADER.unpack_from(rx.recv(65536))[2] for _ in range(3))
    assert sides == [0, 0, 1]
    sender.close(); rx.close()
