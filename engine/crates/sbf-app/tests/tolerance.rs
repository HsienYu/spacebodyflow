//! Calibration tolerance for quick tests (user, 2026-11-22: "我們應該先可以設定容忍值").
use sbf_app::calibration::{CalibrationResult, calibration_verdict};
use sbf_app::multi::TrackingSettings;

fn result(rms: f32) -> CalibrationResult {
    serde_json::from_value(serde_json::json!({
        "camera_id": "id", "camera_name": "Cam Link 4K", "rms_px": rms, "worst_mark": 2,
        "reprojection_errors_px": vec![rms; 8], "reprojected_points_px": vec![[0.0, 0.0]; 8],
        "mark_indices": [0, 1, 2, 3, 4, 5, 6, 7], "fov_used_degrees": 62.0
    }))
    .unwrap()
}

#[test]
fn default_tolerance_is_5_and_is_not_sent() {
    let t = TrackingSettings::default();
    assert_eq!(t.tolerance_px, 5.0);
    assert!(!t.args().unwrap().iter().any(|a| a == "--tolerance-px"));
    // Settings saved before this change still load.
    let old: TrackingSettings = serde_json::from_str(
        r#"{"mode":"single","max_people":1,"synthetic_count":1,"show_area":true}"#,
    )
    .unwrap();
    assert_eq!(old.tolerance_px, 5.0);
}

#[test]
fn a_higher_tolerance_goes_to_sensing_and_restarts_it() {
    let mut t = TrackingSettings::default();
    let before = t.clone();
    t.tolerance_px = 30.0;
    let args = t.args().unwrap();
    let i = args.iter().position(|a| a == "--tolerance-px").unwrap();
    assert_eq!(args[i + 1], "30");
    assert!(t.needs_restart(&before, true));
    assert!(!t.needs_restart(&before, false));
    for bad in [0.0, 0.5, 101.0, f32::NAN, f32::INFINITY] {
        t.tolerance_px = bad;
        assert!(t.validate().is_err(), "{bad} accepted");
    }
}

#[test]
fn verdict_uses_the_tolerance_and_says_accuracy_is_reduced() {
    let (ok, msg) = calibration_verdict(&[result(13.3), result(28.8)], 5.0);
    assert!(!ok && msg.contains("failed"), "{msg}");
    let (ok, msg) = calibration_verdict(&[result(13.3), result(28.8)], 30.0);
    assert!(ok, "{msg}");
    assert!(
        msg.contains("test tolerance 30 px") && msg.contains("reduced"),
        "{msg}"
    );
    let (ok, _) = calibration_verdict(&[result(13.3), result(31.0)], 30.0);
    assert!(!ok);
    let (ok, msg) = calibration_verdict(&[result(2.0), result(1.0)], 30.0);
    assert!(
        ok && msg.contains("good") && !msg.contains("reduced"),
        "{msg}"
    );
}
