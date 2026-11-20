use sbf_app::sensing::{SensingSupervisor, SourcePhase, copy_marks};
use std::{
    fs,
    os::unix::fs::symlink,
    time::{Duration, Instant},
};

fn fixture(script: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "sbf-e3-sensing-{}-{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    fs::create_dir_all(root.join("sensing")).unwrap();
    fs::create_dir_all(root.join("engine/logs")).unwrap();
    let pending = root.join("sensing/stub-body.sh.pending");
    fs::write(&pending, format!("{script}\n")).unwrap();
    fs::rename(pending, root.join("sensing/stub-body.sh")).unwrap();
    let path = root.join("sensing/run-mac.sh");
    if !path.exists() {
        symlink(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/run-mac-stub.sh"
            ),
            &path,
        )
        .unwrap();
    }
    root
}
fn await_phase(s: &mut SensingSupervisor, phase: SourcePhase, timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        s.poll();
        if s.phase() == phase {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("expected {phase:?}, got {:?}: {}", s.phase(), s.message());
}

#[test]
fn slow_prepare_then_live_and_shell_metacharacters_remain_one_argument() {
    let root = fixture(
        "if [ \"$1\" = --list-cameras ]; then printf 'A\\tID-A\\nB\\tID-B\\n'; exit; fi\nprintf '%s\\n' \"$2\" > \"$(dirname \"$0\")/chosen\"\nsleep 1\necho 'Opened: A'\necho 'fps_a=29 fps_b=30 pair_rate=28.5'\nsleep 3",
    );
    let mut s = SensingSupervisor::new(root.clone()).unwrap();
    s.refresh().unwrap();
    let start = Instant::now();
    while s.cameras().len() != 2 && start.elapsed() < Duration::from_secs(3) {
        s.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(s.cameras().len(), 2);
    let hostile = "ID;touch /tmp/sbf-should-not-exist";
    s.start(hostile, "ID-B", "127.0.0.1:9600").unwrap();
    assert_eq!(s.phase(), SourcePhase::Preparing);
    await_phase(&mut s, SourcePhase::Live, Duration::from_secs(4));
    assert_eq!(s.pair_fps(), Some(28.5));
    assert_eq!(
        fs::read_to_string(root.join("sensing/chosen"))
            .unwrap()
            .trim(),
        hostile
    );
    let first_log = s.log_path().unwrap().to_path_buf();
    s.start(hostile, "ID-B", "127.0.0.1:9600").unwrap();
    assert_ne!(s.log_path().unwrap(), first_log);
    s.stop();
}

#[test]
fn failure_and_same_camera_guard() {
    let root = fixture("echo 'source failed' >&2; exit 2");
    let mut s = SensingSupervisor::new(root).unwrap();
    assert!(s.start("same", "same", "127.0.0.1:9600").is_err());
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    await_phase(&mut s, SourcePhase::Error, Duration::from_secs(3));
    assert!(s.log_tail().contains("source failed"));
}

#[test]
fn uncalibrated_source_gives_an_in_app_action() {
    let root = fixture(
        "echo 'no calibration for FaceTime Camera; run with --calibrate first' >&2; exit 2",
    );
    let mut s = SensingSupervisor::new(root).unwrap();
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    await_phase(&mut s, SourcePhase::Error, Duration::from_secs(3));
    assert!(
        s.message()
            .contains("Camera not calibrated: press Calibrate")
    );
    assert!(s.log_tail().contains("no calibration for"));
}

#[test]
fn missing_marks_can_be_copied_once() {
    let root = fixture("echo 'camera A RMS: 1.0'; echo 'camera B RMS: 1.2'; exit 0");
    fs::write(root.join("sensing/marks-example.json"), "{}\n").unwrap();
    let mut s = SensingSupervisor::new(root.clone()).unwrap();
    assert!(s.calibrate("A", "B").unwrap_err().contains("marks-example"));
    copy_marks(&root).unwrap();
    assert!(copy_marks(&root).is_err());
    assert_eq!(
        fs::read_to_string(root.join("sensing/marks.json")).unwrap(),
        "{}\n"
    );
    s.calibrate("A", "B").unwrap();
    await_phase(&mut s, SourcePhase::Stopped, Duration::from_secs(3));
    assert!(s.message().contains("RMS"));
}

fn process_running(pid: i32) -> bool {
    let output = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .unwrap();
    output.status.success()
        && !String::from_utf8_lossy(&output.stdout)
            .trim_start()
            .starts_with('Z')
}

#[test]
fn stop_and_drop_terminate_process_group() {
    for drop_instead in [false, true] {
        let root = fixture(
            "echo $$ > parent.pid\nsleep 60 & echo $! > child.pid\necho 'Opened: stub'\necho 'fps_a=30'\nwait",
        );
        let mut s = SensingSupervisor::new(root.clone()).unwrap();
        s.start("A", "B", "127.0.0.1:9600").unwrap();
        await_phase(&mut s, SourcePhase::Live, Duration::from_secs(3));
        let parent: i32 = fs::read_to_string(root.join("parent.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let child: i32 = fs::read_to_string(root.join("child.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(process_running(parent) && process_running(child));
        if drop_instead {
            drop(s);
        } else {
            s.stop();
        }
        let start = Instant::now();
        while (process_running(parent) || process_running(child))
            && start.elapsed() < Duration::from_secs(4)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!process_running(parent) && !process_running(child));
    }
}

#[test]
fn opened_without_frames_times_out() {
    let root = fixture("echo 'Opened: A'\nsleep 30");
    let mut s = SensingSupervisor::new(root).unwrap();
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    await_phase(&mut s, SourcePhase::Error, Duration::from_secs(23));
    assert!(s.message().contains("20 seconds"));
}

#[test]
fn rapid_restart_never_overwrites_a_source_log() {
    let root = fixture("sleep 30");
    let mut s = SensingSupervisor::new(root).unwrap();
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    let first_log = s.log_path().unwrap().to_path_buf();
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    assert_ne!(s.log_path().unwrap(), first_log);
    s.stop();
}

#[test]
fn drop_waits_for_forced_cleanup_of_term_ignoring_child() {
    let root = fixture(
        "trap '' TERM\necho $$ > parent.pid\nsleep 60 & echo $! > child.pid\necho 'Opened: A'\necho 'fps_a=30'\nwait",
    );
    let mut s = SensingSupervisor::new(root.clone()).unwrap();
    s.start("A", "B", "127.0.0.1:9600").unwrap();
    await_phase(&mut s, SourcePhase::Live, Duration::from_secs(3));
    let parent: i32 = fs::read_to_string(root.join("parent.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let child: i32 = fs::read_to_string(root.join("child.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    s.stop();
    drop(s);
    assert!(!process_running(parent));
    assert!(!process_running(child));
}

#[test]
fn drop_terminates_slow_camera_listing() {
    let root = fixture(
        "if [ \"$1\" = --list-cameras ]; then dir=$(dirname \"$0\"); echo $$ > \"$dir/list.pid\"; sleep 60 & echo $! > \"$dir/list-child.pid\"; wait; fi",
    );
    let mut s = SensingSupervisor::new(root.clone()).unwrap();
    s.refresh().unwrap();
    let start = Instant::now();
    while !root.join("sensing/list-child.pid").exists() && start.elapsed() < Duration::from_secs(3)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let parent: i32 = fs::read_to_string(root.join("sensing/list.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let child: i32 = fs::read_to_string(root.join("sensing/list-child.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    drop(s);
    assert!(!process_running(parent));
    assert!(!process_running(child));
}
