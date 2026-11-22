use crate::{CameraEntry, multi::TrackingSettings, parse_camera_list};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourcePhase {
    Stopped,
    Preparing,
    Live,
    Error,
    Calibrating,
}

pub fn locate_root() -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os("SBF_ROOT") {
        return validate_root(PathBuf::from(root));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    for ancestor in exe.ancestors() {
        if ancestor.join("sensing/run-mac.sh").exists() {
            return validate_root(ancestor.to_path_buf());
        }
    }
    Err("Cannot find sensing/run-mac.sh; set SBF_ROOT to the repository root".into())
}
fn validate_root(root: PathBuf) -> Result<PathBuf, String> {
    if root.join("sensing/run-mac.sh").is_file() {
        Ok(root)
    } else {
        Err(format!(
            "Missing {}",
            root.join("sensing/run-mac.sh").display()
        ))
    }
}
pub fn copy_marks(root: &Path) -> Result<(), String> {
    let src = root.join("sensing/marks-example.json");
    let dest = root.join("sensing/marks.json");
    let bytes = fs::read(&src).map_err(|e| format!("Read {}: {e}", src.display()))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .map_err(|e| {
            format!(
                "Create {}: {e}; existing marks are never overwritten",
                dest.display()
            )
        })?;
    use std::io::Write;
    out.write_all(&bytes)
        .map_err(|e| format!("Write {}: {e}", dest.display()))
}

