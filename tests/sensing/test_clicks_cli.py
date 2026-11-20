import hashlib
import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "sensing"))
import main
from test_core import FLOOR, camera, project


def case(tmp_path, clicks=None):
    marks_path = tmp_path / "marks.json"
    marks_path.write_text(json.dumps({"marks": [dict(zip(("x", "y", "z"), p)) for p in FLOOR.tolist()]}))
    payload = {"cameras": []}
    for camera_id, name, center in [
        ("id-a", "A; $(touch /tmp/sbf-camera-name-must-not-run)", (1, 2.2, -3)),
        ("id-b", "B", (3, 2.2, -1)),
    ]:
        pixels = project(FLOOR, *camera(center)).tolist() if clicks is None else clicks
        payload["cameras"].append({"uniqueID": camera_id, "name": name, "image_size": [1280, 720], "clicks": pixels})
    path = tmp_path / "clicks.json"
    path.write_text(json.dumps(payload))
    return marks_path, path


def test_clicks_file_must_be_well_formed(tmp_path):
    marks, path = case(tmp_path)
    path.write_text("{broken")
    with pytest.raises(ValueError, match="malformed clicks"):
        main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
    path.write_text(json.dumps({"cameras": []}))
    with pytest.raises(ValueError, match="two cameras"):
        main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)


def test_click_count_and_selected_ids_are_enforced(tmp_path):
    marks, path = case(tmp_path)
    payload = json.loads(path.read_text())
    complete = payload["cameras"][0]["clicks"].copy()
    payload["cameras"][0]["clicks"].pop()
    path.write_text(json.dumps(payload))
    with pytest.raises(ValueError, match="click count"):
        main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
    payload["cameras"][0]["clicks"] = complete
    payload["cameras"][0]["uniqueID"] = "unselected-id"
    path.write_text(json.dumps(payload))
    with pytest.raises(ValueError, match="selected"):
        main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)


@pytest.mark.parametrize("bad", [float("nan"), 1e12])
def test_nonfinite_and_huge_marks_are_refused(tmp_path, bad):
    marks, path = case(tmp_path)
    payload = json.loads(marks.read_text())
    payload["marks"][1]["x"] = bad
    marks.write_text(json.dumps(payload))
    with pytest.raises(ValueError, match="marks|coordinate|finite"):
        main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)


def test_success_writes_same_camera_id_path_and_json_lines(tmp_path, capsys):
    marks, path = case(tmp_path)
    main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
    lines = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert {line["camera_id"] for line in lines} == {"id-a", "id-b"}
    for line in lines:
        assert line["rms_px"] < 1
        assert len(line["reprojection_errors_px"]) == len(FLOOR)
        digest = hashlib.sha256(line["camera_id"].encode()).hexdigest()[:16]
        saved = json.loads((tmp_path / "runs" / "calibration" / f"{digest}.json").read_text())
        assert saved["camera_id"] == line["camera_id"]
        assert saved["rms_px"] == line["rms_px"]
    assert not Path("/tmp/sbf-camera-name-must-not-run").exists()


def test_one_camera_may_hide_a_mark_and_retains_original_mark_indices(tmp_path, capsys):
    marks, path = case(tmp_path)
    payload = json.loads(path.read_text())
    payload["cameras"][0]["clicks"][4] = None
    path.write_text(json.dumps(payload))
    main.calibrate_from_clicks(path, marks, "id-a", "id-b", 71.075, tmp_path)
    results = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    a = next(result for result in results if result["camera_id"] == "id-a")
    assert a["mark_indices"] == [0, 1, 2, 3, 5, 6, 7]
    assert len(a["reprojected_points_px"]) == 7


def test_main_cli_routes_click_file_without_opening_cameras(tmp_path, monkeypatch, capsys):
    marks, path = case(tmp_path)
    original = main.calibrate_from_clicks
    monkeypatch.setattr(main, "calibrate_from_clicks", lambda clicks, marks_path, a, b, fov: original(clicks, marks_path, a, b, fov, tmp_path))
    monkeypatch.setattr(main, "devices", lambda: (_ for _ in ()).throw(AssertionError("camera listing must not run")))
    monkeypatch.setattr(sys, "argv", ["main.py", "--cam-a", "id-a", "--cam-b", "id-b", "--marks", str(marks), "--fov", "71.075", "--calibrate-from-clicks", str(path)])
    main.main()
    assert len(capsys.readouterr().out.splitlines()) == 2
