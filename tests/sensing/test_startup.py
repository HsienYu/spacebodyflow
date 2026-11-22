"""First start on a new Mac (user, 2026-11-22: "camera stalled for 5 s" on the second Mac).
Importing MediaPipe pulls in matplotlib, which builds its font cache on first use; with the
first load of the libraries that took longer than the 5 s a running camera may pause, so the
stall check fired before the pose model was ready. The stall clock now starts once the model
has loaded; loading itself has a separate, generous limit."""
import json
import socket
import sys
import threading
import time
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import StallWatch  # noqa: E402
from test_core import FLOOR, project  # noqa: E402
from test_mono import frames  # noqa: E402
from test_multi import A  # noqa: E402
import main  # noqa: E402


class Clock:
    def __init__(self): self.t = 100.
    def __call__(self): return self.t


def test_no_stall_while_the_model_loads_then_five_seconds_after():
    clock = Clock()
    watch = StallWatch(stall_s=5, startup_s=180, clock=clock)
    clock.t += 60
    watch.check(ready=False)                     # a minute of loading is fine
    clock.t += 1
    watch.check(ready=True)                      # loaded: the stall clock starts now
    clock.t += 4.9
    watch.check(ready=True)
    watch.seen()
    clock.t += 4.9
    watch.check(ready=True)
    clock.t += .2
    with pytest.raises(RuntimeError, match='camera stalled for 5 s'):
        watch.check(ready=True)


def test_a_model_that_never_loads_fails_with_its_own_message():
    clock = Clock()
    watch = StallWatch(stall_s=5, startup_s=180, clock=clock)
    clock.t += 180.5
    with pytest.raises(RuntimeError, match='pose model did not load within 180 s'):
        watch.check(ready=False)


def test_a_frame_counts_as_ready():
    clock = Clock()
    watch = StallWatch(stall_s=5, startup_s=180, clock=clock)
    clock.t += 2
    watch.seen()
    clock.t += 5.5
    with pytest.raises(RuntimeError, match='stalled'):
        watch.check(ready=False)


def setup_one_camera(tmp_path, monkeypatch, fake_worker):
    import argparse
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

    monkeypatch.setattr(main, 'Capture', FakeCapture)
    monkeypatch.setattr(main, 'worker', fake_worker)
    monkeypatch.setattr(main, 'devices', lambda: [{'id': 'id-a', 'name': 'Cam'}])
    rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); rx.bind(('127.0.0.1', 0)); rx.settimeout(3)
    args = argparse.Namespace(cam_a='id-a', cam_b=None, list_cameras=False, calibrate=False, calibrate_from_clicks=None,
                              lens_from_frames=None, marks=marks, fov=71.075, target='%s:%d' % rx.getsockname(),
                              preview_target='127.0.0.1:9', no_preview=True, people='single', max_people=1,
                              area_margin=.3, stream_version=1, match_threshold_px=None, tolerance_px=None, pair_ms=17.)
    return args, rx


def test_slow_model_load_does_not_stop_one_camera_tracking(tmp_path, monkeypatch):
    monkeypatch.setattr(main, 'STALL_S', .2)

    def slow_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None,
                    preview=None, with_world=False, with_frame=False, ready=None):
        time.sleep(.6)                           # the model loads for longer than the stall limit
        ready.set()
        for t, views, worlds in frames([((1., 1.), (1.2, 1.2))], 6):
            output.put((side, (t + 1, (views, worlds))))
        time.sleep(.1); stop.set()

    args, rx = setup_one_camera(tmp_path, monkeypatch, slow_worker)
    main.run(args)
    assert json.loads(rx.recv(65536))['source'] == 'mediapipe-mono'
    rx.close()


def test_a_camera_that_stops_after_loading_is_still_reported(tmp_path, monkeypatch):
    monkeypatch.setattr(main, 'STALL_S', .2)

    def silent_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None,
                      preview=None, with_world=False, with_frame=False, ready=None):
        ready.set()
        stop.wait(3)

    args, rx = setup_one_camera(tmp_path, monkeypatch, silent_worker)
    with pytest.raises(RuntimeError, match='camera stalled'):
        main.run(args)
    rx.close()


def test_a_model_that_never_loads_stops_one_camera_tracking(tmp_path, monkeypatch):
    monkeypatch.setattr(main, 'STARTUP_S', .3)

    def stuck_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None,
                     preview=None, with_world=False, with_frame=False, ready=None):
        stop.wait(3)

    args, rx = setup_one_camera(tmp_path, monkeypatch, stuck_worker)
    with pytest.raises(RuntimeError, match='pose model did not load'):
        main.run(args)
    rx.close()


def test_parent_watch_notices_the_app_going_away():
    from core import ParentWatch
    ppid = [500]
    watch = ParentWatch(getppid=lambda: ppid[0])
    assert not watch.gone()
    ppid[0] = 1                                  # the app died; launchd adopted sensing
    assert watch.gone()
    # Started directly by launchd (or init): nothing to watch.
    assert not ParentWatch(getppid=lambda: 1).gone()


def test_one_camera_tracking_stops_when_the_app_quits(tmp_path, monkeypatch):
    """Sensing runs in its own process group, so a Cmd-Q, a closed Terminal or a crash of the
    app does not stop it; it must notice and exit, or it keeps sending old previews and poses."""
    import core
    calls = [0]
    real = core.os.getppid()

    def fake_getppid():
        calls[0] += 1
        return real if calls[0] < 15 else 1

    monkeypatch.setattr(core.os, 'getppid', fake_getppid)

    def busy_worker(side, capture, first, size, output, errors, stop, model, num_poses, undistort=None,
                    preview=None, with_world=False, with_frame=False, ready=None):
        ready.set()
        deadline = time.monotonic() + 5
        for t, views, worlds in frames([((1., 1.), (1.2, 1.2))], 400):
            if stop.is_set() or time.monotonic() > deadline: break
            output.put((side, (t + 1, (views, worlds))))
            time.sleep(.01)

    args, rx = setup_one_camera(tmp_path, monkeypatch, busy_worker)
    started = time.monotonic()
    main.run(args)
    assert time.monotonic() - started < 3
    rx.close()
