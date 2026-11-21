# Multi-person sensing on the Mac

Run in a local Mac Terminal with the taped area and two fixed, calibrated cameras. Use `tests/manual/two-camera.md` for camera placement, calibration, permissions, and lighting. Keep the camera mounts and zoom unchanged. Do not record names or video. Use the calibration marks in `sensing/marks.json`; check that the tape encloses the intended convex area.

## Setup

List cameras, then start this local UDP receiver. It prints each v1 datagram's frame, mode, detected, outside, and person IDs. Keep the sensing run log path printed at startup. In another local Terminal run:

```sh
python3.11 - <<'PY'
import json, socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(('127.0.0.1', 9600))
while True:
    m = json.loads(s.recv(65536))
    print(m['frame'], m['mode'], m['detected'], m['outside'],
          [p['id'] for p in m['people']], flush=True)
PY
```

Start sensing separately:

```sh
./sensing/run-mac.sh --list-cameras
./sensing/run-mac.sh --cam-a 'FIRST UNIQUE ID' --cam-b 'SECOND UNIQUE ID' --marks sensing/marks.json --people single --area-margin 0
```

For Multi, stop the source and restart it with `--people multi --max-people 4`. Run a separate trial with `--max-people 2` to check that later entrants wait. Use a synchronized phone video of the tape and the receiver display, if available, only for timing; do not store identifiable footage in the repository. Note the wall-clock timezone and the run directory.

## Actions and expected observations

| Trial | Action | Expected output |
| --- | --- | --- |
| Single, one | One person enters and moves inside for 20 seconds. | One stable ID and one person in each visible packet. |
| Single, second | A second person stands outside for 10 seconds, then enters and walks nearer the centre. | `outside` increases while outside; the first person's ID stays selected after the second enters. |
| Single hand-over | First person walks more than 0.10 m beyond the tape and remains outside. | The second person's existing ID takes over; no ID recycling. |
| Multi 2, 3, 4 | Restart Multi for each count; have people enter one at a time, move, cross paths, and pause. | Up to four IDs, stable through crossings; note pair fps separately at each count. |
| Multi limit | Run `--max-people 2`; have three people enter in order. | The first two IDs remain selected; the third takes a slot only after one leaves. |
| Edge crossing | One person walks out across the tape, pauses just outside, walks farther than 0.10 m out, and returns. | No rapid enter/leave flicker at the line; after leaving, return gets a new ID. |
| Baseline alignment | Two people stand in line with the camera baseline, then exchange positions slowly. | No merged skeleton or forced inconsistent camera pairing; note any unmatched detections and ID switches. |
| Brief occlusion | Cover one person in one camera for about 0.4 seconds while still visible to the other. | ID remains and one-camera joint confidence is at most 0.5. |
| Jump | One person, then two people about 1 m apart, jump while both cameras see their full bodies. | IDs stay stable through take-off and landing; accepted two-camera pairs continue while ankles are airborne. |
| Floor work | One person lowers to the floor and raises both legs for about 2 seconds. | The person remains inside with one stable ID and two-camera joints while the ankles are high. |

For every trial record: pair fps from `pair_rate` (Single, and separately 2, 3, 4 people), `id_switches`, `unmatched_a`, `unmatched_b`, `epipolar_median_px`, `refused_pairs`, lost tracks or unexpected new IDs, enter and leave latency measured from crossing the tape to the first changed packet, and a few one-second `fps_a=` log lines. Note the effective match threshold printed at startup and both cameras' calibration RMS. A rising refused count or median near the threshold is evidence to inspect calibration and landmark quality; if testing `--match-threshold-px`, record both runs and check that no people merge. Keep camera IDs in a private local note if needed; omit identifying data from shared reports. There is no Multi fps pass threshold yet: report the numbers to the user for a ceiling decision. If a camera moves or the calibration RMS exceeds 5 px, recalibrate before evaluating tracking.