pub struct SensingSupervisor {
    root: PathBuf,
    log_dir: PathBuf,
    phase: SourcePhase,
    message: String,
    log_path: Option<PathBuf>,
    child: Option<Child>,
    cameras: Vec<CameraEntry>,
    malformed: usize,
    list_rx: Option<Receiver<Result<(Vec<CameraEntry>, usize), String>>>,
    list_group: Option<i32>,
    list_thread: Option<std::thread::JoinHandle<()>>,
    opened_at: Option<Instant>,
    started_at: Option<Instant>,
    calibration: bool,
    pair_fps: Option<f32>,
    warning: Option<String>,
    cleanup: Vec<std::thread::JoinHandle<()>>,
}
impl SensingSupervisor {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        let log_dir = root.join("engine/logs");
        Self::with_log_dir(root, log_dir)
    }
    pub fn with_log_dir(root: PathBuf, log_dir: PathBuf) -> Result<Self, String> {
        Ok(Self {
            root: validate_root(root)?,
            log_dir,
            phase: SourcePhase::Stopped,
            message: "stopped".into(),
            log_path: None,
            child: None,
            cameras: Vec::new(),
            malformed: 0,
            list_rx: None,
            list_group: None,
            list_thread: None,
            opened_at: None,
            started_at: None,
            calibration: false,
            pair_fps: None,
            warning: None,
            cleanup: Vec::new(),
        })
    }
    pub fn phase(&self) -> SourcePhase {
        self.phase
    }
    pub fn set_log_dir(&mut self, log_dir: PathBuf) {
        self.stop();
        self.log_dir = log_dir;
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn cameras(&self) -> &[CameraEntry] {
        &self.cameras
    }
    pub fn malformed(&self) -> usize {
        self.malformed
    }
    pub fn pair_fps(&self) -> Option<f32> {
        self.pair_fps
    }
    /// Why nobody is tracked right now, from the sensing log (see `tracking_warning`).
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }
    pub fn log_path(&self) -> Option<&Path> {
        self.log_path.as_deref()
    }
    pub fn log_tail(&self) -> String {
        let Some(path) = &self.log_path else {
            return String::new();
        };
        let Ok(mut f) = File::open(path) else {
            return String::new();
        };
        let Ok(len) = f.metadata().map(|m| m.len()) else {
            return String::new();
        };
        if f.seek(SeekFrom::Start(len.saturating_sub(4096))).is_err() {
            return String::new();
        }
        let mut bytes = Vec::new();
        let _ = f.read_to_end(&mut bytes);
        let text = String::from_utf8_lossy(&bytes);
        text.lines()
            .rev()
            .take(16)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        self.stop_list();
        let path = self.root.join("sensing/run-mac.sh");
        if !path.is_file() {
            return Err(format!("Missing {}", path.display()));
        }
        let (tx, rx) = mpsc::channel();
        let mut cmd = Command::new(path);
        cmd.arg("--list-cameras")
            .current_dir(&self.root)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let child = cmd.spawn().map_err(|e| e.to_string())?;
        if self.child.is_none() {
            self.phase = SourcePhase::Preparing;
        }
        self.message = "preparing camera list".into();
        self.list_rx = Some(rx);
        self.list_group = Some(child.id() as i32);
        self.list_thread = Some(std::thread::spawn(move || {
            let result = child
                .wait_with_output()
                .map_err(|e| e.to_string())
                .and_then(|out| {
                    if !out.status.success() {
                        Err(String::from_utf8_lossy(&out.stderr).to_string())
                    } else {
                        Ok(parse_camera_list(&String::from_utf8_lossy(&out.stdout)))
                    }
                });
            let _ = tx.send(result);
        }));
        Ok(())
    }
    fn launch(&mut self, args: &[&str], calibration: bool) -> Result<(), String> {
        self.stop();
        fs::create_dir_all(&self.log_dir).map_err(|e| e.to_string())?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let log_path = self.log_dir.join(format!("sensing-{stamp}Z.log"));
        let log = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&log_path)
            .map_err(|e| e.to_string())?;
        let stderr = log.try_clone().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(self.root.join("sensing/run-mac.sh"));
        cmd.args(args)
            .current_dir(&self.root)
            .env("PYTHONUNBUFFERED", "1")
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr));
        cmd.process_group(0);
        let child = cmd.spawn().map_err(|e| e.to_string())?;
        self.child = Some(child);
        self.log_path = Some(log_path);
        self.opened_at = None;
        self.started_at = Some(Instant::now());
        self.calibration = calibration;
        self.pair_fps = None;
        self.phase = if calibration {
            SourcePhase::Calibrating
        } else {
            SourcePhase::Preparing
        };
        self.message = if calibration {
            "calibrating"
        } else {
            "preparing cameras"
        }
        .into();
        Ok(())
    }
    pub fn start(&mut self, a: &str, b: &str, target: &str) -> Result<(), String> {
        self.start_with_tracking(a, b, target, &TrackingSettings::default())
    }
    pub fn start_with_tracking(
        &mut self,
        a: &str,
        b: &str,
        target: &str,
        tracking: &TrackingSettings,
    ) -> Result<(), String> {
        if a.is_empty() {
            return Err("Select camera A (camera B is optional)".into());
        }
        if a == b {
            return Err("Camera A and B must be different".into());
        }
        let args = tracking.args()?;
        // Without camera B sensing runs one camera (depth from the floor).
        let mut all = vec!["--cam-a", a];
        if !b.is_empty() {
            all.extend(["--cam-b", b]);
        }
        all.extend(["--target", target]);
        all.extend(args.iter().map(String::as_str));
        self.launch(&all, false)
    }
    pub fn calibrate(&mut self, a: &str, b: &str) -> Result<(), String> {
        if a.is_empty() || b.is_empty() || a == b {
            return Err("Select two different cameras".into());
        }
        let marks = self.root.join("sensing/marks.json");
        if !marks.is_file() {
            return Err("Copy sensing/marks-example.json to sensing/marks.json, then edit the measured floor marks".into());
        }
        self.launch(
            &[
                "--cam-a",
                a,
                "--cam-b",
                b,
                "--marks",
                "sensing/marks.json",
                "--calibrate",
            ],
            true,
        )
    }
    pub fn poll(&mut self) {
        if let Some(rx) = &self.list_rx {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok((cameras, malformed)) => {
                        self.cameras = cameras;
                        self.malformed = malformed;
                        self.message = format!(
                            "{} cameras ({} malformed rows)",
                            self.cameras.len(),
                            malformed
                        );
                        if self.child.is_none() {
                            self.phase = SourcePhase::Stopped;
                        }
                    }
                    Err(e) => {
                        if self.child.is_none() && self.phase != SourcePhase::Error {
                            self.phase = SourcePhase::Error;
                            self.message = format!("Camera list failed: {e}");
                        }
                    }
                }
                self.list_rx = None;
                if let Some(group) = self.list_group.take() {
                    self.signal_group(group);
                }
                if let Some(handle) = self.list_thread.take() {
                    let _ = handle.join();
                }
            }
        }
        let Some(child) = &mut self.child else {
            return;
        };
        let status = child.try_wait();
        let tail = self.log_tail();
        self.warning = if self.calibration {
            None
        } else {
            tracking_warning(&tail)
        };
        for token in tail.split_whitespace().rev() {
            if let Some(v) = token.strip_prefix("pair_rate=") {
                if let Ok(fps) = v.parse::<f32>() {
                    self.pair_fps = Some(fps);
                    break;
                }
            }
        }
        if self.calibration {
            if let Ok(Some(exit)) = status {
                self.phase = if exit.success() {
                    SourcePhase::Stopped
                } else {
                    SourcePhase::Error
                };
                self.message = format!("Calibration finished: {exit}; {tail}");
                self.stop_process();
            }
            return;
        }
        if self.phase == SourcePhase::Preparing {
            if tail.contains("Opened:") && self.opened_at.is_none() {
                self.opened_at = Some(Instant::now());
                self.message = "camera opened; waiting for frames".into();
            }
            if tail.contains("fps_a=") {
                self.phase = SourcePhase::Live;
                self.message = "live".into();
            } else if self
                .opened_at
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(20))
            {
                self.phase = SourcePhase::Error;
                self.message = format!("No fps_a= within 20 seconds of Opened:; {tail}");
                self.stop_process();
            } else if self.opened_at.is_none() {
                self.message = format!(
                    "preparing cameras ({} s)",
                    self.started_at.unwrap().elapsed().as_secs() / 10 * 10
                );
            }
        }
        if let Ok(Some(exit)) = status {
            if self.phase != SourcePhase::Error {
                self.phase = SourcePhase::Error;
                self.message = if tail.contains("no calibration for") {
                    "Camera not calibrated: press Calibrate".into()
                } else {
                    format!("Sensing exited {exit}; {tail}")
                };
            }
            self.stop_process();
        } else if let Err(e) = status {
            self.phase = SourcePhase::Error;
            self.message = e.to_string();
            self.stop_process();
        }
    }
    fn stop_process(&mut self) {
        if let Some(mut child) = self.child.take() {
            let group = child.id() as i32;
            unsafe {
                libc::kill(-group, libc::SIGTERM);
            }
            self.cleanup.push(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                unsafe {
                    libc::kill(-group, libc::SIGKILL);
                }
                let _ = child.wait();
            }));
        }
    }
    fn signal_group(&mut self, group: i32) {
        unsafe {
            libc::kill(-group, libc::SIGTERM);
        }
        self.cleanup.push(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }));
    }
    fn stop_list(&mut self) {
        if let Some(group) = self.list_group.take() {
            self.signal_group(group);
        }
        if let Some(handle) = self.list_thread.take() {
            let _ = handle.join();
        }
        self.list_rx = None;
    }
    pub fn stop(&mut self) {
        self.stop_list();
        self.stop_process();
        self.phase = SourcePhase::Stopped;
        self.message = "stopped".into();
        self.pair_fps = None;
    }
}
impl Drop for SensingSupervisor {
    fn drop(&mut self) {
        self.stop_list();
        self.stop_process();
        for handle in self.cleanup.drain(..) {
            let _ = handle.join();
        }
    }
}
/// Why nobody is tracked, from the newest sensing log line, or None when tracking looks fine.
pub fn tracking_warning(tail: &str) -> Option<String> {
    let line = tail.lines().rev().find(|l| l.contains("fps_a="))?;
    let field = |key: &str| -> Option<f32> {
        line.split_whitespace()
            .find_map(|t| t.strip_prefix(key)?.strip_prefix('='))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
    };
    let people = field("people")?;
    if people > 0.0 {
        return None;
    }
    let refused = field("refused_pairs").unwrap_or(0.0);
    let outside = field("outside").unwrap_or(0.0);
    if refused >= 3.0 {
        return Some(format!(
            "Nobody tracked: both cameras see people, but every A/B pairing is refused \
             ({refused:.0} in the last second). The calibration does not match the cameras: \
             recalibrate until both RMS are at most 5 px."
        ));
    }
    if outside > 0.0 {
        return Some(
            "Nobody tracked: people are seen outside the taped area. Step inside the marks.".into(),
        );
    }
    None
}
