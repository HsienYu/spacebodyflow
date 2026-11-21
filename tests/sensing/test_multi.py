"""Synthetic S2 tests: calibrated views, identity, area, and UDP schema."""
import json
import socket
import sys
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import TrackingArea, MultiPersonTracker, match_poses, PoseSender, validate_message
from test_core import K, FLOOR, camera, project

A = camera((-.5, 2., -3.))
B = camera((3., 2., -1.))


def skeleton(x, z):
    return {name: np.array([x + dx, y, z + dz]) for name, dx, y, dz in (
        ('pelvis', 0, 1.0, 0), ('left_ankle', -.09, .04, 0),
        ('right_ankle', .09, .04, 0), ('left_shoulder', -.16, 1.48, 0),
        ('right_shoulder', .16, 1.48, 0), ('left_wrist', -.35, 1.1, .04),
        ('right_wrist', .35, 1.1, .04))}


def view(body, pose, noise=0, seed=0):
    rng = np.random.default_rng(seed)
    return {name: (project([point], *pose)[0] + rng.normal(0, noise, 2), .9)
            for name, point in body.items()}


def pipeline(mode='multi', maximum=4, margin=0):
    return MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR, margin), mode, maximum)


def step(p, people_a, people_b, t, noise=0):
    va = [view(skeleton(*pt), A, noise, 100 + i + int(t / 33_000_000)) for i, pt in enumerate(people_a)]
    vb = [view(skeleton(*pt), B, noise, 200 + i + int(t / 33_000_000)) for i, pt in enumerate(people_b)]
    return p.process(va, vb, t)


def test_area_hull_margin_and_bad_marks():
    marks = np.vstack((FLOOR[[0, 2, 4, 5, 6, 7, 1, 3]], [1, 1.5, 1]))
    area = TrackingArea.from_marks(marks)
    assert len(area.vertices) == 4
    assert area.contains((1, 1)) and area.contains((0, 0))
    assert not area.contains((2.05, 1))
    assert TrackingArea.from_marks(marks, .1).contains((2.05, 1))
    with pytest.raises(ValueError, match='floor marks'):
        TrackingArea.from_marks([[0, 0, 0], [1, 0, 0], [0, 1, 1]])
    with pytest.raises(ValueError, match='collinear'):
        TrackingArea.from_marks([[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0]])


def test_edge_hysteresis_100_frames():
    p = pipeline()
    ids = []
    for n in range(100):
        x = 0.012 * np.sin(n * 1.37)
        result = step(p, [(x, 1)], [(x, 1)], 1_000_000_000 + n * 33_000_000)
        ids.extend(person['id'] for person in result['people'])
    assert len(ids) >= 90 and len(set(ids)) == 1


@pytest.mark.parametrize('count', [2, 4])
def test_global_matching_with_noise(count):
    positions = [(.35, .4), (1.55, .5), (.4, 1.55), (1.6, 1.6)][:count]
    a = [view(skeleton(*pt), A, .35, i) for i, pt in enumerate(positions)]
    b = [view(skeleton(*pt), B, .35, 20 + i) for i, pt in enumerate(reversed(positions))]
    pairs, ua, ub = match_poses(a, b, K, A, K, B)
    assert pairs == [(i, count - i - 1) for i in range(count)]
    assert not ua and not ub


def test_inconsistent_pair_and_single_view_are_unmatched():
    a = [view(skeleton(.3, .4), A)]
    b = [view(skeleton(1.7, 1.6), B)]
    assert match_poses(a, b, K, A, K, B) == ([], [0], [0])
    p = pipeline()
    first = step(p, [(.5, .5)], [(.5, .5)], 1_000_000_000)
    ident = first['people'][0]['id']
    one = step(p, [(.5, .5)], [], 1_400_000_000)
    assert one['people'][0]['id'] == ident
    assert all(j['conf'] <= .5 for j in one['people'][0]['joints'])
    assert one['unmatched_a'] == 1


def test_one_view_fallback_uses_each_persons_own_depth():
    p = pipeline()
    start = step(p, [(.35,.4),(1.6,1.5)], [(.35,.4),(1.6,1.5)], 1_000_000_000)
    ids = [person['id'] for person in start['people']]
    one = step(p, [(.35,.4),(1.6,1.5)], [], 1_400_000_000)
    assert [person['id'] for person in one['people']] == ids
    positions = [next(j for j in person['joints'] if j['name']=='pelvis') for person in one['people']]
    assert positions[0]['x'] == pytest.approx(.35, abs=.03)
    assert positions[1]['x'] == pytest.approx(1.6, abs=.03)
    assert all(j['conf'] == pytest.approx(.45) for person in one['people'] for j in person['joints'])


