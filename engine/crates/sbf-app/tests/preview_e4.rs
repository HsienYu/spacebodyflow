use sbf_app::calibration::{PreviewPhase, PreviewSession};
use std::{
    fs,
    os::unix::fs::symlink,
    path::PathBuf,
    time::{Duration, Instant},
};

fn fixture(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sbf-e4-preview-{}-{name}", std::process::id()));
    fs::create_dir_all(root.join("sensing")).unwrap();
    fs::create_dir_all(root.join("engine/logs")).unwrap();
    let wrapper = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/run-mac-stub.sh"
    );
    for file in ["run-mac.sh", "camera-capture"] {
        let path = root.join("sensing").join(file);
        if !path.exists() {
            symlink(wrapper, path).unwrap();
        }
    }
    fs::write(
        root.join("sensing/stub-body.sh"),
        r#"
if [ "$1" = --list-cameras ]; then printf 'A\tA\nB\tB\n'; exit 0; fi
dir=$(dirname "$0")
if [ "$2" = B ]; then side=b; else side=a; fi
printf '%s' "$2" > "$dir/$side-selected"
echo $$ > "$dir/$side-parent.pid"
sleep 60 & echo $! > "$dir/$side-child.pid"
printf '\001\000\000\000\001\000\000\000\004\000\000\000\010\020\030\377'
wait
"#,
    )
    .unwrap();
    root
}
fn running(pid: i32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .unwrap();
    out.status.success()
        && !String::from_utf8_lossy(&out.stdout)
            .trim_start()
            .starts_with('Z')
}
fn started(session: &mut PreviewSession, root: &PathBuf) -> [i32; 4] {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        session.poll();
        if root.join("sensing/a-child.pid").exists() && root.join("sensing/b-child.pid").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.phase(), PreviewPhase::Live);
    ["a-parent.pid", "a-child.pid", "b-parent.pid", "b-child.pid"].map(|name| {
        fs::read_to_string(root.join("sensing").join(name))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    })
}

#[test]
fn back_and_drop_kill_both_helpers_and_grandchildren() {
    for drop_instead in [false, true] {
        let root = fixture(if drop_instead { "drop" } else { "back" });
        let mut session = PreviewSession::start(root.clone(), "A", "B").unwrap();
        let pids = started(&mut session, &root);
        assert!(pids.iter().all(|p| running(*p)));
        if drop_instead {
            drop(session);
        } else {
            session.stop();
        }
        let start = Instant::now();
        while pids.iter().any(|p| running(*p)) && start.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(pids.iter().all(|p| !running(*p)));
    }
}

#[test]
fn helper_receives_metacharacter_id_as_one_argument() {
    let root = fixture("hostile");
    let hostile = "A; touch /tmp/sbf-e4-do-not-run";
    let mut session = PreviewSession::start(root.clone(), hostile, "B").unwrap();
    let _ = started(&mut session, &root);
    assert_eq!(
        fs::read_to_string(root.join("sensing/a-selected")).unwrap(),
        hostile
    );
    assert!(!std::path::Path::new("/tmp/sbf-e4-do-not-run").exists());
    session.stop();
}

#[test]
fn missing_helper_prepares_in_background_before_preview_launch() {
    let root = fixture("prepare");
    fs::remove_file(root.join("sensing/camera-capture")).unwrap();
    let body_path = root.join("sensing/stub-body.sh");
    let original = fs::read_to_string(&body_path).unwrap();
    let wrapper = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/run-mac-stub.sh"
    );
    let setup = format!(
        "if [ \"$1\" = --list-cameras ]; then sleep 0.2; ln -s '{wrapper}' \"$(dirname \"$0\")/camera-capture\"; printf 'A\\tA\\nB\\tB\\n'; exit 0; fi\n"
    );
    fs::write(&body_path, format!("{setup}{original}")).unwrap();
    let mut session = PreviewSession::start(root.clone(), "A", "B").unwrap();
    assert_eq!(session.phase(), PreviewPhase::Preparing);
    let pids = started(&mut session, &root);
    assert!(pids.iter().all(|p| running(*p)));
    session.stop();
}

#[test]
fn preview_error_surfaces_helper_stderr() {
    let root = fixture("error");
    fs::write(
        root.join("sensing/stub-body.sh"),
        "echo 'Camera permission denied' >&2\nexit 3\n",
    )
    .unwrap();
    let mut session = PreviewSession::start(root, "A", "B").unwrap();
    let start = Instant::now();
    while session.phase() != PreviewPhase::Error && start.elapsed() < Duration::from_secs(3) {
        session.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        session.message().contains("Camera permission denied"),
        "{}",
        session.message()
    );
}
