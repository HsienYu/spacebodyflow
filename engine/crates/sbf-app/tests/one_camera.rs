//! One-camera mode in the app (user, 2026-11-22: "也要可以使用一台"): camera B can be None.
use sbf_app::calibration::{
    CalibrationResult, ClickSession, MarksTable, calibration_verdict, parse_results, restore_clicks,
};
use sbf_app::multi::TrackingSettings;
use sbf_app::sensing::SensingSupervisor;
use std::time::{Duration, Instant};

fn marks() -> MarksTable {
    MarksTable::from_volume([2.4, 2.0, 1.7]).unwrap()
}

fn line(id: &str, rms: f32) -> String {
    serde_json::json!({
        "camera_id": id, "camera_name": "Cam", "rms_px": rms, "worst_mark": 0,
        "reprojection_errors_px": [rms, rms, rms, rms], "reprojected_points_px": [[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]],
        "mark_indices": [0, 1, 2, 3], "fov_used_degrees": 60.0
    })
    .to_string()
}

#[test]
fn clicks_need_only_camera_a_with_one_camera() {
    let mut s = ClickSession::with_cameras(marks(), 1);
    assert_eq!(s.cameras(), 1);
    for i in 0..4 {
        s.click(0, [10.0 * i as f32, 5.0 + i as f32]).unwrap();
    }
    assert!(s.ready());
    let g = s.next_step(true);
    assert!(
        g.contains("press Calibrate") && !g.contains("Camera B"),
        "{g}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&s.json([("id-a", "Cam", [1920, 1080])]).unwrap()).unwrap();
    assert_eq!(json["cameras"].as_array().unwrap().len(), 1);
    assert!(s.json([("a", "A", [1, 1]), ("b", "B", [1, 1])]).is_err());
    // Two cameras still need both.
    let mut two = ClickSession::new(marks());
    for i in 0..4 {
        two.click(0, [10.0 * i as f32, 5.0]).unwrap();
    }
    assert!(!two.ready());
}

#[test]
fn results_and_verdict_accept_one_camera() {
    let r: Vec<CalibrationResult> = parse_results(0, &line("id-a", 2.0), "", ["id-a"]).unwrap();
    assert_eq!(r.len(), 1);
    assert!(calibration_verdict(&r, 5.0).0);
    let two = format!("{}\n{}", line("id-a", 2.0), line("id-a", 2.0));
    assert!(parse_results(0, &two, "", ["id-a"]).is_err());
    assert!(parse_results(0, &line("id-a", 2.0), "", ["id-a", "id-b"]).is_err());
}

#[test]
fn last_clicks_restore_for_one_camera() {
    let file = serde_json::json!({"cameras": [{"uniqueID": "id-a", "image_size": [1920, 1080],
        "clicks": [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0], null, null, null, null]}]})
    .to_string();
    let (s, sizes) = restore_clicks(&marks(), &file, ["id-a"]).unwrap();
    assert_eq!(s.cameras(), 1);
    assert_eq!(sizes[0], [1920, 1080]);
    assert!(s.ready());
}

#[test]
fn sensing_starts_with_one_camera_without_cam_b() {
    use std::{fs, os::unix::fs::symlink};
    let root = std::env::temp_dir().join(format!("sbf-one-camera-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("sensing")).unwrap();
    fs::create_dir_all(root.join("engine/logs")).unwrap();
    fs::write(
        root.join("sensing/stub-body.sh"),
        "printf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args\"\necho 'Opened:'\necho 'fps_a=30 fps_b=0'\nsleep 2\n",
    )
    .unwrap();
    symlink(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/run-mac-stub.sh"
        ),
        root.join("sensing/run-mac.sh"),
    )
    .unwrap();
    let mut supervisor = SensingSupervisor::new(root.clone()).unwrap();
    let t = TrackingSettings::default();
    assert!(
        supervisor
            .start_with_tracking("", "B", "127.0.0.1:9600", &t)
            .is_err()
    );
    assert!(
        supervisor
            .start_with_tracking("A", "A", "127.0.0.1:9600", &t)
            .is_err()
    );
    supervisor
        .start_with_tracking("A", "", "127.0.0.1:9600", &t)
        .unwrap();
    let start = Instant::now();
    while !root.join("sensing/args").exists() && start.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let args = fs::read_to_string(root.join("sensing/args")).unwrap();
    assert!(args.starts_with("--cam-a\nA\n--target"), "{args}");
    assert!(!args.contains("--cam-b"));
    supervisor.stop();
    let _ = fs::remove_dir_all(root);
}
