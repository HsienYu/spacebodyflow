use sbf_app::center::{CenterPhase, CenterSampler};
use sbf_app::{
    multi::{TrackingMode, TrackingSettings, floor_hull, person_color, tracking_status},
    sensing::SensingSupervisor,
};
use sbf_core::pose::UdpPoseReceiver;
use sbf_core::{Engine, settings::Settings};
use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};

#[test]
fn tracking_args_restart_and_status() {
    let mut s = TrackingSettings::default();
    assert_eq!(
        s.args().unwrap(),
        vec!["--people", "single", "--max-people", "4"]
    );
    let old = s.clone();
    s.mode = TrackingMode::Multi;
    s.max_people = 3;
    assert!(s.needs_restart(&old, true));
    assert!(!s.needs_restart(&old, false));
    assert_eq!(
        s.args().unwrap(),
        vec!["--people", "multi", "--max-people", "3"]
    );
    s.max_people = 5;
    assert!(s.args().is_err());
    assert_eq!(tracking_status(3, 2), "3 tracked, 2 outside");
    let path = std::env::temp_dir().join(format!("sbf-e8-tracking-{}.json", std::process::id()));
    s.max_people = 3;
    s.save(&path).unwrap();
    assert_eq!(TrackingSettings::load(&path).unwrap(), s);
    let _ = std::fs::remove_file(path);
}

#[test]
fn set_center_rejects_multiple_during_sampling() {
    let mut sampler = CenterSampler::new(0).unwrap();
    sampler.start(Duration::ZERO);
    assert_eq!(sampler.phase(), CenterPhase::Sampling);
    sampler.reject_people_count();
    assert_eq!(sampler.phase(), CenterPhase::Error);
    assert!(sampler.message().contains("exactly one"));
}

#[test]
fn sensing_launch_uses_flags_and_restarts_with_new_limit() {
    use std::{fs, os::unix::fs::symlink};
    let root = std::env::temp_dir().join(format!("sbf-e8-supervisor-{}", std::process::id()));
    fs::create_dir_all(root.join("sensing")).unwrap();
    fs::create_dir_all(root.join("engine/logs")).unwrap();
    let body = root.join("sensing/stub-body.sh");
    fs::write(&body,"printf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args\"\necho 'Opened:'\necho 'fps_a=30 fps_b=30'\nsleep 2\n").unwrap();
    symlink(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/run-mac-stub.sh"
        ),
        root.join("sensing/run-mac.sh"),
    )
    .unwrap();
    let mut supervisor = SensingSupervisor::new(root.clone()).unwrap();
    let single = TrackingSettings::default();
    supervisor
        .start_with_tracking("A", "B", "127.0.0.1:9600", &single)
        .unwrap();
    let start = Instant::now();
    while !root.join("sensing/args").exists() && start.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let args = fs::read_to_string(root.join("sensing/args")).unwrap();
    assert!(args.contains("--people\nsingle\n--max-people\n4\n"));
    let first = supervisor.log_path().unwrap().to_path_buf();
    let mut multi = single.clone();
    multi.mode = TrackingMode::Multi;
    multi.max_people = 2;
    supervisor
        .start_with_tracking("A", "B", "127.0.0.1:9600", &multi)
        .unwrap();
    assert_ne!(first, supervisor.log_path().unwrap());
    let start = Instant::now();
    loop {
        let args = fs::read_to_string(root.join("sensing/args")).unwrap_or_default();
        if args.contains("--people\nmulti\n--max-people\n2\n") {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(5));
    }
    supervisor.stop();
}

#[test]
fn hull_uses_floor_marks_and_has_hint_for_too_few() {
    let bytes=br#"{"marks":[{"x":0,"y":0,"z":0},{"x":2,"y":0,"z":0},{"x":2,"y":0,"z":2},{"x":0,"y":0,"z":2},{"x":1,"y":0,"z":1},{"x":9,"y":1,"z":9}]}"#;
    let hull = floor_hull(bytes, [1.0, 0.0, -1.0], 0.0).unwrap();
    assert_eq!(hull.len(), 4);
    assert!(hull.contains(&[1.0, 0.0, -1.0]));
    let grown = floor_hull(bytes, [0.0; 3], 0.2).unwrap();
    assert!(grown.iter().any(|p| p[0] < 0.0 && p[2] < 0.0));
    assert!(
        floor_hull(
            br#"{"marks":[{"x":0,"y":0,"z":0},{"x":1,"y":0,"z":0}]}"#,
            [0.0; 3],
            0.0
        )
        .unwrap_err()
        .contains("three floor marks")
    );
}

#[test]
fn stable_colors_and_synthetic_paths() {
    assert_eq!(person_color(42), person_color(42));
    assert_ne!(person_color(1), person_color(2));
    assert_ne!(person_color(1), person_color(9));
    let mut engine = Engine::new(Settings::default()).unwrap();
    engine.step_synthetic_count(1.0, 4).unwrap();
    assert_eq!(engine.dancer_positions().len(), 4);
    assert_eq!(engine.influencers().len(), 60);
    let first = engine.dancer_positions().to_vec();
    let mut other = Engine::new(Settings::default()).unwrap();
    other.step_synthetic_count(1.0, 4).unwrap();
    assert_eq!(first, other.dancer_positions());
    assert!(engine.step_synthetic_count(1.0, 5).is_err());
    let (_, away) = sbf_core::pose::synthetic_people(4.91, &Settings::default(), 3).unwrap();
    let (_, back) = sbf_core::pose::synthetic_people(9.82, &Settings::default(), 3).unwrap();
    assert!(away[2].1[2] > 6.0);
    assert!(back[2].1[2] < 6.0);
}

#[test]
fn udp_v1_three_people_reach_engine() {
    let receiver = UdpPoseReceiver::bind("127.0.0.1:0").unwrap();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let people: Vec<_> = (0..3)
        .map(|id| {
            serde_json::json!({"id":id,"joints":[
        {"name":"pelvis","x":id as f32,"y":1.0,"z":0.0,"conf":1.0},
        {"name":"neck","x":id as f32,"y":1.5,"z":0.0,"conf":1.0}]})
        })
        .collect();
    let bytes=serde_json::to_vec(&serde_json::json!({"v":1,"source":"test","frame":1,
        "t_capture_ns":1,"t_send_ns":1,"space":"room","mode":"multi", "detected":3,"outside":0,"people":people})).unwrap();
    socket.send_to(&bytes, receiver.local_addr()).unwrap();
    let start = Instant::now();
    let packet = loop {
        if let Some(p) = receiver.take_latest() {
            break p;
        }
        assert!(start.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut settings = Settings::default();
    settings.room_to_volume_m = Some([1.0, 0.0, 1.0]);
    let mut engine = Engine::new(settings).unwrap();
    engine.step_with_pose(Some(packet)).unwrap();
    assert_eq!(engine.dancer_positions().len(), 3);
    assert_eq!(engine.influencers().len(), 3);
}
