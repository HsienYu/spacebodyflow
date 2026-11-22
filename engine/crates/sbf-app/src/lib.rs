use sbf_core::{
    Engine, Take, Timeline,
    lattice::Lattice,
    pose::Space,
    settings::{PlacementMode, Settings},
};
use sbf_export::fluid::{
    FluidMesh, FluidOptions, flow_line_mesh_with_cancel, fluid_mesh, fluid_mesh_with_cancel,
    write_fluid_glb, write_fluid_ply, write_fluid_stl,
};
use sbf_export::{CubeOptions, ExportCounts, Selection, Snapshot, SurfaceOptions, SurfaceStyle};
use std::collections::HashSet;
use std::{
    fs::{self, OpenOptions},
    io::{self, Cursor, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
};

pub mod calibration;
pub mod center;
pub mod export_folder;
pub mod live_preview;
pub mod multi;
pub mod sensing;
pub mod storage;

pub struct AppState {
    pub engine: Engine,
    pub timeline: Option<Timeline>,
    pub recording: bool,
    pub message: String,
}
/// Moves the dancer start to the middle of the volume floor when a volume change leaves it
/// outside (the default start (3, 3) is outside any volume under 3 m). Returns the new start,
/// or None when it was inside or the volume itself is invalid (validation then refuses it).
pub fn keep_start_inside(s: &mut Settings) -> Option<[f32; 2]> {
    let [w, _, d] = s.volume_size_m;
    if !(w.is_finite() && d.is_finite() && w > 0.0 && d > 0.0) {
        return None;
    }
    let [x, z] = s.initial_xz_m;
    if (0.0..=w).contains(&x) && (0.0..=d).contains(&z) {
        return None;
    }
    s.initial_xz_m = [w / 2.0, d / 2.0];
    Some(s.initial_xz_m)
}
impl AppState {
    pub fn new(settings: Settings) -> Result<Self, String> {
        Ok(Self {
            engine: Engine::new(settings)?,
            timeline: None,
            recording: false,
            message: String::new(),
        })
    }
    pub fn apply_settings(&mut self, settings: Settings) -> Result<usize, String> {
        let count = settings.validate()?;
        self.engine.set_settings(settings)?;
        Ok(count)
    }
    pub fn free_allowed(&self, space: Option<Space>) -> Result<(), String> {
        if space == Some(Space::Camera) {
            Err("camera space requires Locked placement".into())
        } else {
            Ok(())
        }
    }
    pub fn set_placement(
        &mut self,
        placement: PlacementMode,
        space: Option<Space>,
    ) -> Result<(), String> {
        if placement == PlacementMode::Free {
            self.free_allowed(space)?;
        }
        let mut s = self.engine.settings().clone();
        s.placement = placement;
        self.apply_settings(s)?;
        Ok(())
    }
    pub fn open_take_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.recording {
            return Err("Stop recording before opening a take".into());
        }
        let take = Take::load(Cursor::new(bytes))?;
        let timeline = Timeline::new(take)?;
        self.timeline = Some(timeline);
        Ok(())
    }
    pub fn snapshot(&self) -> Snapshot {
        if let Some(t) = &self.timeline {
            snapshot_from_lattice(t.lattice(), &t.take().settings)
        } else {
            snapshot_from_lattice(self.engine.lattice(), self.engine.settings())
        }
    }
    pub fn reset_dots(&mut self) -> Result<(), String> {
        if self.timeline.is_some() {
            return Err("Return to Live before resetting dots in Playback".into());
        }
        if self.recording {
            return Err("Stop recording before resetting dots".into());
        }
        self.engine.reset_dots()
    }
    pub fn transport_enabled(&self, action: TransportAction) -> bool {
        match action {
            TransportAction::Record => self.timeline.is_none() && !self.recording,
            TransportAction::RecordToggle => self.timeline.is_none(),
            TransportAction::Stop => self.recording || self.timeline.is_some(),
            _ => self.timeline.is_some(),
        }
    }
    pub fn transport(&mut self, action: TransportAction) -> Result<Option<Take>, String> {
        if !self.transport_enabled(action) {
            return Ok(None);
        }
        match action {
            TransportAction::Record | TransportAction::RecordToggle => {
                if self.recording {
                    self.recording = false;
                    return self.engine.stop_recording().map(Some);
                }
                self.engine.start_recording()?;
                self.recording = true;
            }
            TransportAction::Stop if self.recording => {
                self.recording = false;
                return self.engine.stop_recording().map(Some);
            }
            TransportAction::Stop | TransportAction::Start => {
                let t = self.timeline.as_mut().unwrap();
                t.pause();
                t.seek_step(0)?;
            }
            TransportAction::End => {
                let t = self.timeline.as_mut().unwrap();
                t.pause();
                t.seek_step(t.take().steps.len())?;
            }
            TransportAction::StepBack => self.timeline.as_mut().unwrap().jog(-1)?,
            TransportAction::StepForward => self.timeline.as_mut().unwrap().jog(1)?,
            TransportAction::PlayPause => {
                let t = self.timeline.as_mut().unwrap();
                if t.is_playing() { t.pause() } else { t.play() }
            }
        }
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportAction {
    Record,
    RecordToggle,
    Stop,
    PlayPause,
    Start,
    End,
    StepBack,
    StepForward,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportKey {
    Space,
    R,
}
pub fn key_action(key: TransportKey, text_focused: bool) -> Option<TransportAction> {
    if text_focused {
        return None;
    }
    Some(match key {
        TransportKey::Space => TransportAction::PlayPause,
        TransportKey::R => TransportAction::RecordToggle,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraEntry {
    pub name: String,
    pub id: String,
}
pub fn parse_camera_list(output: &str) -> (Vec<CameraEntry>, usize) {
    let mut skipped = 0;
    let mut entries = Vec::new();
    for line in output.lines() {
        let Some((name, id)) = line.rsplit_once('\t') else {
            skipped += 1;
            continue;
        };
        if name.trim().is_empty() || id.trim().is_empty() {
            skipped += 1;
            continue;
        }
        entries.push(CameraEntry {
            name: name.into(),
            id: id.into(),
        });
    }
    (entries, skipped)
}

pub struct TakeEntry {
    pub path: PathBuf,
    pub label: String,
    pub duration_seconds: Option<f64>,
}
pub fn take_label(name: &str, duration_seconds: Option<f64>) -> String {
    let display = if name.len() >= 15
        && name.as_bytes().get(8) == Some(&b'T')
        && name.as_bytes()[..8]
            .iter()
            .chain(&name.as_bytes()[9..15])
            .all(u8::is_ascii_digit)
    {
        format!(
            "{}-{}-{} {}:{}:{} UTC",
            &name[..4],
            &name[4..6],
            &name[6..8],
            &name[9..11],
            &name[11..13],
            &name[13..15]
        )
    } else {
        name.to_string()
    };
    if let Some(secs) = duration_seconds {
        format!("{display} ({secs:.1} s)")
    } else {
        format!("{display} (unreadable)")
    }
}
pub fn list_takes(dir: &Path) -> Result<Vec<TakeEntry>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "sbftake"))
        .collect();
    paths.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    Ok(paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let duration_seconds = fs::read(&path)
                .ok()
                .and_then(|b| Take::load(Cursor::new(b)).ok())
                .map(|take| take.steps.len() as f64 / 60.0);
            let label = take_label(&name, duration_seconds);
            TakeEntry {
                path,
                label,
                duration_seconds,
            }
        })
        .collect())
}

#[derive(Clone, Copy, Debug)]
pub struct ViewCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub pan: [f32; 3],
}
impl Default for ViewCamera {
    fn default() -> Self {
        Self {
            yaw: 35.0,
            pitch: 22.0,
            distance: 11.5,
            pan: [0.0; 3],
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum ViewGesture {
    Orbit { dx: f32, dy: f32 },
    Pan { dx: f32, dy: f32 },
    Zoom(f32),
    Pinch(f32),
    TrackpadScroll { dx: f32, dy: f32, shift: bool },
}
impl ViewCamera {
    pub fn apply(&mut self, gesture: ViewGesture) {
        match gesture {
            ViewGesture::Orbit { dx, dy } => {
                self.yaw += dx * 0.25;
                self.pitch = (self.pitch - dy * 0.25).clamp(-85.0, 85.0);
            }
            ViewGesture::Pan { dx, dy } => {
                let scale = self.distance * 0.0015;
                self.pan[0] -= dx * scale;
                self.pan[1] += dy * scale;
            }
            ViewGesture::Zoom(delta) => {
                self.distance = (self.distance * (-delta * 0.1).exp()).clamp(0.08, 40.0)
            }
            ViewGesture::Pinch(delta) => {
                self.distance = (self.distance / (1.0 + delta).max(0.01)).clamp(0.08, 40.0)
            }
            ViewGesture::TrackpadScroll { dx, dy, shift } => self.apply(if shift {
                ViewGesture::Pan { dx, dy }
            } else {
                ViewGesture::Orbit { dx, dy }
            }),
        }
    }
}

/// Route gestures through egui's view widget, after the toolbar has taken its space.
pub fn draw_view_controls(ui: &mut egui::Ui, camera: &mut ViewCamera) -> egui::Rect {
    ui.horizontal(|ui| {
        for label in ["+", "-", "Front", "Top", "Side", "Perspective"] {
            if ui.button(label).clicked() {
                match label {
                    "+" => camera.apply(ViewGesture::Zoom(1.0)),
                    "-" => camera.apply(ViewGesture::Zoom(-1.0)),
                    "Front" => {
                        camera.yaw = 0.0;
                        camera.pitch = 0.0;
                    }
                    "Top" => camera.pitch = 85.0,
                    "Side" => {
                        camera.yaw = 90.0;
                        camera.pitch = 0.0;
                    }
                    _ => *camera = ViewCamera::default(),
                }
            }
        }
    });
    ui.label("Mouse: drag orbit, right/middle/Option drag pan, wheel zoom. Trackpad: Shift+scroll orbit, Shift+Option+scroll pan, Shift+pinch zoom.");
    let view = ui.available_rect_before_wrap();
    let response = ui.interact(
        view,
        ui.scope_id().with("view-navigation"),
        egui::Sense::click_and_drag(),
    );
    let (modifiers, line_y, point_scroll, smooth, zoom) = ui.ctx().input(|i| {
        let mut line_y = 0.0;
        let mut point_scroll = false;
        for event in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = event {
                match unit {
                    egui::MouseWheelUnit::Line => line_y += delta.y,
                    egui::MouseWheelUnit::Point => point_scroll = true,
                    egui::MouseWheelUnit::Page => {}
                }
            }
        }
        (
            i.modifiers,
            line_y,
            point_scroll,
            i.smooth_scroll_delta(),
            i.zoom_delta(),
        )
    });
    if response.dragged() {
        let delta = response.drag_delta();
        if delta != egui::Vec2::ZERO {
            let pan = response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle)
                || modifiers.ctrl
                || modifiers.alt;
            camera.apply(if pan {
                ViewGesture::Pan {
                    dx: delta.x,
                    dy: delta.y,
                }
            } else {
                ViewGesture::Orbit {
                    dx: delta.x,
                    dy: delta.y,
                }
            });
        }
    }
    if response.hovered() {
        if line_y != 0.0 {
            camera.apply(ViewGesture::Zoom(line_y));
        }
        if modifiers.shift && point_scroll && smooth != egui::Vec2::ZERO {
            camera.apply(if modifiers.alt {
                ViewGesture::Pan {
                    dx: smooth.x,
                    dy: smooth.y,
                }
            } else {
                ViewGesture::Orbit {
                    dx: smooth.x,
                    dy: smooth.y,
                }
            });
        }
        if modifiers.shift && line_y == 0.0 && zoom.is_finite() && (zoom - 1.0).abs() > f32::EPSILON
        {
            camera.apply(ViewGesture::Pinch(zoom - 1.0));
        }
    }
    view
}
pub fn snapshot_from_lattice(l: &Lattice, s: &Settings) -> Snapshot {
    Snapshot {
        volume_size_m: s.volume_size_m,
        spacing_m: s.spacing_m,
        rest: l.rest().to_vec(),
        position: l.positions().to_vec(),
        velocity: l.velocities().to_vec(),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Ply,
    Glb,
    StlCubes,
    StlSurface,
    FluidStl,
    FluidPly,
    FluidGlb,
    TrailStl,
    TrailPly,
    TrailGlb,
}
impl Format {
    pub fn is_trail(self) -> bool {
        matches!(self, Self::TrailStl | Self::TrailPly | Self::TrailGlb)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Ply => "ply",
            Self::Glb => "glb",
            Self::StlCubes => "stl-cubes",
            Self::StlSurface => "stl-surface",
            Self::FluidStl => "fluid-stl",
            Self::FluidPly => "fluid-ply",
            Self::FluidGlb => "fluid-glb",
            Self::TrailStl => "trail-stl",
            Self::TrailPly => "trail-ply",
            Self::TrailGlb => "trail-glb",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Ply | Self::FluidPly | Self::TrailPly => "ply",
            Self::Glb | Self::FluidGlb | Self::TrailGlb => "glb",
            _ => "stl",
        }
    }
}
#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub format: Format,
    pub displaced_only: bool,
    pub threshold_m: Option<f32>,
    pub cube_edge_m: Option<f32>,
    pub surface_radius_m: Option<f32>,
    pub iso_level: f32,
    pub blocky: bool,
    pub geometry: Geometry,
    pub fluid: FluidOptions,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Geometry {
    #[default]
    Cubes,
    Points,
}
impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: Format::Ply,
            displaced_only: true,
            threshold_m: None,
            cube_edge_m: None,
            surface_radius_m: None,
            iso_level: 0.0,
            blocky: false,
            geometry: Geometry::Cubes,
            fluid: FluidOptions::default(),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct UiExportValues {
    pub threshold_m: f32,
    pub cube_edge_m: f32,
    pub surface_radius_m: f32,
}
impl ExportOptions {
    pub fn ui_defaults(spacing_m: f32) -> (Self, UiExportValues) {
        let options = Self::default();
        let shown = options.ui_values(spacing_m);
        (options, shown)
    }
    pub fn ui_values(&self, spacing_m: f32) -> UiExportValues {
        UiExportValues {
            threshold_m: self.threshold_m.unwrap_or(spacing_m * 0.1),
            cube_edge_m: self.cube_edge_m.unwrap_or(spacing_m * 0.25),
            surface_radius_m: self.surface_radius_m.unwrap_or(spacing_m * 1.5),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.threshold_m.is_some_and(|v| !v.is_finite() || v < 0.0) {
            return Err("threshold must be finite and nonnegative".into());
        }
        if self.cube_edge_m.is_some_and(|v| !v.is_finite() || v <= 0.0) {
            return Err("cube edge must be finite and positive".into());
        }
        if self
            .surface_radius_m
            .is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return Err("surface radius must be finite and positive".into());
        }
        if !self.iso_level.is_finite() || !(0.0..1.0).contains(&self.iso_level) {
            return Err("iso level must be in [0,1)".into());
        }
        Ok(())
    }
    pub fn selection(&self) -> Selection {
        if self.displaced_only {
            Selection::Displaced {
                threshold_m: self.threshold_m,
            }
        } else {
            Selection::All
        }
    }
}
pub fn default_export_path(dir: &Path, name: &str, seconds: f64, format: Format) -> PathBuf {
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    dir.join(format!(
        "{}-{:.3}-{}.{}",
        if safe.is_empty() { "live" } else { &safe },
        seconds,
        format.label(),
        format.extension()
    ))
}
pub fn view_mode_label(timeline: Option<&Timeline>, take_path: &str) -> String {
    match timeline {
        None => "LIVE".into(),
        Some(t) => {
            let name = Path::new(take_path)
                .file_stem()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .unwrap_or("take");
            format!("PLAYBACK {name} {:.2} s", t.step_index() as f64 / 60.0)
        }
    }
}
pub fn export_status(format: Format, counts: ExportCounts, size: u64, path: &Path) -> String {
    format!(
        "Exported {}: {} dots, {} vertices, {} triangles, grid {:?} m, {} bytes, {}",
        format.label(),
        counts.dots,
        counts.vertices,
        counts.triangles,
        counts.grid_cell_size_m,
        size,
        path.display()
    )
}

type PreviewBuild = Box<dyn FnOnce(&AtomicBool) -> Result<FluidMesh, String> + Send>;
struct PendingPreview {
    ready_ms: u64,
    job: PreviewBuild,
}
struct ActivePreview {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<FluidMesh, String>>,
}
/// Debounced background mesh generation. Stale workers are cancelled and their
/// result channels dropped, so only the latest request can become visible.
#[derive(Default)]
pub struct PreviewQueue {
    key: Option<u64>,
    generation: u64,
    pending: Option<PendingPreview>,
    active: Option<ActivePreview>,
    mesh: Option<FluidMesh>,
    error: Option<String>,
}
impl PreviewQueue {
    pub fn key(&self) -> Option<u64> {
        self.key
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn mesh(&self) -> Option<&FluidMesh> {
        self.mesh.as_ref()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn is_busy(&self) -> bool {
        self.pending.is_some() || self.active.is_some()
    }
    pub fn show_ready(&mut self, key: u64, mesh: FluidMesh) {
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
        }
        self.pending = None;
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        self.mesh = Some(mesh);
        self.error = None;
    }
    pub fn clear(&mut self) {
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
        }
        self.pending = None;
        self.key = None;
        self.mesh = None;
        self.error = None;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn request(
        &mut self,
        key: u64,
        now_ms: u64,
        job: impl FnOnce(&AtomicBool) -> Result<FluidMesh, String> + Send + 'static,
    ) {
        if self.key == Some(key) {
            return;
        }
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
        }
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        self.pending = Some(PendingPreview {
            ready_ms: now_ms.saturating_add(150),
            job: Box::new(job),
        });
        self.mesh = None;
        self.error = None;
    }
    pub fn poll(&mut self, now_ms: u64) {
        if let Some(active) = &self.active {
            match active.result.try_recv() {
                Ok(Ok(mesh)) => {
                    self.mesh = Some(mesh);
                    self.active = None;
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.active = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Preview worker disconnected".into());
                    self.active = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.pending.as_ref().is_some_and(|p| now_ms >= p.ready_ms) {
            let pending = self.pending.take().unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = cancel.clone();
            let (tx, result) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send((pending.job)(&worker_cancel));
            });
            self.active = Some(ActivePreview { cancel, result });
        }
    }
}
impl Drop for PreviewQueue {
    fn drop(&mut self) {
        if let Some(active) = &self.active {
            active.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailRange {
    pub in_step: usize,
    pub out_step: usize,
}
impl TrailRange {
    pub fn new(in_step: usize, out_step: usize, take_steps: usize) -> Result<Self, String> {
        if take_steps == 0 {
            return Err("Cannot set a range on an empty take".into());
        }
        if out_step > take_steps || in_step > take_steps {
            return Err("Range is outside the take".into());
        }
        if in_step >= out_step {
            return Err("Set In before Out".into());
        }
        Ok(Self { in_step, out_step })
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct TrailMarkers {
    pub in_step: Option<usize>,
    pub out_step: Option<usize>,
}
impl TrailMarkers {
    pub fn set_in(&mut self, step: usize, max: usize) -> Result<(), String> {
        let step = step.min(max);
        if self.out_step.is_some_and(|out| step >= out.min(max)) {
            return Err("Set In before Out".into());
        }
        self.in_step = Some(step);
        Ok(())
    }
    pub fn set_out(&mut self, step: usize, max: usize) -> Result<(), String> {
        let step = step.min(max);
        if self.in_step.is_some_and(|start| start.min(max) >= step) {
            return Err("Set Out after In".into());
        }
        self.out_step = Some(step);
        Ok(())
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// The range an export will use, for the UI.
    pub fn describe(&self, max: usize) -> String {
        let sec = |step: usize| step.min(max) as f64 / 60.0;
        match (self.in_step, self.out_step) {
            (None, None) => format!("Whole take 0.00 to {:.2} s", sec(max)),
            (Some(a), None) => format!("In {:.2} s to end {:.2} s", sec(a), sec(max)),
            (None, Some(b)) => format!("Start 0.00 s to Out {:.2} s", sec(b)),
            (Some(a), Some(b)) => format!("In {:.2} s to Out {:.2} s", sec(a), sec(b)),
        }
    }
    pub fn range(&self, max: usize) -> Result<TrailRange, String> {
        TrailRange::new(
            // A missing marker means that end of the take.
            self.in_step.unwrap_or(0).min(max),
            self.out_step.unwrap_or(max).min(max),
            max,
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeAction {
    SetIn,
    SetOut,
}
pub fn range_key_action(key: char, text_focused: bool) -> Option<RangeAction> {
    if text_focused {
        return None;
    }
    match key.to_ascii_lowercase() {
        'i' => Some(RangeAction::SetIn),
        'o' => Some(RangeAction::SetOut),
        _ => None,
    }
}
pub fn trail_default_path(
    dir: &Path,
    take_name: &str,
    in_step: usize,
    out_step: usize,
    style: &str,
    extension: &str,
) -> PathBuf {
    let safe: String = take_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    dir.join(format!(
        "{}-{:.3}-{:.3}-trail-{}.{}",
        if safe.is_empty() { "take" } else { &safe },
        in_step as f64 / 60.0,
        out_step as f64 / 60.0,
        style,
        extension
    ))
}
pub fn replay_sampled(
    take: &Take,
    range: TrailRange,
    every: usize,
    cancel: Option<&AtomicBool>,
    mut visit: impl FnMut(usize, &Lattice) -> Result<(), String>,
) -> Result<(), String> {
    TrailRange::new(range.in_step, range.out_step, take.steps.len())?;
    if every == 0 || every > 600 {
        return Err("Sampling must be from 1 to 600 steps".into());
    }
    let mut replay = Timeline::new(take.clone())?;
    let mut step = range.in_step;
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err("Export cancelled".into());
        }
        replay.seek_step(step)?;
        visit(step, replay.lattice())?;
        if step == range.out_step {
            break;
        }
        step = step.saturating_add(every).min(range.out_step);
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailStyle {
    SweptVolume,
    FlowLines,
}
impl TrailStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::SweptVolume => "swept",
            Self::FlowLines => "flow-lines",
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct TrailOptions {
    pub style: TrailStyle,
    pub sample_every_steps: usize,
    pub tube_radius_m: f32,
    pub path_threshold_m: f32,
    pub max_paths: usize,
}
impl Default for TrailOptions {
    fn default() -> Self {
        Self {
            style: TrailStyle::SweptVolume,
            sample_every_steps: 30,
            tube_radius_m: 0.025,
            path_threshold_m: 0.05,
            max_paths: 300,
        }
    }
}
impl TrailOptions {
    pub fn validate(self) -> Result<(), String> {
        if self.sample_every_steps == 0 || self.sample_every_steps > 600 {
            return Err("Sampling must be from 1 to 600 steps".into());
        }
        if !self.tube_radius_m.is_finite() || !(0.0001..=1.0).contains(&self.tube_radius_m) {
            return Err("Tube radius must be from 0.0001 to 1 metre".into());
        }
        if !self.path_threshold_m.is_finite() || !(0.0..=1000.0).contains(&self.path_threshold_m) {
            return Err("Path threshold must be from 0 to 1000 metres".into());
        }
        if self.max_paths == 0 || self.max_paths > 5000 {
            return Err("Path cap must be from 1 to 5000".into());
        }
        Ok(())
    }
}
pub struct TrailBuild {
    pub mesh: FluidMesh,
    pub samples: usize,
    pub dropped: usize,
}
pub fn trail_mesh(
    take: &Take,
    range: TrailRange,
    selection: Selection,
    fluid: FluidOptions,
    options: TrailOptions,
    cancel: Option<&AtomicBool>,
    progress: &AtomicUsize,
) -> Result<TrailBuild, String> {
    options.validate()?;
    TrailRange::new(range.in_step, range.out_step, take.steps.len())?;
    let threshold = match selection {
        Selection::All => None,
        Selection::Displaced { threshold_m } => {
            let value = threshold_m.unwrap_or(take.settings.spacing_m * 0.1);
            if !value.is_finite() || value < 0.0 {
                return Err("Selection threshold must be finite and nonnegative".into());
            }
            Some(value * value)
        }
    };
    let mut samples = 0usize;
    let mut points = Vec::new();
    let mut seen = HashSet::new();
    let mut range_start_positions = None::<Vec<[f32; 3]>>;
    let mut frames = Vec::<Vec<[f32; 3]>>::new();
    let quant = take.settings.spacing_m * 0.5;
    replay_sampled(
        take,
        range,
        options.sample_every_steps,
        cancel,
        |step, lattice| {
            samples += 1;
            progress.store(
                ((step - range.in_step) * 1000 / (range.out_step - range.in_step)).min(1000),
                Ordering::Relaxed,
            );
            match options.style {
                TrailStyle::SweptVolume => {
                    if range_start_positions.is_none() {
                        range_start_positions = Some(lattice.positions().to_vec());
                        return Ok(());
                    }
                    let start_positions = range_start_positions.as_ref().unwrap();
                    for (start, pos) in start_positions.iter().zip(lattice.positions()) {
                        let movement_sq = (0..3)
                            .map(|axis| (pos[axis] - start[axis]).powi(2))
                            .sum::<f32>();
                        if movement_sq <= threshold.unwrap_or(0.0) {
                            continue;
                        }
                        let key = pos.map(|value| (value / quant).round() as i32);
                        if seen.insert(key) {
                            if points.len() >= 2_000_000 {
                                return Err(
                                    "Trail exceeds 2 million field points; increase Sampling"
                                        .into(),
                                );
                            }
                            points.push(*pos);
                        }
                    }
                    if points.len() > 2_000_000 {
                        return Err(
                            "Trail exceeds 2 million field points; increase Sampling".into()
                        );
                    }
                }
                TrailStyle::FlowLines => {
                    if frames
                        .len()
                        .saturating_add(1)
                        .saturating_mul(lattice.positions().len())
                        > 8_000_000
                    {
                        return Err(
                            "Trail exceeds 8 million sampled dot positions; increase Sampling"
                                .into(),
                        );
                    }
                    frames.push(lattice.positions().to_vec());
                }
            }
            Ok(())
        },
    )?;
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err("Export cancelled".into());
    }
    let (mesh, dropped) = match options.style {
        TrailStyle::SweptVolume => {
            let snapshot = Snapshot {
                volume_size_m: take.settings.volume_size_m,
                spacing_m: take.settings.spacing_m,
                rest: points.clone(),
                position: points,
                velocity: vec![[0.0; 3]; seen.len()],
            };
            (
                fluid_mesh_with_cancel(&snapshot, Selection::All, fluid, cancel)
                    .map_err(|e| e.to_string())?,
                0,
            )
        }
        TrailStyle::FlowLines => {
            let count = frames.first().map_or(0, Vec::len);
            let rest = if threshold.is_some() {
                Some(Lattice::new(&take.settings)?.rest().to_vec())
            } else {
                None
            };
            let mut eligible = Vec::new();
            for index in 0..count {
                if let (Some(limit), Some(rest)) = (threshold, &rest) {
                    if frames.iter().all(|frame| {
                        (0..3)
                            .map(|axis| (frame[index][axis] - rest[index][axis]).powi(2))
                            .sum::<f32>()
                            <= limit
                    }) {
                        continue;
                    }
                }
                let length: f64 = frames
                    .windows(2)
                    .map(|pair| {
                        let a = pair[0][index];
                        let b = pair[1][index];
                        (0..3)
                            .map(|axis| ((a[axis] - b[axis]) as f64).powi(2))
                            .sum::<f64>()
                            .sqrt()
                    })
                    .sum();
                if length > options.path_threshold_m as f64 {
                    eligible.push((index, length));
                }
            }
            eligible.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let dropped = eligible.len().saturating_sub(options.max_paths);
            eligible.truncate(options.max_paths);
            let paths: Vec<Vec<[f32; 3]>> = eligible
                .iter()
                .map(|(index, _)| frames.iter().map(|frame| frame[*index]).collect())
                .collect();
            let built = flow_line_mesh_with_cancel(
                &paths,
                options.tube_radius_m,
                options.path_threshold_m,
                options.max_paths,
                cancel,
            )
            .map_err(|e| e.to_string())?;
            (built.mesh, dropped + built.dropped)
        }
    };
    progress.store(1000, Ordering::Relaxed);
    Ok(TrailBuild {
        mesh,
        samples,
        dropped,
    })
}
pub fn export_trail_to_path(
    take: &Take,
    range: TrailRange,
    selection: Selection,
    fluid: FluidOptions,
    options: TrailOptions,
    format: &str,
    path: &Path,
    cancel: Option<&AtomicBool>,
    progress: &AtomicUsize,
) -> Result<(TrailBuild, ExportCounts, u64), String> {
    let built = trail_mesh(take, range, selection, fluid, options, cancel, progress)?;
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err("Export cancelled".into());
    }
    if !matches!(format, "stl" | "ply" | "glb") {
        return Err("Trail format must be stl, ply, or glb".into());
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut writer = CancelWriter {
        file: &mut file,
        cancel,
    };
    let result = match format {
        "stl" => write_fluid_stl(&built.mesh, &mut writer),
        "ply" => write_fluid_ply(&built.mesh, &mut writer),
        "glb" => write_fluid_glb(&built.mesh, &mut writer),
        _ => unreachable!(),
    }
    .map_err(|e| e.to_string());
    drop(writer);
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err("Export cancelled".into());
    }
    match result {
        Ok(counts) => match file.metadata() {
            Ok(meta) => Ok((built, counts, meta.len())),
            Err(e) => {
                let _ = fs::remove_file(path);
                Err(e.to_string())
            }
        },
        Err(e) => {
            let _ = fs::remove_file(path);
            Err(e)
        }
    }
}
struct CancelWriter<'a> {
    file: &'a mut std::fs::File,
    cancel: Option<&'a AtomicBool>,
}
impl Write for CancelWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(io::Error::new(io::ErrorKind::Other, "Export cancelled"));
        }
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
#[cfg(test)]
mod cancel_writer_tests {
    use super::*;
    #[test]
    fn cancelled_writer_returns_from_write_all() {
        let path =
            std::env::temp_dir().join(format!("sbf-e7-cancel-writer-{}", std::process::id()));
        let mut file = std::fs::File::create(&path).unwrap();
        let flag = AtomicBool::new(true);
        let mut writer = CancelWriter {
            file: &mut file,
            cancel: Some(&flag),
        };
        assert!(writer.write_all(b"sample").is_err());
        drop(writer);
        drop(file);
        std::fs::remove_file(path).unwrap();
    }
}
#[derive(Default)]
pub struct ExportDestination {
    shown: String,
    typed: Option<String>,
}
impl ExportDestination {
    pub fn display(&self) -> &str {
        &self.shown
    }
    pub fn user_typed(&mut self, text: &str) {
        self.shown = text.to_owned();
        self.typed = if text.trim().is_empty() {
            None
        } else {
            Some(text.trim().to_owned())
        };
    }
    pub fn show_written(&mut self, path: &Path) {
        self.shown = path.display().to_string();
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn resolve(
        &self,
        dir: &Path,
        name: &str,
        seconds: f64,
        format: Format,
    ) -> Result<PathBuf, String> {
        self.resolve_path(dir, default_export_path(dir, name, seconds, format), format)
    }
    pub fn resolve_trail(
        &self,
        dir: &Path,
        take_name: &str,
        range: TrailRange,
        style: TrailStyle,
        format: Format,
    ) -> Result<PathBuf, String> {
        self.resolve_path(
            dir,
            trail_default_path(
                dir,
                take_name,
                range.in_step,
                range.out_step,
                style.label(),
                format.extension(),
            ),
            format,
        )
    }
    fn resolve_path(
        &self,
        dir: &Path,
        default: PathBuf,
        format: Format,
    ) -> Result<PathBuf, String> {
        let mut path = if let Some(input) = &self.typed {
            let raw = PathBuf::from(input);
            if raw.components().any(|c| c == Component::ParentDir) {
                return Err(format!(
                    "Export destination must not contain '..': {}",
                    raw.display()
                ));
            }
            let typed = if raw.is_absolute() {
                raw
            } else {
                dir.join(raw)
            };
            // A folder (existing, or written with a trailing slash) gets the automatic name.
            let as_folder = input.ends_with('/') || input.ends_with(std::path::MAIN_SEPARATOR);
            if typed.is_dir() {
                typed.join(
                    default
                        .file_name()
                        .ok_or("Export destination has no file name")?,
                )
            } else if as_folder {
                return Err(format!("Export folder not found: {}", typed.display()));
            } else {
                typed
            }
        } else {
            default
        };
        let wanted = format.extension();
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != wanted {
            if ["ply", "glb", "stl"].contains(&ext.as_str()) {
                path.set_extension("");
                if path.extension().and_then(|v| v.to_str()) != Some(wanted) {
                    path.set_extension(wanted);
                }
            } else {
                path = PathBuf::from(format!("{}.{}", path.display(), wanted));
            }
        }
        let occupied = |candidate: &Path| -> Result<bool, String> {
            match fs::symlink_metadata(candidate) {
                Ok(_) => Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(e) => Err(format!(
                    "Check export destination {}: {e}",
                    candidate.display()
                )),
            }
        };
        if !occupied(&path)? {
            return Ok(path);
        }
        let stem = path
            .file_stem()
            .ok_or("Export destination has no file name")?
            .to_string_lossy();
        let parent = path.parent().unwrap_or(dir);
        for n in 2usize.. {
            let candidate = parent.join(format!("{stem}-{n}.{wanted}"));
            if !occupied(&candidate)? {
                return Ok(candidate);
            }
        }
        unreachable!()
    }
}
pub fn export_to_path(
    s: &Snapshot,
    o: &ExportOptions,
    p: &Path,
) -> Result<(ExportCounts, u64), String> {
    o.validate()?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| format!("export destination {}: {e}", p.display()))?;
    let result = match o.format {
        Format::Ply => {
            if o.geometry == Geometry::Cubes {
                sbf_export::export_ply_cubes(
                    s,
                    o.selection(),
                    CubeOptions {
                        edge_m: o.cube_edge_m,
                    },
                    &mut f,
                )
            } else {
                sbf_export::export_ply(s, o.selection(), &mut f)
            }
        }
        Format::Glb => {
            if o.geometry == Geometry::Cubes {
                sbf_export::export_glb_cubes(
                    s,
                    o.selection(),
                    CubeOptions {
                        edge_m: o.cube_edge_m,
                    },
                    &mut f,
                )
            } else {
                sbf_export::export_glb(s, o.selection(), &mut f)
            }
        }
        Format::StlCubes => sbf_export::export_stl_cubes(
            s,
            o.selection(),
            CubeOptions {
                edge_m: o.cube_edge_m,
            },
            &mut f,
        ),
        Format::StlSurface => sbf_export::export_stl_surface(
            s,
            o.selection(),
            SurfaceOptions {
                radius_m: o.surface_radius_m,
                iso_level: o.iso_level,
                style: if o.blocky {
                    SurfaceStyle::Blocky
                } else {
                    SurfaceStyle::Smooth
                },
            },
            &mut f,
        ),
        Format::FluidStl | Format::FluidPly | Format::FluidGlb => {
            fluid_mesh(s, o.selection(), o.fluid).and_then(|mesh| match o.format {
                Format::FluidStl => write_fluid_stl(&mesh, &mut f),
                Format::FluidPly => write_fluid_ply(&mesh, &mut f),
                Format::FluidGlb => write_fluid_glb(&mesh, &mut f),
                _ => unreachable!(),
            })
        }
        Format::TrailStl | Format::TrailPly | Format::TrailGlb => {
            return Err("Motion trail requires a Playback range".into());
        }
    };
    match result {
        Ok(counts) => {
            let size = f.metadata().map_err(|e| e.to_string())?.len();
            Ok((counts, size))
        }
        Err(e) => {
            drop(f);
            let _ = fs::remove_file(p);
            Err(e.to_string())
        }
    }
}
pub fn save_settings(path: &Path, s: &Settings) -> Result<(), String> {
    fs::write(path, s.to_json()?).map_err(|e| e.to_string())
}
pub fn load_settings(path: &Path) -> (Settings, Option<String>) {
    if !path.exists() {
        return (Settings::default(), None);
    }
    match fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|v| Settings::from_json(&v))
    {
        Ok(s) => (s, None),
        Err(e) => (
            Settings::default(),
            Some(format!("Settings load failed: {e}; using defaults")),
        ),
    }
}
pub const SPEEDS: [f64; 9] = [0.125, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
#[derive(Default)]
pub struct Shuttle {
    speed: f64,
}
impl Shuttle {
    pub fn speed(&self) -> f64 {
        self.speed
    }
    pub fn set_speed(&mut self, v: f64) -> Result<(), String> {
        if !v.is_finite() || !(-8.0..=8.0).contains(&v) {
            return Err("speed outside [-8,8]".into());
        }
        self.speed = v;
        Ok(())
    }
    pub fn key(&mut self, key: char) {
        match key.to_ascii_lowercase() {
            'k' => self.speed = 0.0,
            'j' | 'l' => {
                let sign = if key.eq_ignore_ascii_case(&'j') {
                    -1.0
                } else {
                    1.0
                };
                self.speed = if self.speed.signum() != sign || self.speed == 0.0 {
                    sign
                } else {
                    let i = SPEEDS
                        .iter()
                        .position(|v| *v > self.speed.abs())
                        .unwrap_or(SPEEDS.len() - 1);
                    sign * SPEEDS[i]
                };
            }
            _ => {}
        }
    }
    pub fn jog_target(&self, at: usize, steps: i64, len: usize) -> usize {
        (at as i64).saturating_add(steps).clamp(0, len as i64) as usize
    }
}

/// Limit simulation catch-up so UI work still receives a frame when a step is slow.
#[derive(Clone, Copy, Debug)]
pub struct StepBudget {
    pub steps: u32,
    pub remaining_seconds: f32,
    pub dropped_time: bool,
}
pub fn step_budget(accumulated_seconds: f32, elapsed_seconds: f32) -> StepBudget {
    use sbf_core::settings::FIXED_DT;
    let due = (accumulated_seconds.max(0.0) + elapsed_seconds.max(0.0)).min(1.0);
    let available = (due / FIXED_DT).floor() as u32;
    let steps = available.min(2);
    let remaining_seconds = if available > 2 {
        due % FIXED_DT
    } else {
        due - steps as f32 * FIXED_DT
    };
    StepBudget {
        steps,
        remaining_seconds,
        dropped_time: available > 2,
    }
}

pub fn input_space_label(space: Option<Space>) -> &'static str {
    match space {
        Some(Space::Room) => "room",
        Some(Space::Camera) => "camera",
        None => "no input",
    }
}
pub fn dancer_position_label(position: Option<[f32; 3]>) -> String {
    match position {
        Some([x, y, z]) => format!("x {x:.2} m, y {y:.2} m, z {z:.2} m"),
        None => "no dancer".into(),
    }
}
pub fn packet_age_label(age: Option<std::time::Duration>) -> String {
    match age {
        Some(age) => format!("{:.2} s", age.as_secs_f32()),
        None => "no packet".into(),
    }
}
