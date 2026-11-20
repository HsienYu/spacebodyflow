# S1 verification on studio

Workflow: hybrid. Calibration, pairing, triangulation, stream validation and offline measurements were verified with synthetic tests. The camera path remains for the user to run on the Mac under `tests/manual/two-camera.md`.

Red run, before `sensing/core.py` existed: `ERROR tests/sensing/test_core.py`; `1 error in 0.54s`. Complete failure:

```text
==================================== ERRORS ====================================
_________________ ERROR collecting tests/sensing/test_core.py __________________
ImportError while importing test module '/home/uglycat/orca/workspaces/spacebodyflow/sbf-s1-sensing/tests/sensing/test_core.py'.
Hint: make sure your test modules/packages have valid Python names.
Traceback:
../../../../.local/share/uv/python/cpython-3.11.16-linux-x86_64-gnu/lib/python3.11/importlib/__init__.py:126: in import_module
    return _bootstrap._gcd_import(name[level:], package, level)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
tests/sensing/test_core.py:11: in <module>
    from core import (calibrate, load_calibration, select_camera, Pairer, triangulate,
E   ModuleNotFoundError: No module named 'core'
=========================== short test summary info ============================
ERROR tests/sensing/test_core.py
!!!!!!!!!!!!!!!!!!!! Interrupted: 1 error during collection !!!!!!!!!!!!!!!!!!!!
1 error in 0.54s
```

Final full `tests/sensing` command: `systemd-run --user --scope -p CPUQuota=600% sensing/.venv/bin/python -m pytest tests/sensing -q -s`. Summary: `17 passed in 0.29s`. Complete runner output is saved locally at `tests/sensing/results/pytest.txt` and the red output at `tests/sensing/results/pytest-red.txt` (both gitignored). A moving synthetic three-joint skeleton ran through two projected camera streams, pairing, triangulation, and a local UDP socket: maximum error `0.000000000 m` over 20 frames and 60 joints, noise-free. A separate test adds pixel noise and bounds the error below 0.03 m.

`bash -n sensing/run-mac.sh` and `python -m py_compile` on the production Python files passed. The Swift AVFoundation helper could not be built or run on studio, and no real camera, fps, latency, accuracy, or tracking-loss claim was measured. The user must compile and run it from a local Mac Terminal and execute the manual protocol.

Deviation from strict TDD: the initial calibration, pairing, triangulation, selection and stream cases were written and observed red before implementation. The synthetic end-to-end UDP and offline bone-analysis tests were added after their respective code was implemented, so those two checks were not red-first. The initial dependency installation failed because studio's default Python is 3.14 and the pinned NumPy wheel targets Python 3.11; a local Python 3.11.16 venv was then installed with `uv`, matching the Mac's required major/minor version. No camera access was attempted.