def test_crossing_keeps_ids():
    p = pipeline()
    history = [[], []]
    for n in range(21):
        positions = [(.3 + .065*n, .75), (1.7 - .065*n, .82)]
        r = step(p, positions, positions[::-1], 1_000_000_000 + n*33_000_000, .15)
        assert len(r['people']) == 2
        by_z = sorted(r['people'], key=lambda person: next(j['z'] for j in person['joints'] if j['name'] in ('pelvis','left_ankle')))
        for i, person in enumerate(by_z): history[i].append(person['id'])
    assert len(set(history[0])) == len(set(history[1])) == 1
    assert history[0][0] != history[1][0]


def test_lost_return_and_teleport_get_new_ids():
    p = pipeline()
    old = step(p, [(.4, .4)], [(.4, .4)], 1_000_000_000)['people'][0]['id']
    assert step(p, [], [], 2_100_000_001)['people'] == []
    new = step(p, [(.4, .4)], [(.4, .4)], 2_200_000_000)['people'][0]['id']
    assert new > old
    assert step(p, [(5.4, .4)], [(5.4, .4)], 2_233_000_000)['people'] == []
    assert step(p, [(.4, .4)], [(.4, .4)], 2_266_000_000)['people'][0]['id'] == new


def test_single_first_in_and_handover():
    p = pipeline('single')
    first = step(p, [(.3, .3)], [(.3, .3)], 1_000_000_000)['people'][0]['id']
    r = step(p, [(.3, .3), (1., 1.)], [(1., 1.), (.3, .3)], 1_033_000_000)
    assert len(r['people']) == 1 and r['people'][0]['id'] == first
    r = step(p, [(-.2, .3), (1., 1.)], [(1., 1.), (-.2, .3)], 1_066_000_000)
    assert len(r['people']) == 1 and r['people'][0]['id'] != first
    assert step(p, [], [], 2_200_000_000)['people'] == []


def test_multi_limit_waiting_and_outside_count():
    p = pipeline('multi', 2)
    r = step(p, [(.3,.3),(.7,.7),(1.2,1.2),(2.5,1)], [(.3,.3),(.7,.7),(1.2,1.2),(2.5,1)], 1_000_000_000)
    assert r['detected'] == 4 and r['outside'] == 1
    assert len(r['people']) == 2
    first_ids = [person['id'] for person in r['people']]
    r = step(p, [(-.2,.3),(.7,.7),(1.2,1.2)], [(-.2,.3),(.7,.7),(1.2,1.2)], 1_033_000_000)
    assert len(r['people']) == 2 and r['people'][0]['id'] == first_ids[1]


def test_nonfinite_landmarks_and_message_schema():
    p = pipeline()
    bad = view(skeleton(.5, .5), A)
    bad['pelvis'] = (np.array([float('nan'), 10.]), .9)
    with pytest.raises(ValueError, match='finite'):
        p.process([bad], [], 1_000_000_000)
    body = step(p, [(.5,.5)], [(.5,.5)], 1_033_000_000)
    listener = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    listener.bind(('127.0.0.1', 0)); listener.settimeout(1)
    sender = PoseSender(listener.getsockname())
    v1 = sender.send(1, body['people'], mode='multi', detected=body['detected'], outside=body['outside'], stream_version=1)
    assert json.loads(listener.recv(65536)) == v1 and validate_message(v1)
    assert v1['v'] == 1 and set(v1) == {'v','source','frame','t_capture_ns','t_send_ns','space','mode','detected','outside','people'}
    assert isinstance(v1['people'][0]['id'], int) and 0 <= v1['people'][0]['id'] <= 0xffffffff
    with pytest.raises(ValueError, match='id'):
        validate_message({**v1, 'people': [{**v1['people'][0], 'id': 2**32}]})
    with pytest.raises(ValueError, match='finite|coordinates'):
        validate_message({**v1, 'people': [{**v1['people'][0], 'joints': [{**v1['people'][0]['joints'][0], 'x': float('inf')}]}]})
    v0 = sender.send(2, body['people'][0]['joints'], stream_version=0)
    assert json.loads(listener.recv(65536)) == v0 and validate_message(v0) and v0['v'] == 0
    sender.close(); listener.close()


