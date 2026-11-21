"""Recorded synthetic four-person sequence through frame pairing, fusion, and UDP."""
import json
import os
import socket
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import Pairer, PoseSender, validate_message
from test_multi import A, B, K, FLOOR, TrackingArea, MultiPersonTracker, skeleton, view


def test_four_people_cross_leave_return_outside_udp():
    pairer = Pairer()
    tracker = MultiPersonTracker(K, A, K, B, TrackingArea.from_marks(FLOOR), 'multi', 4)
    listener = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    listener.bind(('127.0.0.1', 0)); listener.settimeout(1)
    sender = PoseSender(listener.getsockname())
    records = []
    started = time.perf_counter()
    try:
        for n in range(80):
            t = 1_000_000_000 + n * 33_000_000
            # Two cross, one exits for >1 s and returns, one remains outside.
            positions = [(.35 + .014*n, .55), (1.65 - .014*n, 1.35),
                         ((.5 if n < 20 or n >= 60 else -.35), 1.75), (2.5, .45)]
            a = [view(skeleton(*p), A, .18, n*10+i) for i, p in enumerate(positions)]
            b = [view(skeleton(*p), B, .18, n*10+100+i) for i, p in enumerate(reversed(positions))]
            assert pairer.push('a', (t, a)) == []
            for aa, bb, _ in pairer.push('b', (t + 2_000_000, b)):
                result = tracker.process(aa[1], bb[1], t)
                sent = sender.send(t, result['people'], mode='multi', detected=result['detected'],
                                   outside=result['outside'], stream_version=1)
                got = json.loads(listener.recv(65536))
                assert got == sent and validate_message(got)
                assert got['frame'] == n and got['detected'] == 4
                assert got['outside'] >= 1 and len(got['people']) <= 3
                records.append(got)
    finally:
        sender.close(); listener.close()
    elapsed = time.perf_counter() - started
    assert len(records) == 80
    before = {p['id'] for p in records[10]['people']}
    during = {p['id'] for p in records[45]['people']}
    after = {p['id'] for p in records[70]['people']}
    assert len(before) == 3 and len(during) == 2 and len(after) == 3
    assert len(before & during) == 2 and len(after - before) == 1
    if path := os.environ.get('SBF_SYNTHETIC_RECORD'):
        Path(path).write_text(''.join(json.dumps(message, allow_nan=False) + '\n' for message in records), encoding='utf-8')
    print(f'four-person synthetic UDP: 80 frames, {80/elapsed:.1f} fps pure-Python path, '
          f'outside={records[70]["outside"]}, retained crossing IDs={len(before & during)}')
