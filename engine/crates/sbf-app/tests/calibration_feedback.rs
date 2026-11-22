//! 2026-11-22 user requests after a failed calibration:
//! "可以有校正失敗的顯示" (show calibration failure) and
//! "存好的 marker 不會讀取 讓我下次可以微調" (reload the saved clicks to fine-tune them).
use sbf_app::calibration::{
    CalibrationResult, Click, MarksTable, calibration_verdict, latest_clicks_file, restore_clicks,
};
use sbf_app::sensing::tracking_warning;

fn marks() -> MarksTable {
    MarksTable::from_volume([2.4, 4.0, 1.7]).unwrap()
}

fn result(name: &str, rms: f32) -> CalibrationResult {
    serde_json::from_value(serde_json::json!({
        "camera_id": name, "camera_name": name, "rms_px": rms, "worst_mark": 2,
        "reprojection_errors_px": vec![rms; 8], "reprojected_points_px": vec![[0.0, 0.0]; 8],
        "mark_indices": [0, 1, 2, 3, 4, 5, 6, 7], "fov_used_degrees": 62.0
    }))
    .unwrap()
}

#[test]
fn verdict_fails_above_5_px_and_names_the_camera() {
    let (ok, msg) = calibration_verdict(&[result("Cam A", 13.3), result("Cam B", 28.8)], 5.0);
    assert!(!ok);
    assert!(
        msg.contains("failed") && msg.contains("A") && msg.contains("13.3"),
        "{msg}"
    );
    assert!(msg.contains("B") && msg.contains("28.8"), "{msg}");
    assert!(msg.contains("lens"), "{msg}");
    let (ok, msg) = calibration_verdict(&[result("Cam A", 4.0), result("Cam B", 2.0)], 5.0);
    assert!(ok, "{msg}");
    assert!(msg.contains("usable"), "{msg}");
    let (ok, msg) = calibration_verdict(&[result("Cam A", 1.0), result("Cam B", 2.0)], 5.0);
    assert!(ok && msg.contains("good"), "{msg}");
    // NaN is never a pass.
    let mut nan = result("Cam A", 1.0);
    nan.rms_px = f32::NAN;
    assert!(!calibration_verdict(&[nan, result("Cam B", 1.0)], 5.0).0);
}

#[test]
fn last_clicks_are_restored_per_camera_id() {
    let m = marks();
    let file = serde_json::json!({"cameras": [
        {"uniqueID": "idB", "name": "Cam Link 4K", "image_size": [1920, 1080],
         "clicks": [[10.0, 20.0], [11.0, 21.0], [12.0, 22.0], [13.0, 23.0], null, null, null, null]},
        {"uniqueID": "idA", "name": "Cam Link 4K", "image_size": [1920, 1080],
         "clicks": [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0], [9.0, 1.0], [2.0, 3.0], [4.0, 5.0], [6.0, 7.0]]}
    ]})
    .to_string();
    let (s, size) = restore_clicks(&m, &file, ["idA", "idB"]).unwrap();
    assert_eq!(size, [[1920, 1080], [1920, 1080]]);
    assert_eq!(s.point(0, 1), Some([3.0, 4.0]));
    assert_eq!(s.point(1, 0), Some([10.0, 20.0]));
    assert_eq!(s.states(1)[4], Click::Pending);
    assert!(s.ready());
    // A dragged point can be adjusted afterwards.
    let mut s = s;
    s.adjust(0, 1, [30.0, 40.0]).unwrap();
    assert_eq!(s.point(0, 1), Some([30.0, 40.0]));
}

#[test]
fn restore_refuses_other_cameras_other_mark_counts_and_garbage() {
    let m = marks();
    let good = |id: &str, n: usize| serde_json::json!({"uniqueID": id, "image_size": [1920, 1080], "clicks": vec![[1.0, 1.0]; n]});
    let other = serde_json::json!({"cameras": [good("idX", 8), good("idB", 8)]}).to_string();
    assert!(restore_clicks(&m, &other, ["idA", "idB"]).is_err());
    let count = serde_json::json!({"cameras": [good("idA", 9), good("idB", 9)]}).to_string();
    assert!(restore_clicks(&m, &count, ["idA", "idB"]).is_err());
    let nan = r#"{"cameras":[{"uniqueID":"idA","image_size":[1920,1080],"clicks":[[1e40,1]]}]}"#;
    assert!(restore_clicks(&m, nan, ["idA", "idB"]).is_err());
    assert!(restore_clicks(&m, "not json", ["idA", "idB"]).is_err());
    assert!(restore_clicks(&m, &"x".repeat(2_000_000), ["idA", "idB"]).is_err());
}

#[test]
fn latest_clicks_file_is_the_newest_by_timestamp_name() {
    let dir = std::env::temp_dir().join(format!("sbf-clicks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(latest_clicks_file(&dir).is_none());
    for n in ["1795351692965256000", "1795352542448016000", "999"] {
        std::fs::write(dir.join(format!("calibration-clicks-{n}.json")), "{}").unwrap();
    }
    std::fs::write(dir.join("calibration-clicks-zzz.txt"), "{}").unwrap();
    assert_eq!(
        latest_clicks_file(&dir).unwrap().file_name().unwrap(),
        "calibration-clicks-1795352542448016000.json"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// The user's run: two cameras see people, every pairing refused, nobody tracked.
#[test]
fn tracking_warning_explains_refused_pairs_and_outside() {
    let refused = "2026-11-22 14:03:38,133 INFO fps_a=37.6 fps_b=37.6 pair_rate=35.6 skew_ms_p95=16.3 latency_ms_p95=40.8 tracking_loss_pct=100.0 dropped_a=82 dropped_b=349 people=0.0 outside=0 id_switches=0 unmatched_a=36 unmatched_b=35 epipolar_median_px=n/a refused_pairs=35";
    let w = tracking_warning(refused).unwrap();
    assert!(w.contains("refused") && w.contains("recalibrate"), "{w}");
    let outside = refused
        .replace("outside=0", "outside=30")
        .replace("refused_pairs=35", "refused_pairs=0");
    let w = tracking_warning(&outside).unwrap();
    assert!(w.contains("outside"), "{w}");
    let tracked = refused.replace("people=0.0", "people=1.0");
    assert!(tracking_warning(&tracked).is_none());
    let empty_room = refused
        .replace("unmatched_a=36", "unmatched_a=0")
        .replace("unmatched_b=35", "unmatched_b=0")
        .replace("refused_pairs=35", "refused_pairs=0");
    assert!(tracking_warning(&empty_room).is_none());
    // Only the newest log line counts.
    assert!(tracking_warning(&format!("{refused}\n{tracked}")).is_none());
    assert!(tracking_warning("garbage people=abc refused_pairs=").is_none());
}