@pytest.mark.parametrize('bad', ['0', '9'])
def test_max_people_cli_refuses_out_of_range(bad, monkeypatch, capsys):
    import main
    monkeypatch.setattr(sys, 'argv', ['main.py', '--max-people', bad, '--list-cameras'])
    with pytest.raises(SystemExit) as error: main.main()
    assert error.value.code == 2
    assert 'max people must be 1 to 4' in capsys.readouterr().err


def test_detector_keeps_each_pose_separate():
    import main
    def person(x):
        landmarks = [SimpleNamespace(x=x, y=.5, visibility=.9) for _ in range(33)]
        return landmarks
    result = SimpleNamespace(pose_landmarks=[person(.25), person(.75)])
    poses = main.landmarks(result, (1280, 720))
    assert len(poses) == 2
    assert poses[0]['pelvis'][0][0] == 320
    assert poses[1]['pelvis'][0][0] == 960


def test_four_people_match_at_three_pixel_noise():
    positions = [(.35, .4), (1.55, .5), (.4, 1.55), (1.6, 1.6)]
    for trial in range(30):
        a = [view(skeleton(*pt), A, 3, trial*50+i) for i, pt in enumerate(positions)]
        b = [view(skeleton(*pt), B, 3, trial*50+20+i) for i, pt in enumerate(reversed(positions))]
        assert match_poses(a, b, K, A, K, B) == ([(0,3),(1,2),(2,1),(3,0)], [], [])


def test_four_people_match_at_five_pixel_noise_and_four_pixel_calibration_rms():
    positions = [(.35, .4), (1.55, .5), (.4, 1.55), (1.6, 1.6)]
    for trial in range(30):
        a = [view(skeleton(*pt), A, 5, trial*50+i) for i, pt in enumerate(positions)]
        b = [view(skeleton(*pt), B, 5, trial*50+20+i) for i, pt in enumerate(reversed(positions))]
        assert match_poses(a, b, K, A, K, B, calibration_rms_px=(4,4)) == ([(0,3),(1,2),(2,1),(3,0)], [], [])


def test_similar_but_inconsistent_people_still_refused_with_calibration_rms():
    a = [view(skeleton(.8,.8), A)]
    b = [view(skeleton(1.3,.8), B)]
    diagnostics = {}
    assert match_poses(a, b, K, A, K, B, calibration_rms_px=(4,4), diagnostics=diagnostics) == ([], [0], [0])
    assert diagnostics['refused_pairs'] == 1
    assert diagnostics['accepted_errors_px'] == []


def test_crossing_at_four_tenths_separation_with_three_pixel_noise():
    for trial in range(10):
        p = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'multi', 4,
                               calibration_rms_px=(3,3))
        history = [[], []]
        for n in range(21):
            positions = [(.3 + .065*n, .6), (1.7 - .065*n, 1.0)]
            a = [view(skeleton(*pt), A, 3, trial*10000+n*10+i) for i, pt in enumerate(positions)]
            b = [view(skeleton(*pt), B, 3, trial*10000+n*10+100+i) for i, pt in enumerate(positions[::-1])]
            r = p.process(a, b, 1_000_000_000 + n*33_000_000)
            assert len(r['people']) == 2
            by_z = sorted(r['people'], key=lambda person: next(j['z'] for j in person['joints'] if j['name'] in ('pelvis','left_ankle')))
            for i, person in enumerate(by_z): history[i].append(person['id'])
        assert len(set(history[0])) == len(set(history[1])) == 1
        assert history[0][0] != history[1][0]


def test_match_threshold_override_cli_and_diagnostics(monkeypatch):
    import main
    captured = []
    monkeypatch.setattr(main, 'run', captured.append)
    monkeypatch.setattr(sys, 'argv', ['main.py', '--match-threshold-px', '12.5'])
    main.main()
    assert captured[0].match_threshold_px == 12.5


def test_match_diagnostics_feed_log_fields():
    import main
    p = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'multi', 4,
                           calibration_rms_px=(4,4))
    a = [view(skeleton(.5,.5), A), view(skeleton(.3,1.6), A)]
    b = [view(skeleton(.5,.5), B), view(skeleton(1.3,.8), B)]
    result = p.process(a, b, 1_000_000_000)
    assert result['refused_pairs'] == 1
    assert len(result['accepted_errors_px']) == 1
    fields = main.matching_log_fields(result['accepted_errors_px'], result['refused_pairs'])
    assert 'epipolar_median_px=' in fields and fields.endswith('refused_pairs=1')
    assert main.matching_log_fields([], 0) == 'epipolar_median_px=n/a refused_pairs=0'
