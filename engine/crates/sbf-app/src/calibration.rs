use crate::sensing::{SensingSupervisor, SourcePhase};
use serde::{Deserialize, Serialize};
use std::os::unix::process::CommandExt;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TrySendError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn apply_preview_zoom(ctx: &egui::Context, hovered: bool, current: f32) -> f32 {
    if !hovered {
        return current;
    }
    let (shift, point, line, smooth, pinch) = ctx.input(|i| {
        let mut point = false;
        let mut line = 0.0;
        for event in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = event {
                match unit {
                    egui::MouseWheelUnit::Line => line += delta.y,
                    egui::MouseWheelUnit::Point => point = true,
                    egui::MouseWheelUnit::Page => {}
                }
            }
        }
        (
            i.modifiers.shift,
            point,
            line,
            i.smooth_scroll_delta().y,
            i.zoom_delta(),
        )
    });
    let mut next = current;
    if line != 0.0 {
        next *= (line * 0.1).exp();
    }
    if shift && point && smooth != 0.0 {
        next *= (smooth * 0.005).exp();
    }
    if shift && pinch.is_finite() {
        next *= pinch;
    }
    next.clamp(1.0, 8.0)
}

pub fn read_frame(reader: &mut impl Read) -> Result<Frame, String> {
    let mut header = [0u8; 12];
    reader
        .read_exact(&mut header)
        .map_err(|e| format!("truncated frame header: {e}"))?;
    let width = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let height = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let stride = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let body_len = usize::try_from(stride)
        .unwrap_or(usize::MAX)
        .saturating_mul(height as usize);
    if width == 0
        || height == 0
        || width > 4096
        || height > 2160
        || stride < width * 4
        || stride > width * 4 + 65_536
        || body_len > 64 * 1024 * 1024
    {
        return Err("invalid or absurd frame size".into());
    }
    let mut bgra = vec![0u8; body_len];
    reader
        .read_exact(&mut bgra)
        .map_err(|e| format!("short frame body: {e}"))?;
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for row in bgra.chunks_exact(stride as usize) {
        for pixel in row[..width as usize * 4].chunks_exact(4) {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    Ok(Frame {
        width,
        height,
        rgba,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Mark {
    x: f32,
    y: f32,
    z: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct MarksFile {
    marks: Vec<Mark>,
}
#[derive(Clone, Debug)]
pub struct MarksTable {
    marks: Vec<[f32; 3]>,
}
impl MarksTable {
    pub fn new(marks: Vec<[f32; 3]>) -> Result<Self, String> {
        let table = Self { marks };
        table.validate()?;
        Ok(table)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let file: MarksFile =
            serde_json::from_str(&text).map_err(|e| format!("Malformed marks file: {e}"))?;
        Self::new(file.marks.into_iter().map(|p| [p.x, p.y, p.z]).collect())
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let file = MarksFile {
            marks: self
                .marks
                .iter()
                .map(|p| Mark {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                })
                .collect(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        let pending = path.with_extension("json.pending");
        fs::write(&pending, format!("{text}\n")).map_err(|e| e.to_string())?;
        fs::rename(pending, path).map_err(|e| e.to_string())
    }
    /// Eight floor marks on the volume's footprint: corners 0 to 3 (mark 0 at the volume
    /// origin), then the edge midpoints 4 to 7, in the order of the example marks file.
    pub fn from_volume(size: [f32; 3]) -> Result<Self, String> {
        let (x, z) = (size[0], size[2]);
        if !(x.is_finite() && z.is_finite()) || x <= 0.0 || z <= 0.0 || x > 1000.0 || z > 1000.0 {
            return Err(format!("Volume floor {x} x {z} m cannot give marks"));
        }
        Self::new(vec![
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, 0.0, z],
            [0.0, 0.0, z],
            [x / 2.0, 0.0, 0.0],
            [x, 0.0, z / 2.0],
            [x / 2.0, 0.0, z],
            [0.0, 0.0, z / 2.0],
        ])
    }
    pub fn marks(&self) -> &[[f32; 3]] {
        &self.marks
    }
    pub fn add(&mut self, p: [f32; 3]) {
        self.marks.push(p);
    }
    pub fn set(&mut self, i: usize, p: [f32; 3]) -> Result<(), String> {
        *self.marks.get_mut(i).ok_or("mark index out of range")? = p;
        Ok(())
    }
    pub fn delete(&mut self, i: usize) -> Result<(), String> {
        if i >= self.marks.len() {
            return Err("mark index out of range".into());
        }
        self.marks.remove(i);
        Ok(())
    }
    pub fn move_mark(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.marks.len() || to >= self.marks.len() {
            return Err("mark index out of range".into());
        }
        let p = self.marks.remove(from);
        self.marks.insert(to, p);
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.marks.len() < 4 {
            return Err("at least 4 floor marks are required".into());
        }
        if self.marks.iter().flatten().any(|v| !v.is_finite()) {
            return Err("marks must be finite".into());
        }
        if self.marks.iter().flatten().any(|v| v.abs() > 1000.0) {
            return Err("mark coordinate exceeds 1000 m".into());
        }
        if self.marks[0].iter().any(|v| v.abs() > 1e-6) {
            return Err("mark 0 must be the room origin".into());
        }
        for (i, a) in self.marks.iter().enumerate() {
            if self.marks[i + 1..].contains(a) {
                return Err("duplicate marks".into());
            }
        }
        let floor: Vec<_> = self.marks.iter().filter(|p| p[1].abs() < 1e-6).collect();
        if floor.len() < 4 {
            return Err("at least 4 floor marks are required".into());
        }
        let a = floor[0];
        let spans_area = floor.iter().skip(1).any(|b| {
            floor.iter().skip(1).any(|c| {
                ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs() > 1e-5
            })
        });
        if !spans_area {
            return Err("collinear floor marks".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Pending,
    Hidden,
    Point([f32; 2]),
}
pub struct ClickSession {
    pub marks: MarksTable,
    /// 1 (camera A only) or 2.
    cameras: usize,
    clicks: [Vec<Click>; 2],
    history: [Vec<Vec<Click>>; 2],
}
impl ClickSession {
    pub fn with_cameras(marks: MarksTable, cameras: usize) -> Self {
        let mut s = Self::new(marks);
        s.cameras = cameras.clamp(1, 2);
        s
    }
    pub fn cameras(&self) -> usize {
        self.cameras
    }
    pub fn new(marks: MarksTable) -> Self {
        let pending = vec![Click::Pending; marks.marks.len()];
        Self {
            marks,
            cameras: 2,
            clicks: [pending.clone(), pending],
            history: [Vec::new(), Vec::new()],
        }
    }
    pub fn states(&self, side: usize) -> &[Click] {
        self.clicks.get(side).map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn next_index(&self, side: usize) -> Option<usize> {
        self.states(side).iter().position(|c| *c == Click::Pending)
    }
    pub fn point(&self, side: usize, i: usize) -> Option<[f32; 2]> {
        match self.states(side).get(i) {
            Some(Click::Point(p)) => Some(*p),
            _ => None,
        }
    }
    fn change(&mut self, side: usize, i: usize, click: Click) -> Result<(), String> {
        let current = self.clicks.get(side).ok_or("invalid camera side")?;
        if i >= current.len() {
            return Err("mark index out of range".into());
        }
        self.history[side].push(current.clone());
        self.clicks[side][i] = click;
        Ok(())
    }
    pub fn click(&mut self, side: usize, p: [f32; 2]) -> Result<(), String> {
        if !p.iter().all(|v| v.is_finite()) {
            return Err("click must be finite".into());
        }
        let i = self.next_index(side).ok_or("all marks clicked")?;
        self.change(side, i, Click::Point(p))
    }
    pub fn adjust(&mut self, side: usize, i: usize, p: [f32; 2]) -> Result<(), String> {
        if self.point(side, i).is_none() {
            return Err("mark has no point to drag".into());
        }
        if !p.iter().all(|v| v.is_finite()) {
            return Err("click must be finite".into());
        }
        self.change(side, i, Click::Point(p))
    }
    pub fn mark_hidden(&mut self, side: usize, i: usize) -> Result<(), String> {
        if i == 0 {
            return Err("mark 0 must be visible".into());
        }
        let states = self.clicks.get(side).ok_or("invalid camera side")?;
        if i >= states.len() {
            return Err("mark index out of range".into());
        }
        let remaining = self
            .marks
            .marks
            .iter()
            .enumerate()
            .filter(|(n, p)| p[1].abs() < 1e-6 && (*n == i || states[*n] != Click::Hidden))
            .count();
        if self.marks.marks[i][1].abs() < 1e-6 && remaining <= 4 {
            return Err("at least 4 floor marks must remain visible".into());
        }
        self.change(side, i, Click::Hidden)
    }
    pub fn undo(&mut self, side: usize) {
        if let Some(history) = self.history.get_mut(side) {
            if let Some(before) = history.pop() {
                self.clicks[side] = before;
            }
        }
    }
    pub fn clear(&mut self, side: usize) {
        if let Some(states) = self.clicks.get_mut(side) {
            states.fill(Click::Pending);
            self.history[side].clear();
        }
    }
    /// Each view has mark 0 and at least 4 clicked marks. Marks not clicked yet are skipped
    /// (sent to sensing as null, like hidden ones); more clicked marks give better accuracy.
    pub fn ready(&self) -> bool {
        (0..self.cameras).all(|side| self.side_ready(side))
    }
    fn side_ready(&self, side: usize) -> bool {
        self.point(side, 0).is_some()
            && self
                .states(side)
                .iter()
                .filter(|c| matches!(c, Click::Point(_)))
                .count()
                >= 4
    }
    pub fn json<'a>(
        &self,
        cameras: impl AsRef<[(&'a str, &'a str, [u32; 2])]>,
    ) -> Result<String, String> {
        let cameras = cameras.as_ref();
        if cameras.len() != self.cameras {
            return Err(format!(
                "expected {} camera(s) for the clicks",
                self.cameras
            ));
        }
        if !self.ready() {
            return Err("click both camera views before calibration".into());
        }
        let cameras: Vec<_> = cameras.iter().enumerate().map(|(side,(id,name,size))| serde_json::json!({"uniqueID":id,"name":name,"image_size":size,"clicks":self.clicks[side].iter().map(|c| match c { Click::Point(p)=>Some(*p), _=>None }).collect::<Vec<_>>()})).collect();
        serde_json::to_string_pretty(&serde_json::json!({"cameras":cameras}))
            .map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct CalibrationResult {
    pub camera_id: String,
    pub camera_name: String,
    pub rms_px: f32,
    pub worst_mark: usize,
    pub reprojection_errors_px: Vec<f32>,
    pub reprojected_points_px: Vec<[f32; 2]>,
    pub mark_indices: Vec<usize>,
    pub fov_used_degrees: f32,
}
impl CalibrationResult {
    pub fn rms_color(&self) -> egui::Color32 {
        if self.rms_px < 3.0 {
            egui::Color32::GREEN
        } else if self.rms_px <= 5.0 {
            egui::Color32::YELLOW
        } else {
            egui::Color32::RED
        }
    }
}
pub fn parse_results<'a>(
    exit: i32,
    stdout: &str,
    stderr: &str,
    selected: impl AsRef<[&'a str]>,
) -> Result<Vec<CalibrationResult>, String> {
    let selected = selected.as_ref();
    if exit != 0 {
        return Err(format!("Calibration exited {exit}: {stderr}"));
    }
    let mut results = Vec::new();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let result: CalibrationResult = serde_json::from_str(line)
            .map_err(|e| format!("Invalid calibration JSON line: {e}"))?;
        if !selected.contains(&result.camera_id.as_str()) {
            return Err("calibration result camera is not selected".into());
        }
        if !result.rms_px.is_finite()
            || !result.fov_used_degrees.is_finite()
            || result.reprojection_errors_px.iter().any(|v| !v.is_finite())
            || result
                .reprojected_points_px
                .iter()
                .flatten()
                .any(|v| !v.is_finite())
        {
            return Err("non-finite calibration result".into());
        }
        if result.mark_indices.len() != result.reprojection_errors_px.len()
            || result.mark_indices.len() != result.reprojected_points_px.len()
            || !result.mark_indices.contains(&result.worst_mark)
        {
            return Err("inconsistent calibration result marks".into());
        }
        results.push(result);
    }
    let distinct = results.len() < 2 || results[0].camera_id != results[1].camera_id;
    if selected.is_empty() || selected.len() > 2 || results.len() != selected.len() || !distinct {
        return Err("expected one calibration JSON line per selected camera".into());
    }
    Ok(results)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewPhase {
    Preparing,
    Live,
    Error,
    Stopped,
}

pub struct PreviewSession {
    root: PathBuf,
    log_dir: PathBuf,
    ids: [String; 2],
    cameras: usize,
    phase: PreviewPhase,
    message: String,
    preparer: Option<SensingSupervisor>,
    children: Vec<Child>,
    logs: Vec<PathBuf>,
    readers: Vec<std::thread::JoinHandle<()>>,
    receivers: [Option<Receiver<Result<Frame, String>>>; 2],
    latest: [Option<Frame>; 2],
    cleanup: Vec<std::thread::JoinHandle<()>>,
}
impl PreviewSession {
    pub fn start(root: PathBuf, a: &str, b: &str) -> Result<Self, String> {
        let log_dir = root.join("engine/logs");
        Self::start_with_logs(root, log_dir, a, b)
    }
    pub fn start_with_logs(
        root: PathBuf,
        log_dir: PathBuf,
        a: &str,
        b: &str,
    ) -> Result<Self, String> {
        // An empty `b` previews camera A only (one-camera mode).
        if a.is_empty() || a == b {
            return Err("Select camera A, and a different camera B or None".into());
        }
        let mut session = Self {
            root,
            log_dir,
            ids: [a.into(), b.into()],
            cameras: if b.is_empty() { 1 } else { 2 },
            phase: PreviewPhase::Preparing,
            message: "Preparing camera previews".into(),
            preparer: None,
            children: Vec::new(),
            logs: Vec::new(),
            readers: Vec::new(),
            receivers: [None, None],
            latest: [None, None],
            cleanup: Vec::new(),
        };
        if session.root.join("sensing/camera-capture").is_file() {
            session.launch()?;
        } else {
            let mut preparer =
                SensingSupervisor::with_log_dir(session.root.clone(), session.log_dir.clone())?;
            preparer.refresh()?;
            session.preparer = Some(preparer);
        }
        Ok(session)
    }
    pub fn phase(&self) -> PreviewPhase {
        self.phase
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn take_frame(&mut self, side: usize) -> Option<Frame> {
        self.latest.get_mut(side).and_then(Option::take)
    }
    fn launch(&mut self) -> Result<(), String> {
        let path = self.root.join("sensing/camera-capture");
        if !path.is_file() {
            return Err(format!("Missing {}", path.display()));
        }
        fs::create_dir_all(&self.log_dir).map_err(|e| e.to_string())?;
        for side in 0..self.cameras {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let log = self
                .log_dir
                .join(format!("calibration-preview-{stamp}-{side}.log"));
            let stderr = fs::File::create(&log).map_err(|e| e.to_string())?;
            let mut child = Command::new(&path)
                .arg("--id")
                .arg(&self.ids[side])
                .current_dir(&self.root)
                .stdout(Stdio::piped())
                .stderr(Stdio::from(stderr))
                .process_group(0)
                .spawn()
                .map_err(|e| e.to_string())?;
            let mut stdout = child.stdout.take().ok_or("camera stdout unavailable")?;
            let (tx, rx) = mpsc::sync_channel(1);
            let handle = std::thread::spawn(move || {
                loop {
                    let frame = read_frame(&mut stdout);
                    match frame {
                        Ok(frame) => {
                            if let Err(TrySendError::Disconnected(_)) = tx.try_send(Ok(frame)) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        Err(error) => {
                            let _ = tx.try_send(Err(error));
                            break;
                        }
                    }
                }
            });
            self.children.push(child);
            self.logs.push(log);
            self.readers.push(handle);
            self.receivers[side] = Some(rx);
        }
        self.phase = PreviewPhase::Preparing;
        self.message = "Waiting for camera frames".into();
        Ok(())
    }
    pub fn poll(&mut self) {
        if self.preparer.is_some() {
            let preparer = self.preparer.as_mut().unwrap();
            preparer.poll();
            match preparer.phase() {
                SourcePhase::Error => {
                    self.phase = PreviewPhase::Error;
                    self.message = preparer.message().into();
                    self.preparer = None;
                    return;
                }
                SourcePhase::Stopped => {
                    self.preparer = None;
                    if let Err(e) = self.launch() {
                        self.phase = PreviewPhase::Error;
                        self.message = e;
                    }
                }
                _ => {
                    self.message = preparer.message().into();
                    return;
                }
            }
        }
        if matches!(self.phase, PreviewPhase::Error | PreviewPhase::Stopped) {
            return;
        }
        for side in 0..2 {
            if let Some(rx) = &self.receivers[side] {
                while let Ok(frame) = rx.try_recv() {
                    match frame {
                        Ok(frame) => self.latest[side] = Some(frame),
                        Err(e) => {
                            self.phase = PreviewPhase::Error;
                            self.message = format!(
                                "Camera {}: {e}; {}",
                                side + 1,
                                preview_log_tail(&self.logs[side])
                            );
                        }
                    }
                }
            }
        }
        if self.phase == PreviewPhase::Error {
            return;
        }
        if self.latest[..self.cameras].iter().all(Option::is_some) {
            self.phase = PreviewPhase::Live;
            self.message = "Camera previews live".into();
        }
        for (side, child) in self.children.iter_mut().enumerate() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.phase = PreviewPhase::Error;
                self.message = format!(
                    "Camera {} exited {exit}; {}",
                    side + 1,
                    preview_log_tail(&self.logs[side])
                );
            }
        }
    }
    pub fn stop(&mut self) {
        self.preparer = None;
        for mut child in self.children.drain(..) {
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
        self.phase = PreviewPhase::Stopped;
        self.message = "Camera previews stopped".into();
    }
}
fn preview_log_tail(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n")
}
impl Drop for PreviewSession {
    fn drop(&mut self) {
        self.stop();
        for handle in self.cleanup.drain(..) {
            let _ = handle.join();
        }
        for handle in self.readers.drain(..) {
            let _ = handle.join();
        }
    }
}
impl ClickSession {
    fn describe_mark(&self, i: usize) -> String {
        let p = self.marks.marks()[i];
        format!("mark {i} (x {:.2}, y {:.2}, z {:.2})", p[0], p[1], p[2])
    }
    /// What the user should do next on the calibration screen, in one sentence or two.
    pub fn next_step(&self, preview_live: bool) -> String {
        if let Err(e) = self.marks.validate() {
            return format!("Fix the marks table first: {e}");
        }
        if !preview_live {
            return "Wait until the camera previews show live video.".into();
        }
        const NAMES: [&str; 2] = ["A", "B"];
        for side in 0..self.cameras {
            if self.side_ready(side) {
                continue;
            }
            let cam = NAMES[side];
            let Some(i) = self.next_index(side) else {
                return format!(
                    "Camera {cam}: too many marks hidden. Undo or Clear, then click mark 0 and at least 3 more."
                );
            };
            let mut g = format!(
                "Camera {cam}: click {} in the {cam} preview (mark 0 and at least 4 marks per camera).",
                self.describe_mark(i)
            );
            let y = self.marks.marks()[i][1];
            if y.abs() > 1e-6 {
                g.push_str(&format!(
                    " Mark {i} is {y:.2} m above the floor: hold an object at that height, or press Hide {cam} or Delete."
                ));
            } else if i > 0 {
                g.push_str(&format!(
                    " Not visible from this camera: press Hide {cam} on row {i}."
                ));
            }
            return g;
        }
        let mut skipped: Vec<usize> = (0..self.marks.marks().len())
            .filter(|&i| {
                (0..self.cameras).any(|side| self.states(side).get(i) == Some(&Click::Pending))
            })
            .collect();
        skipped.dedup();
        if skipped.is_empty() {
            return "All marks set: press Calibrate.".into();
        }
        let list = skipped
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let mut g = format!(
            "Ready: press Calibrate. Marks {list} are not clicked and will be skipped; click them first for better accuracy."
        );
        for &i in &skipped {
            let y = self.marks.marks()[i][1];
            if y.abs() > 1e-6 {
                g.push_str(&format!(
                    " Note: mark {i} is {y:.2} m above the floor, so it needs an object at that height."
                ));
            }
        }
        g
    }
    pub fn can_calibrate(&self, preview_live: bool) -> bool {
        preview_live && self.marks.validate().is_ok() && self.ready()
    }
}
/// Pass or fail for a solved calibration, with what to do next. At most 5 px per camera is
/// usable, under 3 px is good; above that the stereo matcher refuses most pairings.
pub fn calibration_verdict(results: &[CalibrationResult], tolerance_px: f32) -> (bool, String) {
    let tolerance = if tolerance_px.is_finite() {
        tolerance_px.max(1.0)
    } else {
        5.0
    };
    let side = |i: usize| if i == 0 { "A" } else { "B" };
    let list = results
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "Camera {} ({}) RMS {:.1} px",
                side(i),
                r.camera_name,
                r.rms_px
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    if results.is_empty() || results.len() > 2 {
        return (
            false,
            format!(
                "Calibration failed: expected 1 or 2 cameras, got {}",
                results.len()
            ),
        );
    }
    let failed: Vec<&CalibrationResult> = results
        .iter()
        .filter(|r| !(r.rms_px.is_finite() && r.rms_px <= tolerance))
        .collect();
    if !failed.is_empty() {
        let worst = failed
            .iter()
            .map(|r| r.worst_mark.to_string())
            .collect::<Vec<_>>()
            .join(" and ");
        return (
            false,
            format!(
                "Calibration failed: {list}. Each camera must be at most {tolerance:.0} px (under 3 px is good); \
                 with this calibration tracking refuses people. Likely causes: wide-angle lens \
                 distortion (do the lens step), the marks table not matching the tape, or a \
                 misclicked or swapped mark (largest error at mark {worst}). Adjust the points or \
                 the table and press Calibrate again, or raise the tolerance for a quick test."
            ),
        );
    }
    if results.iter().all(|r| r.rms_px < 3.0) {
        (true, format!("Calibration good: {list}."))
    } else if results.iter().any(|r| r.rms_px > 5.0) {
        (
            true,
            format!(
                "Calibration passes the test tolerance {tolerance:.0} px: {list}. Accuracy is reduced \
                 (positions can be off by tens of centimetres); for real use get each camera to at most 5 px."
            ),
        )
    } else {
        (
            true,
            format!("Calibration usable: {list}. Under 3 px is good; adjust points to improve."),
        )
    }
}

/// Clicks from a `calibration-clicks-*.json` written by an earlier Calibrate, mapped to the
/// selected cameras by uniqueID. Unclicked or hidden marks come back as pending.
pub fn restore_clicks<'a>(
    marks: &MarksTable,
    json: &str,
    ids: impl AsRef<[&'a str]>,
) -> Result<(ClickSession, [[u32; 2]; 2]), String> {
    let ids = ids.as_ref();
    if json.len() > 1_000_000 {
        return Err("Saved clicks file is too large".into());
    }
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Saved clicks unreadable: {e}"))?;
    let cameras = v["cameras"]
        .as_array()
        .ok_or("Saved clicks have no cameras")?;
    if ids.is_empty() || ids.len() > 2 {
        return Err("Saved clicks need 1 or 2 cameras".into());
    }
    let mut session = ClickSession::with_cameras(marks.clone(), ids.len());
    let mut sizes = [[0u32; 2]; 2];
    for side in 0..ids.len() {
        let cam = cameras
            .iter()
            .find(|c| c["uniqueID"].as_str() == Some(ids[side]))
            .ok_or("Saved clicks are for other cameras")?;
        let size = cam["image_size"]
            .as_array()
            .ok_or("Saved clicks have no image size")?;
        for k in 0..2 {
            sizes[side][k] =
                size.get(k)
                    .and_then(|x| x.as_u64())
                    .filter(|&x| (1..=8192).contains(&x))
                    .ok_or("Saved clicks have an invalid image size")? as u32;
        }
        let clicks = cam["clicks"].as_array().ok_or("Saved clicks are missing")?;
        if clicks.len() != marks.marks().len() {
            return Err("Saved clicks were made for a different marks table".into());
        }
        for (i, c) in clicks.iter().enumerate() {
            session.clicks[side][i] = if c.is_null() {
                Click::Pending
            } else {
                let p = c
                    .as_array()
                    .filter(|p| p.len() == 2)
                    .ok_or("Saved click is malformed")?;
                let xy = [p[0].as_f64(), p[1].as_f64()];
                match xy {
                    [Some(x), Some(y)] if x.abs() <= 100_000.0 && y.abs() <= 100_000.0 => {
                        Click::Point([x as f32, y as f32])
                    }
                    _ => return Err("Saved click is out of range".into()),
                }
            };
        }
    }
    Ok((session, sizes))
}

/// The newest `calibration-clicks-<nanoseconds>.json` in `dir`.
pub fn latest_clicks_file(dir: &Path) -> Option<std::path::PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            let stamp: u128 = name
                .strip_prefix("calibration-clicks-")?
                .strip_suffix(".json")?
                .parse()
                .ok()?;
            Some((stamp, e.path()))
        })
        .max_by_key(|(stamp, _)| *stamp)
        .map(|(_, p)| p)
}
/// Hex of the camera uniqueID, as sensing names the per-camera lens files.
fn id_hex(id: &str) -> String {
    let hex: String = id.bytes().map(|b| format!("{b:02x}")).collect();
    hex.chars().take(200).collect()
}
pub fn lens_file(root: &Path, id: &str) -> PathBuf {
    root.join("sensing/runs/lens")
        .join(format!("{}.json", id_hex(id)))
}
pub fn lens_frames_dir(root: &Path, id: &str) -> PathBuf {
    root.join("sensing/runs/lens-frames").join(id_hex(id))
}
/// Saves a frame at most every `interval`, up to `max` frames.
pub struct CaptureTicker {
    interval: Duration,
    max: usize,
    count: usize,
    last: Option<std::time::Instant>,
}
impl CaptureTicker {
    pub fn new(interval: Duration, max: usize) -> Self {
        Self {
            interval,
            max,
            count: 0,
            last: None,
        }
    }
    pub fn tick(&mut self, now: std::time::Instant) -> bool {
        if self.full()
            || self
                .last
                .is_some_and(|t| now.duration_since(t) < self.interval)
        {
            return false;
        }
        self.last = Some(now);
        self.count += 1;
        true
    }
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn full(&self) -> bool {
        self.count >= self.max
    }
}
pub fn save_frame_png(frame: &Frame, path: &Path) -> Result<(), String> {
    if frame.rgba.len() != frame.width as usize * frame.height as usize * 4 {
        return Err("frame has the wrong number of bytes".into());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("png.tmp");
    let file = fs::File::create(&tmp).map_err(|e| format!("Write {}: {e}", tmp.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), frame.width, frame.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()
        .and_then(|mut w| w.write_image_data(&frame.rgba))
        .map_err(|e| format!("Write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Save {}: {e}", path.display()))
}
/// A measured lens, as sensing reports it.
#[derive(Clone, Debug, Deserialize)]
pub struct LensInfo {
    pub rms_px: f32,
    pub views: usize,
    #[serde(default)]
    pub frames: usize,
    #[serde(default)]
    pub coverage_pct: f32,
}
impl LensInfo {
    pub fn summary(&self) -> String {
        format!(
            "RMS {:.2} px, board in {} of {} frames, coverage {:.0} %",
            self.rms_px, self.views, self.frames, self.coverage_pct
        )
    }
}
/// The JSON line `--lens-from-frames` prints on success.
pub fn parse_lens_output(stdout: &str) -> Result<LensInfo, String> {
    stdout
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str::<LensInfo>(l.trim()).ok())
        .filter(|i| i.rms_px.is_finite())
        .ok_or_else(|| "Lens step printed no result".into())
}
pub fn load_lens_info(path: &Path) -> Result<Option<LensInfo>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    serde_json::from_str::<LensInfo>(&text)
        .map(Some)
        .map_err(|e| format!("Lens file {} is unreadable: {e}", path.display()))
}
/// Scale and offset (view pixels) that show a `source` image in a `view` at `zoom`. Without a
/// focus the image is centred; with one, the focus point is kept as central as the image edges
/// allow, so a selected point near the border stays visible when zoomed in.
pub fn preview_transform(
    view: [f32; 2],
    source: [u32; 2],
    zoom: f32,
    focus: Option<[f32; 2]>,
) -> (f32, [f32; 2]) {
    let src = [source[0].max(1) as f32, source[1].max(1) as f32];
    let fit = (view[0] / src[0]).min(view[1] / src[1]);
    let scale = fit * zoom.clamp(1.0, 16.0);
    let mut offset = [0.0; 2];
    for k in 0..2 {
        let size = src[k] * scale;
        offset[k] = if size <= view[k] {
            (view[k] - size) / 2.0
        } else {
            let wanted = match focus {
                Some(f) => view[k] / 2.0 - f[k] * scale,
                None => (view[k] - size) / 2.0,
            };
            wanted.clamp(view[k] - size, 0.0)
        };
    }
    (scale, offset)
}
/// Move a clicked point by one pixel (ten with `coarse`), kept inside the image.
pub fn nudge(p: [f32; 2], dir: [i32; 2], coarse: bool, source: [u32; 2]) -> [f32; 2] {
    let step = if coarse { 10.0 } else { 1.0 };
    [
        (p[0] + dir[0] as f32 * step).clamp(0.0, source[0] as f32),
        (p[1] + dir[1] as f32 * step).clamp(0.0, source[1] as f32),
    ]
}
/// The clicked point nearest to `at` (both in view pixels) within `reach`.
pub fn pick_point(points: &[Option<[f32; 2]>], at: [f32; 2], reach: f32) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let p = (*p)?;
            let d = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt();
            (d <= reach).then_some((i, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}
