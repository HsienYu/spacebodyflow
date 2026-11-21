"""Airborne and floor poses must not be mistaken for cross-camera identity errors."""
import sys
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import MultiPersonTracker, TrackingArea, match_poses
from test_multi import A, B, K, FLOOR, skeleton, view


def views(bodies, noise, trial, frame):
    a = [view(body, A, noise, trial*10000+frame*10+i) for i, body in enumerate(bodies)]
    b = [view(body, B, noise, trial*10000+frame*10+100+i) for i, body in enumerate(reversed(bodies))]
    return a, b


def raised(body, height):
    return {name: point + [0, height, 0] for name, point in body.items()}


@pytest.mark.parametrize('count', [1, 2])
@pytest.mark.parametrize('peak', [.5, .8])
@pytest.mark.parametrize('noise', [1, 3])
def test_parabolic_jump_keeps_two_camera_match_and_id(count, peak, noise):
    positions = [(1., 1.)] if count == 1 else [(.5, .8), (1.5, 1.2)]
    tracker = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'multi', 4)
    history = [[] for _ in positions]
    for frame in range(10):
        fraction = frame / 9
        height = peak * 4 * fraction * (1 - fraction)
        bodies = [raised(skeleton(*position), height) for position in positions]
        a, b = views(bodies, noise, 0, frame)
        if count == 1:
            pairs, unmatched_a, unmatched_b = match_poses(a, b, K, A, K, B)
            assert pairs == [(0, 0)]
            assert not unmatched_a and not unmatched_b
        result = tracker.process(a, b, 1_000_000_000 + frame*33_000_000)
        assert len(result['accepted_errors_px']) == count
        assert result['unmatched_a'] == result['unmatched_b'] == 0
        assert len(result['people']) == count
        people = sorted(result['people'], key=lambda p: next(j['x'] for j in p['joints'] if j['name']=='pelvis'))
        for index, person in enumerate(people):
            assert person['joints']
            assert all(j['conf'] > .5 for j in person['joints'])
            history[index].append(person['id'])
    assert all(len(set(ids)) == 1 for ids in history)
    print(f'jump count={count} peak={peak} noise={noise}: matched={count*10}/{count*10} '
          'full_frames=10/10 ids_stable=True')


@pytest.mark.parametrize('noise', [1, 3])
def test_floor_work_raised_ankles_keeps_id_for_two_seconds(noise):
    tracker = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'single', 4)
    ids = []
    for frame in range(70):
        fraction = min(frame / 9, 1)
        body = skeleton(1., 1.)
        body['pelvis'][1] = 1. - .8*fraction
        for name in ('left_ankle', 'right_ankle'):
            body[name][1] = .04 + .86*fraction
        for name in ('left_shoulder', 'right_shoulder'):
            body[name][1] = 1.48 - 1.25*fraction
        a, b = views([body], noise, 4, frame)
        assert match_poses(a, b, K, A, K, B)[0] == [(0, 0)]
        result = tracker.process(a, b, 1_000_000_000 + frame*33_000_000)
        assert len(result['people']) == 1
        assert len(result['accepted_errors_px']) == 1
        assert all(j['conf'] > .5 for j in result['people'][0]['joints'])
        ids.append(result['people'][0]['id'])
    assert len(set(ids)) == 1
    print(f'floor noise={noise}: matched=70/70 full_frames=70/70 ids_stable=True')


@pytest.mark.parametrize('separation', [.4, .07])
def test_crossing_never_joins_the_wrong_people(separation):
    expected = {(0, 1), (1, 0)}
    kept = 0
    for trial in range(10):
        tracker = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'multi', 4,
                                     calibration_rms_px=(3,3))
        first_ids = None
        stable = True
        for frame in range(21):
            bodies = [skeleton(.3 + .065*frame, .6), skeleton(1.7 - .065*frame, .6 + separation)]
            a, b = views(bodies, 3, trial, frame)
            pairs, _, _ = match_poses(a, b, K, A, K, B, calibration_rms_px=(3,3))
            assert set(pairs) <= expected
            t_ns = 1_000_000_000 + frame*33_000_000
            predictions = [track['position3d'] + track['velocity'] * min(max(0, (t_ns-track['seen'])/1e9), .1)
                           for track in tracker.tracks.values()]
            tracked_pairs, _, _ = match_poses(a, b, K, A, K, B, calibration_rms_px=(3,3),
                                              track_predictions=predictions)
            assert set(tracked_pairs) <= expected
            result = tracker.process(a, b, t_ns)
            current_ids = {person['id'] for person in result['people']}
            if first_ids is None: first_ids = current_ids
            stable &= len(current_ids) == 2 and current_ids == first_ids
        final = {person['id']: next(j['x'] for j in person['joints'] if j['name']=='pelvis')
                 for person in result['people']}
        stable &= len(final) == 2 and final[min(first_ids)] > 1.2 and final[max(first_ids)] < .7
        if stable: kept += 1
    print(f'crossing separation={separation:.2f} m: IDs kept {kept}/10, wrong pairs 0')
