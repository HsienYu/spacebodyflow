mod render;
use render::{Camera, DotStyle, Renderer};
use sbf_app::{
    AppState, ExportDestination, ExportOptions, Format, Geometry, PreviewQueue, RangeAction,
    Shuttle, TakeEntry, TrailMarkers, TrailOptions, TrailStyle, TransportAction, TransportKey,
    ViewGesture,
    calibration::{
        CalibrationResult, CaptureTicker, Click, ClickSession, Frame, LensInfo, MarksTable,
        PreviewPhase, PreviewSession, apply_preview_zoom, calibration_verdict, latest_clicks_file,
        lens_file, lens_frames_dir, load_lens_info, nudge, parse_lens_output, parse_results,
        pick_point, preview_transform, restore_clicks, save_frame_png,
    },
    center::{CenterPhase, CenterSampler},
    dancer_position_label, draw_view_controls,
    export_folder::{
        ExportFolderSettings, FolderPicker, folder_picker_command, resolve_export_dir,
    },
    export_status, export_to_path, export_trail_to_path, input_space_label, keep_start_inside,
    key_action, list_takes,
    live_preview::{LivePreview, PREVIEW_ADDR},
    load_settings,
    multi::{TrackingMode, TrackingSettings, center_on_area, floor_hull, tracking_status},
    packet_age_label, range_key_action, save_settings,
    sensing::{SensingSupervisor, SourcePhase, copy_marks, locate_root},
    storage::{
        DataStore, external_open_command, import_old_takes, list_all_takes, migrate_settings,
    },
    take_label, trail_mesh, view_mode_label,
};
use sbf_core::{
    pose::{Joint, Packet, Space, UdpPoseReceiver},
    settings::{FIXED_DT, PlacementMode, Settings, SimMode},
};
use std::hash::{Hash, Hasher};
use std::os::unix::process::CommandExt;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--screenshot" {
        return screenshots(PathBuf::from(&args[2]));
    }
    if args.len() == 3 && args[1] == "--screenshot-e4" {
        return screenshots_e4(PathBuf::from(&args[2]));
    }
    if args.len() == 3 && args[1] == "--screenshot-e5" {
        return screenshots_e5(PathBuf::from(&args[2]));
    }
    if args.len() == 3 && args[1] == "--screenshot-e7" {
        return screenshots_e7(PathBuf::from(&args[2]));
    }
    if args.len() == 3 && args[1] == "--screenshot-e8" {
        return screenshots_e8(PathBuf::from(&args[2]));
    }
    let mut cam_a = None;
    let mut cam_b = None;
    let mut spacing = None;
    let mut synthetic_count = None;
    let mut preview_fluid = false;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--preview-fluid" {
            preview_fluid = true;
            i += 1;
            continue;
        }
        if i + 1 >= args.len() {
            return Err(format!("{} needs a value", args[i]));
        }
        match args[i].as_str() {
            "--cam-a" => cam_a = Some(args[i + 1].clone()),
            "--cam-b" => cam_b = Some(args[i + 1].clone()),
            "--spacing" => {
                spacing = Some(args[i + 1].parse::<f32>().map_err(|_| "invalid spacing")?)
            }
            "--synthetic-count" => {
                synthetic_count = Some(
                    args[i + 1]
                        .parse::<u8>()
                        .map_err(|_| "invalid synthetic count")?,
                )
            }
            _ => return Err(format!("Unknown option: {}", args[i])),
        }
        i += 2;
    }
    if cam_a.is_some() != cam_b.is_some() {
        return Err("Both --cam-a and --cam-b are required".into());
    }
    let storage = DataStore::from_environment()?;
    let migration_message = match locate_root() {
        Ok(root) => match migrate_settings(&root, storage.root()) {
            Ok(Some(old)) => Some(format!(
                "Copied settings from {} to {}",
                old.display(),
                storage.settings().display()
            )),
            Ok(None) => None,
            Err(e) => Some(format!("Settings migration failed: {e}")),
        },
        Err(_) => None,
    };
    let (mut settings, message) = load_settings(&storage.settings());
    if let Some(spacing) = spacing {
        settings.spacing_m = spacing;
        settings.validate()?;
    }
    let state = AppState::new(settings)?;
    let mut app = App::new(state, storage);
    if let Some(count) = synthetic_count {
        app.tracking.synthetic_count = count;
        app.tracking.validate()?;
    }
    if preview_fluid {
        app.export_options.format = Format::FluidStl;
        app.preview_shape = true;
    }
    if let (Some(a), Some(b)) = (cam_a, cam_b) {
        app.selected_a = a;
        app.selected_b = b;
        app.set_input_mode(InputMode::Cameras);
        app.start_cameras();
    }
    let messages = [migration_message, message]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if !messages.is_empty() {
        app.status = messages.join("; ");
    }
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputMode {
    Synthetic,
    Cameras,
    External,
}

struct CalibrationUi {
    root: PathBuf,
    ids: [String; 2],
    names: [String; 2],
    clicks: ClickSession,
    preview: Option<PreviewSession>,
    frames: [Option<Frame>; 2],
    textures: [Option<egui::TextureHandle>; 2],
    sizes: [[u32; 2]; 2],
    zoom: [f32; 2],
    /// Whether the marks table was open last frame (the images give it room).
    marks_open: bool,
    /// Screenshots only: show the lens and marks sections open.
    open_sections: bool,
    dragging: [Option<usize>; 2],
    result: Option<Vec<CalibrationResult>>,
    solve_rx: Option<mpsc::Receiver<Result<Vec<CalibrationResult>, String>>>,
    solve_thread: Option<std::thread::JoinHandle<()>>,
    solve_group: Option<i32>,
    status: String,
    /// Image sizes the restored clicks were made at, checked against the first live frames.
    restored_sizes: Option<[[u32; 2]; 2]>,
    /// The point being fine-tuned: (camera side, mark index).
    selected: Option<(usize, usize)>,
    /// Checkerboard frames being saved from the previews (lens step).
    lens_capture: Option<[CaptureTicker; 2]>,
    lens_frames: [usize; 2],
    lens: [Option<Result<LensInfo, String>>; 2],
    lens_rx: Option<mpsc::Receiver<[Result<LensInfo, String>; 2]>>,
}
const LENS_MAX_FRAMES: usize = 80;
fn count_frames(dir: &std::path::Path) -> usize {
    fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
                .count()
        })
        .unwrap_or(0)
}
impl CalibrationUi {
    fn new(
        root: PathBuf,
        log_dir: PathBuf,
        ids: [String; 2],
        names: [String; 2],
    ) -> Result<Self, String> {
        let marks_path = root.join("sensing/marks.json");
        if !marks_path.exists() {
            copy_marks(&root)?;
        }
        let marks = MarksTable::load(&marks_path)?;
        let preview = PreviewSession::start_with_logs(root.clone(), log_dir, &ids[0], &ids[1])?;
        let mut ui = Self::with_data(root, ids, names, marks, Some(preview));
        ui.restore_last_clicks();
        ui.refresh_lens();
        Ok(ui)
    }
    fn with_data(
        root: PathBuf,
        ids: [String; 2],
        names: [String; 2],
        marks: MarksTable,
        preview: Option<PreviewSession>,
    ) -> Self {
        let cameras = if ids[1].is_empty() { 1 } else { 2 };
        Self {
            root,
            ids,
            names,
            clicks: ClickSession::with_cameras(marks, cameras),
            preview,
            frames: [None, None],
            textures: [None, None],
            sizes: [[1280, 720]; 2],
            zoom: [1.0; 2],
            marks_open: false,
            open_sections: false,
            dragging: [None, None],
            result: None,
            solve_rx: None,
            solve_thread: None,
            solve_group: None,
            status: String::new(),
            restored_sizes: None,
            selected: None,
            lens_capture: None,
            lens_frames: [0, 0],
            lens: [None, None],
            lens_rx: None,
        }
    }
    /// 1 when camera B is None (one-camera mode), else 2.
    fn cameras(&self) -> usize {
        if self.ids[1].is_empty() { 1 } else { 2 }
    }
    fn refresh_lens(&mut self) {
        for side in 0..self.cameras() {
            self.lens_frames[side] = count_frames(&lens_frames_dir(&self.root, &self.ids[side]));
            self.lens[side] = load_lens_info(&lens_file(&self.root, &self.ids[side])).transpose();
        }
    }
    fn toggle_lens_capture(&mut self) {
        if self.lens_capture.take().is_some() {
            self.status = "Stopped capturing board frames".into();
        } else {
            self.lens_capture = Some(std::array::from_fn(|_| {
                CaptureTicker::new(Duration::from_millis(500), LENS_MAX_FRAMES)
            }));
            self.status = "Capturing: show the board to one camera at a time and move it slowly over the whole image".into();
        }
    }
    fn delete_lens_frames(&mut self) {
        for side in 0..self.cameras() {
            let dir = lens_frames_dir(&self.root, &self.ids[side]);
            if dir.is_dir() {
                if let Err(e) = fs::remove_dir_all(&dir) {
                    self.status = format!("Delete {}: {e}", dir.display());
                }
            }
        }
        self.refresh_lens();
    }
    fn compute_lens(&mut self) {
        self.lens_capture = None;
        let root = self.root.clone();
        let ids = self.ids.clone();
        let names = self.names.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let run = |side: usize| -> Result<LensInfo, String> {
                let out = Command::new(root.join("sensing/run-mac.sh"))
                    .arg("--lens-from-frames")
                    .arg(lens_frames_dir(&root, &ids[side]))
                    .args(["--cam-id", &ids[side], "--cam-name", &names[side]])
                    .current_dir(&root)
                    .output()
                    .map_err(|e| format!("Lens step could not start: {e}"))?;
                if out.status.success() {
                    parse_lens_output(&String::from_utf8_lossy(&out.stdout))
                } else {
                    let err = String::from_utf8_lossy(&out.stderr);
                    Err(err
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("Lens step failed")
                        .trim_start_matches("Error: ")
                        .to_owned())
                }
            };
            let b = if ids[1].is_empty() {
                Err("one-camera mode".to_string())
            } else {
                run(1)
            };
            let _ = tx.send([run(0), b]);
        });
        self.lens_rx = Some(rx);
        self.status = "Computing the lens for both cameras (up to a minute)…".into();
    }
    /// Bring back the clicks of the last Calibrate for these cameras, to adjust them.
    fn restore_last_clicks(&mut self) {
        let Some(path) = latest_clicks_file(&self.root.join("sensing/runs")) else {
            return;
        };
        let restored = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                restore_clicks(
                    &self.clicks.marks,
                    &text,
                    &[self.ids[0].as_str(), self.ids[1].as_str()][..self.cameras()],
                )
            });
        match restored {
            Ok((clicks, sizes)) => {
                self.clicks = clicks;
                self.restored_sizes = Some(sizes);
                self.status = "Loaded the points from your last calibration: drag a point to adjust it, or Redo to start over".into();
            }
            Err(e) => self.status = format!("Last points not loaded: {e}"),
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(preview) = &mut self.preview {
            preview.poll();
            if preview.phase() == PreviewPhase::Error {
                self.status = preview.message().into();
            }
            for side in 0..2 {
                if let Some(frame) = preview.take_frame(side) {
                    self.frames[side] = Some(frame);
                }
            }
        }
        for side in 0..2 {
            if let Some(frame) = self.frames[side].take() {
                self.sizes[side] = [frame.width, frame.height];
                if let Some(tickers) = &mut self.lens_capture {
                    if tickers[side].tick(Instant::now()) {
                        let copy = Frame {
                            width: frame.width,
                            height: frame.height,
                            rgba: frame.rgba.clone(),
                        };
                        let path = lens_frames_dir(&self.root, &self.ids[side]).join(format!(
                            "{}.png",
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_nanos()
                        ));
                        self.lens_frames[side] += 1;
                        std::thread::spawn(move || {
                            if let Err(e) = save_frame_png(&copy, &path) {
                                eprintln!("lens frame: {e}");
                            }
                        });
                    }
                    if tickers.iter().all(|t| t.full()) {
                        self.lens_capture = None;
                        self.status = format!(
                            "Captured {LENS_MAX_FRAMES} frames per camera: press Compute lens"
                        );
                    }
                }
                if let Some(sizes) = self.restored_sizes {
                    if sizes[side] != [frame.width, frame.height] {
                        self.restored_sizes = None;
                        self.clicks = ClickSession::with_cameras(
                            self.clicks.marks.clone(),
                            self.clicks.cameras(),
                        );
                        self.status = format!(
                            "Last points were made at {}x{}, the camera now gives {}x{}: click the marks again",
                            sizes[side][0], sizes[side][1], frame.width, frame.height
                        );
                    }
                }
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                if let Some(texture) = &mut self.textures[side] {
                    texture.set(image, egui::TextureOptions::LINEAR);
                } else {
                    self.textures[side] = Some(ctx.load_texture(
                        format!("calibration-preview-{side}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
        if let Some(rx) = &self.lens_rx {
            if let Ok(results) = rx.try_recv() {
                self.lens_rx = None;
                let n = self.cameras();
                let ok = results.iter().take(n).all(|r| r.is_ok());
                self.lens = results.map(Some);
                if n == 1 {
                    self.lens[1] = None;
                }
                self.status = if ok {
                    "Lens measured for both cameras: press Calibrate again (your points are kept)"
                        .into()
                } else {
                    "Lens step failed for a camera: see the red message".into()
                };
                if ok {
                    self.result = None;
                }
            }
        }
        if let Some(rx) = &self.solve_rx {
            if let Ok(result) = rx.try_recv() {
                self.solve_rx = None;
                self.solve_group = None;
                if let Some(thread) = self.solve_thread.take() {
                    let _ = thread.join();
                }
                match result {
                    Ok(results) => {
                        self.status =
                            "Calibration solved; review each camera and Accept or Redo".into();
                        self.result = Some(results);
                    }
                    Err(e) => self.status = e,
                }
            }
        }
    }
    fn reset_clicks(&mut self) {
        self.clicks = ClickSession::with_cameras(self.clicks.marks.clone(), self.clicks.cameras());
        self.result = None;
        self.selected = None;
    }
    fn solve(&mut self) -> Result<(), String> {
        self.clicks.marks.validate()?;
        if !self.clicks.ready() {
            return Err("Click mark 0 and at least 3 more marks in both previews first".into());
        }
        if self.solve_rx.is_some() {
            return Err("Calibration is already running".into());
        }
        self.clicks
            .marks
            .save(&self.root.join("sensing/marks.json"))?;
        let cameras = [
            (&*self.ids[0], &*self.names[0], self.sizes[0]),
            (&*self.ids[1], &*self.names[1], self.sizes[1]),
        ];
        let json = self.clicks.json(&cameras[..self.cameras()])?;
        let run_dir = self.root.join("sensing/runs");
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
        let clicks_path = run_dir.join(format!(
            "calibration-clicks-{}.json",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::write(&clicks_path, json).map_err(|e| e.to_string())?;
        let child = Command::new(self.root.join("sensing/run-mac.sh"))
            .args(["--cam-a", &self.ids[0]])
            .args(if self.cameras() == 2 {
                vec!["--cam-b", &self.ids[1]]
            } else {
                vec![]
            })
            .arg("--marks")
            .arg(self.root.join("sensing/marks.json"))
            .arg("--calibrate-from-clicks")
            .arg(&clicks_path)
            .current_dir(&self.root)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| e.to_string())?;
        let id_a = self.ids[0].clone();
        let id_b = self.ids[1].clone();
        let (tx, rx) = mpsc::channel();
        self.solve_group = Some(child.id() as i32);
        self.solve_rx = Some(rx);
        self.solve_thread = Some(std::thread::spawn(move || {
            let result = child
                .wait_with_output()
                .map_err(|e| e.to_string())
                .and_then(|out| {
                    parse_results(
                        out.status.code().unwrap_or(-1),
                        &String::from_utf8_lossy(&out.stdout),
                        &String::from_utf8_lossy(&out.stderr),
                        &[id_a.as_str(), id_b.as_str()][..if id_b.is_empty() { 1 } else { 2 }],
                    )
                });
            let _ = tx.send(result);
        }));
        self.status = "Solving calibration...".into();
        Ok(())
    }
}
impl Drop for CalibrationUi {
    fn drop(&mut self) {
        if let Some(group) = self.solve_group.take() {
            unsafe {
                libc::kill(-group, libc::SIGTERM);
            }
            std::thread::sleep(Duration::from_secs(2));
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
        if let Some(thread) = self.solve_thread.take() {
            let _ = thread.join();
        }
    }
}
fn utc_stamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let date = std::process::Command::new("date")
        .args(["-u", "+%Y%m%dT%H%M%S"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| now.as_secs().to_string());
    format!("{date}-{:09}Z", now.subsec_nanos())
}
fn screenshot_pose(frame: u64, x: f32, z: f32) -> Packet {
    let points = [
        ("pelvis", 0.0, 1.0, 0.0),
        ("neck", 0.0, 1.6, 0.0),
        ("head", 0.0, 1.85, 0.0),
        ("left_shoulder", -0.25, 1.55, 0.0),
        ("right_shoulder", 0.25, 1.55, 0.0),
        ("left_elbow", -0.45, 1.3, 0.0),
        ("right_elbow", 0.45, 1.3, 0.0),
        ("left_wrist", -0.5, 1.0, 0.0),
        ("right_wrist", 0.5, 1.0, 0.0),
        ("left_hip", -0.17, 0.95, 0.0),
        ("right_hip", 0.17, 0.95, 0.0),
        ("left_knee", -0.18, 0.52, 0.0),
        ("right_knee", 0.18, 0.52, 0.0),
        ("left_ankle", -0.18, 0.1, 0.0),
        ("right_ankle", 0.18, 0.1, 0.0),
    ];
    Packet {
        v: 0,
        source: "scripted-room-pose".into(),
        frame,
        t_capture_ns: frame * 16_666_667,
        t_send_ns: frame * 16_666_667,
        space: Space::Room,
        mode: None,
        detected: 1,
        outside: 0,
        people: Vec::new(),
        joints: points
            .iter()
            .map(|(name, dx, y, dz)| Joint {
                name: (*name).into(),
                x: x + dx,
                y: *y,
                z: z + dz,
                conf: 1.0,
            })
            .collect(),
    }
}
fn pelvis_xz(packet: &Packet) -> Option<[f32; 2]> {
    if packet.space != Space::Room {
        return None;
    }
    let people = packet.effective_people();
    if people.len() != 1 {
        return None;
    }
    let joints = &people[0].joints;
    if let Some(p) = joints.iter().find(|j| j.name == "pelvis" && j.conf >= 0.3) {
        return Some([p.x, p.z]);
    }
    let left = joints
        .iter()
        .find(|j| j.name == "left_hip" && j.conf >= 0.3)?;
    let right = joints
        .iter()
        .find(|j| j.name == "right_hip" && j.conf >= 0.3)?;
    Some([(left.x + right.x) * 0.5, (left.z + right.z) * 0.5])
}
fn screenshot_app(
    renderer: &mut Renderer,
    app: &mut App,
    path: &std::path::Path,
    expand: &str,
) -> Result<(), String> {
    screenshot_app_with_dots(renderer, app, path, expand, true)
}
fn screenshot_app_with_dots(
    renderer: &mut Renderer,
    app: &mut App,
    path: &std::path::Path,
    expand: &str,
    show_dots: bool,
) -> Result<(), String> {
    let ctx = egui::Context::default();
    if let Some(calibration) = &mut app.calibration {
        calibration.poll(&ctx);
    }
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::Panel::bottom("transport")
                .min_size(150.0)
                .show(ui, |ui| app.transport_bar(ui, Instant::now()));
            egui::Panel::left("controls")
                .default_size(340.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| app.panels(ui, Instant::now(), Some(expand)));
                });
            if app.calibration.is_some() {
                egui::CentralPanel::default().show(ui, |ui| app.calibration_screen(ui));
            } else {
                egui::CentralPanel::no_frame()
                    .show(ui, |ui| app.view_with_center_overlay(ui, Instant::now()));
            }
        },
    );
    let jobs = ctx.tessellate(output.shapes, 1.0);
    let mut ui_renderer =
        egui_wgpu::Renderer::new(&renderer.device, render::FORMAT, Default::default());
    for (id, deltas) in &output.textures_delta.set {
        for delta in deltas {
            ui_renderer.update_texture(&renderer.device, &renderer.queue, *id, delta);
        }
    }
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [1280, 800],
        pixels_per_point: 1.0,
    };
    let (lat, caps, settings) = if let Some(t) = &app.state.timeline {
        (t.lattice(), t.influencers(), &t.take().settings)
    } else {
        (
            app.state.engine.lattice(),
            app.state.engine.influencers(),
            app.state.engine.settings(),
        )
    };
    let dots = if show_dots {
        render::dots(lat)
    } else {
        vec![render::Dot {
            rest: [1000.0, 1000.0, 1000.0, 0.0],
            pos: [1000.0, 1000.0, 1000.0, 0.0],
            vel: [0.0; 4],
        }]
    };
    let visible_caps = if app.show_dancer { caps } else { &[] };
    let colored = if app.show_dancer {
        app.state
            .timeline
            .as_ref()
            .map(|t| t.colored_influencers())
            .unwrap_or_else(|| app.state.engine.colored_influencers())
    } else {
        &[]
    };
    let area = if app.tracking.show_area {
        app.area_outline().unwrap_or_default()
    } else {
        Vec::new()
    };
    renderer.set_overlays(colored, area);
    renderer.screenshot(
        path,
        &dots,
        visible_caps,
        settings.volume_size_m,
        settings.initial_xz_m,
        app.camera,
        app.style,
        Some((&mut ui_renderer, &jobs, &screen)),
    )?;
    for id in &output.textures_delta.free {
        ui_renderer.free_texture(id);
    }
    output.textures_delta.clear();
    println!(
        "screenshot={} dancer_position={:?} placement={:?}",
        path.display(),
        app.state
            .timeline
            .as_ref()
            .and_then(|t| t.dancer_position())
            .or_else(|| app.state.engine.dancer_position()),
        settings.placement
    );
    Ok(())
}
fn screenshots(dir: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let screenshot_storage = DataStore::open(dir.join("data"), dir.join("config.json"), false)?;
    let mut settings = Settings::default();
    settings.spacing_m = 0.2;
    let seed = AppState::new(settings.clone())?;
    let dots = render::dots(seed.engine.lattice());
    let mut renderer = pollster::block_on(Renderer::new(1280, 800, &dots, None))?;
    for (mode, name) in [(PlacementMode::Free, "live-synthetic.png")] {
        settings.placement = mode;
        let mut state = AppState::new(settings.clone())?;
        state
            .engine
            .step_with_pose(Some(screenshot_pose(1, 1.5, 1.4)))?;
        state
            .engine
            .step_with_pose(Some(screenshot_pose(2, 2.6, 2.1)))?;
        let mut app = App::new(state, screenshot_storage.clone());
        app.source = "scripted-room-pose".into();
        app.space = Some(Space::Room);
        app.last_packet_at = Some(Instant::now());
        app.packet_rate = 60.0;
        app.accepted = 2;
        app.synthetic = true;
        screenshot_app(&mut renderer, &mut app, &dir.join(name), "Display")?;
    }
    settings.placement = PlacementMode::Free;
    let mut state = AppState::new(settings)?;
    state.engine.start_recording()?;
    state.recording = true;
    for i in 0..60 {
        state.engine.step_synthetic(i as f32 * FIXED_DT);
    }
    let mut recording_app = App::new(state, screenshot_storage.clone());
    screenshot_app(
        &mut renderer,
        &mut recording_app,
        &dir.join("recording.png"),
        "Export",
    )?;
    recording_app.receiver = None;
    let mut state = recording_app.state;
    let take = state.engine.stop_recording()?;
    state.recording = false;
    state.timeline = Some(sbf_core::Timeline::new(take)?);
    state.timeline.as_mut().unwrap().seek_step(30)?;
    let mut app = App::new(state, screenshot_storage.clone());
    app.status = "Playback: middle of recorded take".into();
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("playback-middle.png"),
        "Display",
    )?;
    app.receiver = None;
    let root = std::env::temp_dir().join(format!("sbf-e3-screenshot-stub-{}", std::process::id()));
    std::fs::create_dir_all(root.join("sensing")).map_err(|e| e.to_string())?;
    let stub = root.join("sensing/run-mac.sh");
    std::fs::write(
        &stub,
        "#!/bin/sh\necho 'Camera initialization failed' >&2\nexit 2\n",
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let mut error_app = App::new(
        AppState::new(Settings::default())?,
        screenshot_storage.clone(),
    );
    error_app.supervisor = Some(SensingSupervisor::new(root)?);
    error_app.selected_a = "A".into();
    error_app.selected_b = "B".into();
    error_app.set_input_mode(InputMode::Cameras);
    error_app.start_cameras();
    for _ in 0..100 {
        error_app.supervisor.as_mut().unwrap().poll();
        if error_app.supervisor.as_ref().unwrap().phase() == SourcePhase::Error {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    error_app.status = error_app.supervisor.as_ref().unwrap().message().to_string();
    screenshot_app(
        &mut renderer,
        &mut error_app,
        &dir.join("input-error.png"),
        "Display",
    )?;
    let out = std::env::temp_dir().join(format!(
        "sbf-app-screenshot-{}.ply",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let snapshot = app.state.snapshot();
    let opts = app.export_options.clone();
    let (counts, size) = export_to_path(&snapshot, &opts, &out)?;
    app.status = format!(
        "Exported {} dots, {} vertices, {} triangles, {} bytes",
        counts.dots, counts.vertices, counts.triangles, size
    );
    app.export_destination.show_written(&out);
    app.show_dancer = false;
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("export-result.png"),
        "Display",
    )?;
    println!(
        "export={} dots={} bytes={}",
        out.display(),
        counts.dots,
        size
    );
    Ok(())
}
fn synthetic_preview_frame(side: usize) -> Frame {
    let (width, height) = (640u32, 360u32);
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let grid = if x % 80 < 2 || y % 80 < 2 { 22 } else { 0 };
            let base = if side == 0 { 35 } else { 50 };
            rgba.extend_from_slice(&[
                (base + grid) as u8,
                (55 + grid) as u8,
                (65 + grid + (x / 32) as i32).min(255) as u8,
                255,
            ]);
        }
    }
    Frame {
        width,
        height,
        rgba,
    }
}
fn screenshots_e4(dir: PathBuf) -> Result<(), String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let screenshot_storage = DataStore::open(dir.join("data"), dir.join("config.json"), false)?;
    let mut settings = Settings::default();
    settings.spacing_m = 0.2;
    let seed = AppState::new(settings.clone())?;
    let dots = render::dots(seed.engine.lattice());
    let mut renderer = pollster::block_on(Renderer::new(1280, 800, &dots, None))?;
    let marks = MarksTable::new(vec![
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 2.0],
        [0.0, 0.0, 2.0],
        [1.0, 0.0, 1.0],
    ])?;
    let make_screen = || {
        CalibrationUi::with_data(
            PathBuf::new(),
            ["stub-a".into(), "stub-b".into()],
            ["Camera A (stub)".into(), "Camera B (stub)".into()],
            marks.clone(),
            None,
        )
    };
    let mut half = App::new(AppState::new(settings.clone())?, screenshot_storage.clone());
    half.receiver = None;
    let mut calibration = make_screen();
    calibration.frames = [
        Some(synthetic_preview_frame(0)),
        Some(synthetic_preview_frame(1)),
    ];
    for side in 0..2 {
        for i in 0..(if side == 0 { 3 } else { 2 }) {
            calibration
                .clicks
                .click(side, [90.0 + i as f32 * 95.0, 130.0 + i as f32 * 18.0])?;
        }
    }
    calibration.status = "Synthetic previews: clicks in progress".into();
    half.calibration = Some(calibration);
    screenshot_app(
        &mut renderer,
        &mut half,
        &dir.join("calibration-half-clicked.png"),
        "Display",
    )?;
    let mut one = App::new(AppState::new(settings.clone())?, screenshot_storage.clone());
    one.receiver = None;
    let mut calibration = CalibrationUi::with_data(
        PathBuf::new(),
        ["stub-a".into(), String::new()],
        ["Camera A (stub)".into(), String::new()],
        marks.clone(),
        None,
    );
    calibration.frames = [Some(synthetic_preview_frame(0)), None];
    for i in 0..4 {
        calibration
            .clicks
            .click(0, [90.0 + i as f32 * 95.0, 130.0 + i as f32 * 18.0])?;
    }
    calibration.status = "One camera: camera A only".into();
    one.calibration = Some(calibration);
    screenshot_app(
        &mut renderer,
        &mut one,
        &dir.join("calibration-one-camera.png"),
        "Display",
    )?;
    let mut solved = App::new(AppState::new(settings.clone())?, screenshot_storage.clone());
    solved.receiver = None;
    let mut calibration = make_screen();
    calibration.frames = [
        Some(synthetic_preview_frame(0)),
        Some(synthetic_preview_frame(1)),
    ];
    for side in 0..2 {
        for i in 0..5 {
            calibration
                .clicks
                .click(side, [90.0 + i as f32 * 95.0, 130.0 + i as f32 * 18.0])?;
        }
    }
    let line = |id: &str, rms: f32| {
        serde_json::json!({"camera_id":id,"camera_name":id,"rms_px":rms,"worst_mark":2,"reprojection_errors_px":[0.5,1.0,rms,0.8,1.1],"reprojected_points_px":[[91.0,131.0],[186.0,149.0],[283.0,168.0],[376.0,185.0],[471.0,203.0]],"mark_indices":[0,1,2,3,4],"fov_used_degrees":72.0}).to_string()
    };
    calibration.result = Some(parse_results(
        0,
        &format!("{}\n{}", line("stub-a", 2.3), line("stub-b", 6.1)),
        "",
        ["stub-a", "stub-b"],
    )?);
    calibration.status = "Calibration solved; review each camera and Accept or Redo".into();
    solved.calibration = Some(calibration);
    screenshot_app(
        &mut renderer,
        &mut solved,
        &dir.join("calibration-result.png"),
        "Display",
    )?;
    if let Some(calibration) = &mut solved.calibration {
        calibration.selected = Some((0, 2));
        calibration.zoom[0] = 4.0;
    }
    screenshot_app(
        &mut renderer,
        &mut solved,
        &dir.join("calibration-selected-zoom.png"),
        "Display",
    )?;
    if let Some(calibration) = &mut solved.calibration {
        calibration.selected = None;
        calibration.zoom[0] = 1.0;
        calibration.open_sections = true;
    }
    screenshot_app(
        &mut renderer,
        &mut solved,
        &dir.join("calibration-sections-open.png"),
        "Display",
    )?;
    let mut countdown = App::new(AppState::new(settings.clone())?, screenshot_storage.clone());
    countdown.receiver = None;
    countdown
        .center_sampler
        .start(countdown.clock_origin.elapsed());
    screenshot_app(
        &mut renderer,
        &mut countdown,
        &dir.join("set-center-countdown.png"),
        "Display",
    )?;
    settings.room_to_volume_m = Some([1.98, 0.0, 2.02]);
    settings.center_set_at_utc = Some("2026-11-20 22:40 UTC".into());
    let mut stored = App::new(AppState::new(settings)?, screenshot_storage);
    stored.receiver = None;
    screenshot_app(
        &mut renderer,
        &mut stored,
        &dir.join("stored-center.png"),
        "Dancer",
    )?;
    Ok(())
}
fn screenshots_e5(dir: PathBuf) -> Result<(), String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let storage = DataStore::open(dir.join("data"), dir.join("config.json"), false)?;
    let mut settings = Settings::default();
    settings.spacing_m = 0.2;
    let seed = AppState::new(settings.clone())?;
    let dots = render::dots(seed.engine.lattice());
    let mut renderer = pollster::block_on(Renderer::new(1280, 800, &dots, None))?;
    let mut app = App::new(seed, storage.clone());
    app.receiver = None;
    app.status = format!("User files are stored in {}", storage.root().display());
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("settings-data-folder.png"),
        "Settings",
    )?;
    drop(app);
    let stub_root = dir.join("stub-repository");
    let old_takes = stub_root.join("engine/takes");
    fs::create_dir_all(&old_takes).map_err(|e| e.to_string())?;
    let old_take = old_takes.join("20261120T215000.sbftake");
    fs::write(&old_take, b"screenshot-only unreadable take").map_err(|e| e.to_string())?;
    let mut app = App::new(AppState::new(settings)?, storage);
    app.receiver = None;
    app.take_entries = list_all_takes(app.storage.root(), &stub_root)?;
    app.selected_take = old_take.display().to_string();
    app.status = "Old location takes remain available; use Import old takes to copy them".into();
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("old-location-take.png"),
        "Display",
    )?;
    Ok(())
}
fn screenshots_e7(dir: PathBuf) -> Result<(), String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let storage = DataStore::open(dir.join("data"), dir.join("config.json"), false)?;
    let oracle = std::env::var_os("SBF_E7_TAKE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join(".local/share/spacebodyflow-oracle/20261121T135506-371616000Z.sbftake")
            })
        });
    let mut state = AppState::new(Settings::default())?;
    if let Some(path) = oracle.filter(|p| p.exists()) {
        state.open_take_bytes(&fs::read(&path).map_err(|e| e.to_string())?)?;
        state.timeline.as_mut().unwrap().seek_seconds(2.0)?;
    } else {
        let mut settings = Settings::default();
        settings.spacing_m = 0.2;
        state = AppState::new(settings)?;
        state.engine.start_recording()?;
        for _ in 0..250 {
            state
                .engine
                .step_synthetic(state.engine.step_index() as f32 * FIXED_DT);
        }
        let take = state.engine.stop_recording()?;
        state.timeline = Some(sbf_core::Timeline::new(take)?);
        state.timeline.as_mut().unwrap().seek_seconds(2.0)?;
    }
    let dots = render::dots(
        state
            .timeline
            .as_ref()
            .map(|t| t.lattice())
            .unwrap_or(state.engine.lattice()),
    );
    let mut renderer = pollster::block_on(Renderer::new(1280, 800, &dots, None))?;
    let mut app = App::new(state, storage);
    app.receiver = None;
    app.preview_shape = true;
    app.export_options.format = Format::FluidStl;
    app.selected_take = "sample take".into();
    app.camera.distance = 9.0;
    for (smoothness, name) in [
        (0.0, "fluid-smoothness-0.png"),
        (0.65, "fluid-smoothness-default.png"),
        (1.0, "fluid-smoothness-1.png"),
    ] {
        app.export_options.fluid.smoothness = smoothness;
        let mesh = sbf_export::fluid::fluid_mesh(
            &app.state.snapshot(),
            app.export_options.selection(),
            app.export_options.fluid,
        )
        .map_err(|e| e.to_string())?;
        app.preview
            .show_ready(smoothness.to_bits() as u64 + 1, mesh);
        renderer.set_preview_mesh(app.preview.generation(), app.preview.mesh());
        app.status = format!(
            "Fluid surface | Smoothness {smoothness:.2} | {} triangles",
            app.preview.mesh().unwrap().triangles.len()
        );
        screenshot_app(&mut renderer, &mut app, &dir.join(name), "Export")?;
    }
    let max = app.state.timeline.as_ref().unwrap().take().steps.len();
    let range = sbf_app::TrailRange::new(30.min(max - 1), 210.min(max), max)?;
    app.trail_markers.set_in(range.in_step, max)?;
    app.trail_markers.set_out(range.out_step, max)?;
    app.export_options.format = Format::TrailStl;
    app.preview_shape = false;
    app.preview.clear();
    renderer.set_preview_mesh(0, None);
    app.status = "Motion trail range: In 0.50 s, Out 3.50 s".into();
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("trail-range.png"),
        "Export",
    )?;
    for (style, name, generation) in [
        (TrailStyle::SweptVolume, "trail-swept-preview.png", 500),
        (TrailStyle::FlowLines, "trail-flow-lines-preview.png", 600),
    ] {
        app.trail_options.style = style;
        app.preview_shape = true;
        let progress = AtomicUsize::new(0);
        let built = trail_mesh(
            app.state.timeline.as_ref().unwrap().take(),
            range,
            app.export_options.selection(),
            app.export_options.fluid,
            app.trail_options,
            None,
            &progress,
        )?;
        app.preview.show_ready(generation, built.mesh);
        renderer.set_preview_mesh(app.preview.generation(), app.preview.mesh());
        app.preview_dropped.store(built.dropped, Ordering::Relaxed);
        app.status = format!(
            "Motion trail {} | {} triangles | {} paths dropped",
            style.label(),
            app.preview.mesh().unwrap().triangles.len(),
            built.dropped
        );
        screenshot_app(&mut renderer, &mut app, &dir.join(name), "Export")?;
    }
    app.trail_options.style = TrailStyle::FlowLines;
    app.trail_options.max_paths = 3;
    app.preview_dropped.store(0, Ordering::Relaxed);
    let take = app.state.timeline.as_ref().unwrap().take();
    let mut frames = Vec::new();
    sbf_app::replay_sampled(
        take,
        range,
        app.trail_options.sample_every_steps,
        None,
        |_, lattice| {
            frames.push(lattice.positions().to_vec());
            Ok(())
        },
    )?;
    let distance = |a: [f32; 3], b: [f32; 3]| -> f32 {
        (0..3)
            .map(|axis| (a[axis] - b[axis]).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    let mut curved = Vec::new();
    for index in 0..frames[0].len() {
        let path: Vec<_> = frames.iter().map(|frame| frame[index]).collect();
        let length: f32 = path.windows(2).map(|pair| distance(pair[0], pair[1])).sum();
        if length > 0.4 {
            curved.push((index, length - distance(path[0], *path.last().unwrap())));
        }
    }
    curved.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let paths: Vec<_> = curved
        .iter()
        .take(3)
        .map(|(index, _)| frames.iter().map(|frame| frame[*index]).collect::<Vec<_>>())
        .collect();
    let closeup = sbf_export::fluid::flow_line_mesh(
        &paths,
        app.trail_options.tube_radius_m,
        app.trail_options.path_threshold_m,
        paths.len(),
    )
    .map_err(|e| e.to_string())?;
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for point in closeup
        .mesh
        .triangles
        .iter()
        .flat_map(|triangle| triangle.iter())
    {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(point[axis]);
            hi[axis] = hi[axis].max(point[axis]);
        }
    }
    let volume = app
        .state
        .timeline
        .as_ref()
        .unwrap()
        .take()
        .settings
        .volume_size_m;
    app.camera.pan = std::array::from_fn(|axis| (lo[axis] + hi[axis] - volume[axis]) * 0.5);
    app.camera.distance = 1.7;
    app.preview.show_ready(700, closeup.mesh);
    renderer.set_preview_mesh(app.preview.generation(), app.preview.mesh());
    app.status = format!(
        "Flow lines close-up | 3 curved paths | {} triangles",
        app.preview.mesh().unwrap().triangles.len()
    );
    screenshot_app_with_dots(
        &mut renderer,
        &mut app,
        &dir.join("trail-flow-lines-closeup.png"),
        "Export",
        false,
    )?;
    Ok(())
}
fn screenshots_e8(dir: PathBuf) -> Result<(), String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let storage = DataStore::open(dir.join("data"), dir.join("config.json"), false)?;
    let mut settings = Settings::default();
    settings.spacing_m = 0.2;
    settings.room_to_volume_m = Some([1.0, 0.0, 1.0]);
    let seed = AppState::new(settings.clone())?;
    let dots = render::dots(seed.engine.lattice());
    let mut renderer = pollster::block_on(Renderer::new(1280, 800, &dots, None))?;
    let area = floor_hull(
        include_bytes!("../../../../sensing/marks-example.json"),
        [1.0, 0.0, 1.0],
        0.0,
    )?;
    for (name, count, outside, expand) in [
        ("multi-three-area.png", 3, 0, "Display"),
        ("tracking-input-status.png", 4, 2, "all"),
        ("locked-refusal.png", 3, 0, "Dancer"),
    ] {
        let mut state = AppState::new(settings.clone())?;
        state.engine.step_synthetic_count(1.2, count)?;
        let mut app = App::new(state, storage.clone());
        app.tracking.mode = TrackingMode::Multi;
        app.tracking.max_people = 4;
        app.tracking.synthetic_count = count;
        if name == "tracking-input-status.png" {
            app.input_mode = InputMode::External;
            app.synthetic = false;
        }
        app.tracked_count = count as usize;
        app.outside_count = outside;
        app.screenshot_area = Some(area.clone());
        app.packet_rate = 59.8;
        app.last_packet_at = Some(Instant::now());
        if name == "locked-refusal.png" {
            let mut locked = settings.clone();
            locked.placement = PlacementMode::Locked;
            app.status = app.state.engine.set_settings(locked).unwrap_err();
        }
        screenshot_app(&mut renderer, &mut app, &dir.join(name), expand)?;
    }
    // Live camera preview: a packet made by sensing's encode_preview, sent to the app as both cameras.
    let mut state = AppState::new(settings.clone())?;
    state.engine.step_synthetic_count(1.2, 1)?;
    let mut app = App::new(state, storage.clone());
    app.live_preview = Some(LivePreview::bind("127.0.0.1:0")?);
    let addr = app.live_preview.as_ref().unwrap().local_addr();
    let packet = include_bytes!("../tests/fixtures/preview-packet.bin");
    let tx = std::net::UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    for side in [0u8, 1] {
        let mut p = packet.to_vec();
        p[5] = side;
        tx.send_to(&p, addr).map_err(|e| e.to_string())?;
    }
    std::thread::sleep(Duration::from_millis(300));
    screenshot_app(
        &mut renderer,
        &mut app,
        &dir.join("live-preview.png"),
        "Display",
    )?;
    Ok(())
}
fn metric_option(
    ui: &mut egui::Ui,
    label: &str,
    option: &mut Option<f32>,
    mut shown: f32,
    default: f32,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        if ui
            .add(
                egui::DragValue::new(&mut shown)
                    .speed(0.001)
                    .fixed_decimals(3)
                    .suffix(" m"),
            )
            .changed()
        {
            *option = if (shown - default).abs() < 0.0005 {
                None
            } else {
                Some(shown)
            };
        }
    });
}
fn section<R>(
    ui: &mut egui::Ui,
    title: &'static str,
    expanded: bool,
    body: impl FnOnce(&mut egui::Ui) -> R,
) {
    egui::CollapsingHeader::new(title)
        .default_open(expanded)
        .show(ui, body);
}
struct App {
    state: AppState,
    storage: DataStore,
    data_folder_draft: String,
    draft: Settings,
    receiver: Option<UdpPoseReceiver>,
    last_packet: Option<Packet>,
    last_center_packet: Option<Packet>,
    last_packet_at: Option<Instant>,
    source: String,
    space: Option<Space>,
    accepted: u64,
    rejected: u64,
    last_reason: String,
    packet_rate: f32,
    last_stats_packets: u64,
    synthetic: bool,
    input_mode: InputMode,
    supervisor: Option<SensingSupervisor>,
    selected_a: String,
    selected_b: String,
    calibration: Option<CalibrationUi>,
    center_countdown: u8,
    center_sampler: CenterSampler,
    clock_origin: Instant,
    selected_take: String,
    recording_start_step: usize,
    show_dancer: bool,
    show_camera_preview: bool,
    live_preview: Option<LivePreview>,
    live_textures: [Option<egui::TextureHandle>; 2],
    screenshot_area: Option<Vec<[f32; 3]>>,
    tracking: TrackingSettings,
    tracked_count: usize,
    outside_count: u32,
    /// Why the last Apply failed, shown in red beside the Apply button.
    apply_error: Option<String>,
    camera: Camera,
    style: DotStyle,
    shuttle: Shuttle,
    status: String,
    recent: Vec<PathBuf>,
    take_entries: Vec<TakeEntry>,
    export_options: ExportOptions,
    preview_shape: bool,
    preview: PreviewQueue,
    preview_dropped: Arc<AtomicUsize>,
    trail_markers: TrailMarkers,
    trail_options: TrailOptions,
    export_cancel: Option<Arc<AtomicBool>>,
    export_progress: Arc<AtomicUsize>,
    export_destination: ExportDestination,
    export_folder: ExportFolderSettings,
    folder_picker: Option<FolderPicker>,
    export_error: Option<String>,
    last_export: Option<PathBuf>,
    export_rx: Option<mpsc::Receiver<Result<String, String>>>,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    last_frame: Instant,
    stats_at: Instant,
    accum: f32,
    fps: f32,
    sim_ms: f32,
    render_ms: f32,
    frames: u32,
    sim_steps: u32,
    sim_ratio: f32,
    behind: bool,
    dropped_since_stats: bool,
}
impl App {
    fn new(state: AppState, storage: DataStore) -> Self {
        let (tracking, tracking_error) = match TrackingSettings::load(&storage.tracking_settings())
        {
            Ok(value) => (value, String::new()),
            Err(e) => (
                TrackingSettings::default(),
                format!("Tracking settings reset: {e}"),
            ),
        };
        let (export_folder, export_folder_error) =
            match ExportFolderSettings::load(&storage.export_settings()) {
                Ok(value) => (value, String::new()),
                Err(e) => (
                    ExportFolderSettings::default(),
                    format!("Export folder reset: {e}"),
                ),
            };
        let draft = state.engine.settings().clone();
        let style = DotStyle::for_spacing(draft.spacing_m);
        let export_options = ExportOptions::ui_defaults(draft.spacing_m).0;
        let root = locate_root();
        let take_entries = match &root {
            Ok(root) => list_all_takes(storage.root(), root).unwrap_or_default(),
            Err(_) => list_takes(&storage.takes()).unwrap_or_default(),
        };
        let recent = take_entries.iter().map(|e| e.path.clone()).collect();
        let (receiver, status) = match UdpPoseReceiver::bind(&draft.pose_listen_addr) {
            Ok(r) => (Some(r), String::new()),
            Err(e) => (None, e),
        };
        let (supervisor, root_error) =
            match root.and_then(|r| SensingSupervisor::with_log_dir(r, storage.logs())) {
                Ok(s) => (Some(s), String::new()),
                Err(e) => (None, e),
            };
        Self {
            state,
            data_folder_draft: storage.root().display().to_string(),
            storage,
            draft,
            receiver,
            last_packet: None,
            last_center_packet: None,
            last_packet_at: None,
            source: "none".into(),
            space: None,
            accepted: 0,
            rejected: 0,
            last_reason: String::new(),
            packet_rate: 0.0,
            last_stats_packets: 0,
            synthetic: true,
            show_dancer: true,
            show_camera_preview: true,
            live_preview: LivePreview::bind(PREVIEW_ADDR).ok(),
            live_textures: [None, None],
            screenshot_area: None,
            tracking,
            tracked_count: 0,
            outside_count: 0,
            apply_error: None,
            camera: Camera::default(),
            style,
            shuttle: Shuttle::default(),
            status: [tracking_error, export_folder_error, status, root_error]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("; "),
            input_mode: InputMode::Synthetic,
            supervisor,
            selected_a: String::new(),
            selected_b: String::new(),
            calibration: None,
            center_countdown: 3,
            center_sampler: CenterSampler::new(3).unwrap(),
            clock_origin: Instant::now(),
            selected_take: String::new(),
            recording_start_step: 0,
            recent,
            take_entries,
            export_options,
            preview_shape: false,
            preview: PreviewQueue::default(),
            preview_dropped: Arc::new(AtomicUsize::new(0)),
            trail_markers: TrailMarkers::default(),
            trail_options: TrailOptions::default(),
            export_cancel: None,
            export_progress: Arc::new(AtomicUsize::new(0)),
            export_destination: ExportDestination::default(),
            export_folder,
            folder_picker: None,
            export_error: None,
            last_export: None,
            export_rx: None,
            window: None,
            surface: None,
            config: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            last_frame: Instant::now(),
            stats_at: Instant::now(),
            accum: 0.0,
            fps: 0.0,
            sim_ms: 0.0,
            render_ms: 0.0,
            frames: 0,
            sim_steps: 0,
            sim_ratio: 1.0,
            behind: false,
            dropped_since_stats: false,
        }
    }
    fn persist(&mut self) {
        if let Err(e) = save_settings(&self.storage.settings(), self.state.engine.settings()) {
            self.status = e;
        }
    }
    fn area_outline(&self) -> Result<Vec<[f32; 3]>, String> {
        if let Some(area) = &self.screenshot_area {
            return Ok(area.clone());
        }
        let offset = self
            .state
            .engine
            .room_to_volume()
            .or(self.state.engine.settings().room_to_volume_m)
            .ok_or("Tracking area hidden: set center first")?;
        let root = locate_root()
            .map_err(|_| "Tracking area hidden: marks file unavailable".to_string())?;
        let bytes = fs::read(root.join("sensing/marks.json"))
            .map_err(|_| "Tracking area hidden: marks file unavailable".to_string())?;
        floor_hull(&bytes, offset, 0.0)
    }
    fn refresh_takes(&mut self) {
        let entries = match locate_root() {
            Ok(root) => list_all_takes(self.storage.root(), &root),
            Err(_) => list_takes(&self.storage.takes()),
        };
        match entries {
            Ok(entries) => {
                self.recent = entries.iter().map(|e| e.path.clone()).collect();
                self.take_entries = entries;
            }
            Err(e) => self.status = e,
        }
    }
    fn apply_data_folder(&mut self) {
        match self
            .storage
            .apply(PathBuf::from(self.data_folder_draft.trim()))
        {
            Ok(()) => {
                let settings_copy = self
                    .state
                    .engine
                    .settings()
                    .to_json()
                    .and_then(|json| self.storage.save_settings_if_missing(json.as_bytes()));
                let tracking_copy = self.tracking.save(&self.storage.tracking_settings());
                if let Some(source) = &mut self.supervisor {
                    source.set_log_dir(self.storage.logs());
                }
                self.data_folder_draft = self.storage.root().display().to_string();
                self.export_destination.clear();
                self.export_folder =
                    ExportFolderSettings::load(&self.storage.export_settings()).unwrap_or_default();
                self.export_error = None;
                self.last_export = None;
                self.refresh_takes();
                self.status = match settings_copy {
                    Ok(true) => format!(
                        "Data folder: {}; current settings saved there (camera source stopped)",
                        self.storage.root().display()
                    ),
                    Ok(false) => format!(
                        "Data folder: {}; existing settings kept (camera source stopped)",
                        self.storage.root().display()
                    ),
                    Err(e) => format!("Data folder changed, but settings could not be saved: {e}"),
                };
                if let Err(e) = tracking_copy {
                    self.status.push_str(&format!("; tracking settings: {e}"));
                }
            }
            Err(e) => self.status = e,
        }
    }
    fn open_external(&mut self, path: &std::path::Path, reveal: bool) {
        match external_open_command(path, reveal, cfg!(target_os = "macos")).status() {
            Ok(status) if status.success() => {}
            Ok(status) => self.status = format!("Could not open {}: {status}", path.display()),
            Err(e) => self.status = format!("Could not open {}: {e}", path.display()),
        }
    }
    fn apply(&mut self) {
        let moved = keep_start_inside(&mut self.draft);
        match self.state.apply_settings(self.draft.clone()) {
            Ok(n) => {
                self.status = format!("Applied: {n} dots");
                if let Some([x, z]) = moved {
                    self.status +=
                        &format!("; dancer start moved inside the volume to x {x:.2}, z {z:.2} m");
                }
                self.style = DotStyle::for_spacing(self.draft.spacing_m);
                self.persist();
                self.apply_error = None;
            }
            Err(e) => {
                self.status = e.clone();
                self.apply_error = Some(format!("Not applied: {e}"));
            }
        }
    }
    fn open_take(&mut self, path: PathBuf) {
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| self.state.open_take_bytes(&b))
        {
            Ok(()) => {
                self.trail_markers.clear();
                self.status = format!("Playback: {}", path.display());
                self.recent.insert(0, path);
            }
            Err(e) => {
                self.state.timeline = None;
                self.status = e;
            }
        }
    }
    fn set_range_action(&mut self, action: RangeAction) {
        let Some(t) = &self.state.timeline else {
            self.status = "Open a take to set a trail range".into();
            return;
        };
        let step = t.step_index();
        let max = t.take().steps.len();
        let result = match action {
            RangeAction::SetIn => self.trail_markers.set_in(step, max),
            RangeAction::SetOut => self.trail_markers.set_out(step, max),
        };
        self.status = match result {
            Ok(()) => format!(
                "{} {:.2} s",
                if action == RangeAction::SetIn {
                    "In"
                } else {
                    "Out"
                },
                step as f64 / 60.0
            ),
            Err(e) => {
                let e = format!("{e} (press Whole take to clear the range)");
                self.export_error = Some(e.clone());
                e
            }
        };
        if self.status.starts_with("In ") || self.status.starts_with("Out ") {
            self.export_error = None;
        }
    }
    fn do_transport(&mut self, action: TransportAction) {
        if matches!(
            action,
            TransportAction::Record | TransportAction::RecordToggle
        ) && !self.state.recording
        {
            self.recording_start_step = self.state.engine.step_index();
        }
        match self.state.transport(action) {
            Ok(Some(take)) => {
                let duration_seconds = take.duration_seconds();
                let dir = self.storage.takes();
                let path = dir.join(format!("{}.sbftake", utc_stamp()));
                let result = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::File::create_new(&path))
                    .map_err(|e| e.to_string())
                    .and_then(|f| take.save(f));
                match result {
                    Ok(()) => {
                        self.status = format!("Saved {}", path.display());
                        self.selected_take = path.display().to_string();
                        self.recent.insert(0, path.clone());
                        let label = take_label(
                            &path.file_stem().unwrap_or_default().to_string_lossy(),
                            Some(duration_seconds),
                        );
                        self.take_entries.insert(
                            0,
                            TakeEntry {
                                path,
                                label,
                                duration_seconds: Some(duration_seconds),
                            },
                        );
                    }
                    Err(e) => self.status = e,
                }
            }
            Ok(None) => {
                self.status = if self.state.recording {
                    "Recording".into()
                } else {
                    "Ready".into()
                }
            }
            Err(e) => self.status = e,
        }
    }
    fn set_input_mode(&mut self, mode: InputMode) {
        if self.input_mode == mode {
            return;
        }
        if let Some(s) = &mut self.supervisor {
            s.stop();
        }
        self.calibration = None;
        self.input_mode = mode;
        self.synthetic = mode == InputMode::Synthetic;
        self.last_packet = None;
        self.last_center_packet = None;
        self.last_packet_at = None;
        if mode == InputMode::Cameras && self.selected_a.is_empty() && self.selected_b.is_empty() {
            if let Some(s) = &mut self.supervisor {
                if let Err(e) = s.refresh() {
                    self.status = e;
                }
            }
        }
    }
    fn start_cameras(&mut self) {
        if let Some(s) = &mut self.supervisor {
            if let Err(e) = s.start_with_tracking(
                &self.selected_a,
                &self.selected_b,
                &self.draft.pose_listen_addr,
                &self.tracking,
            ) {
                self.status = e;
            }
        } else {
            self.status = "sensing/run-mac.sh is unavailable; set SBF_ROOT".into();
        }
    }
    fn open_calibration(&mut self) {
        if self.selected_a.is_empty() || self.selected_a == self.selected_b {
            self.status =
                "Select camera A, and a different camera B or None (one camera), before calibration"
                    .into();
            return;
        }
        if let Some(source) = &mut self.supervisor {
            source.stop();
        }
        let names = [&self.selected_a, &self.selected_b].map(|id| {
            self.supervisor
                .as_ref()
                .and_then(|s| s.cameras().iter().find(|c| &c.id == id))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| id.clone())
        });
        match locate_root().and_then(|root| {
            CalibrationUi::new(
                root,
                self.storage.logs(),
                [self.selected_a.clone(), self.selected_b.clone()],
                names,
            )
        }) {
            Ok(screen) => {
                self.calibration = Some(screen);
                self.status = "Sensing stopped for calibration previews".into();
            }
            Err(e) => self.status = e,
        }
    }
    fn can_set_center(&self, _now: Instant) -> bool {
        self.state.timeline.is_none()
            && !self.state.recording
            && !self.synthetic
            && self.space == Some(Space::Room)
            && (self.input_mode != InputMode::Cameras
                || self
                    .supervisor
                    .as_ref()
                    .is_some_and(|s| s.phase() == SourcePhase::Live))
    }
    fn begin_set_center(&mut self, now: Instant) {
        if !self.can_set_center(now) {
            self.status = "Set center needs a live room-space stream".into();
            return;
        }
        if self
            .last_packet_at
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1))
            || self
                .last_center_packet
                .as_ref()
                .is_none_or(|p| p.effective_people().len() != 1)
        {
            self.status = "Set center needs exactly one tracked person".into();
            return;
        }
        self.center_sampler = CenterSampler::new(self.center_countdown).unwrap();
        self.center_sampler
            .start(now.duration_since(self.clock_origin));
        self.status = "Stand at the desired center; sampling begins after the countdown".into();
    }
    fn finish_center_if_ready(&mut self) {
        if self.center_sampler.phase() != CenterPhase::Success {
            return;
        }
        let mean = self.center_sampler.mean().unwrap();
        let initial = self.state.engine.settings().initial_xz_m;
        self.set_center_offset(
            [initial[0] - mean[0], 0.0, initial[1] - mean[1]],
            format!(
                "Center set from pelvis ({:.2}, {:.2}) in room",
                mean[0], mean[1]
            ),
        );
        self.center_sampler = CenterSampler::new(self.center_countdown).unwrap();
    }
    /// Puts the taped tracking area (floor marks) in the middle of the volume floor.
    fn center_on_taped_area(&mut self) {
        let fit = locate_root()
            .and_then(|root| {
                fs::read(root.join("sensing/marks.json"))
                    .map_err(|e| format!("Cannot read sensing/marks.json: {e}"))
            })
            .and_then(|bytes| center_on_area(&bytes, self.state.engine.settings().volume_size_m));
        match fit {
            Ok(fit) => self.set_center_offset(fit.offset, fit.message()),
            Err(e) => self.status = e,
        }
    }
    fn set_center_offset(&mut self, offset: [f32; 3], message: String) {
        let mut settings = self.state.engine.settings().clone();
        settings.room_to_volume_m = Some(offset);
        settings.center_set_at_utc = Some(
            Command::new("date")
                .args(["-u", "+%Y-%m-%d %H:%M UTC"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|| utc_stamp()),
        );
        self.draft = settings.clone();
        match self.state.apply_settings(settings) {
            Ok(_) => {
                self.persist();
                self.status = message;
            }
            Err(e) => self.status = e,
        }
    }
    fn clear_center(&mut self) {
        let mut settings = self.state.engine.settings().clone();
        settings.room_to_volume_m = None;
        settings.center_set_at_utc = None;
        self.draft = settings.clone();
        match self.state.apply_settings(settings) {
            Ok(_) => {
                self.persist();
                self.status = "Center cleared; next room pose will align automatically".into();
            }
            Err(e) => self.status = e,
        }
    }
    fn transport_bar(&mut self, ui: &mut egui::Ui, now: Instant) {
        let timeline_width = (ui.ctx().content_rect().width() - 190.0).max(300.0);
        ui.horizontal(|ui| {
            let (seconds, duration) = if let Some(t) = &self.state.timeline {
                (t.step_index() as f64 / 60.0, t.duration_seconds())
            } else {
                let elapsed = if self.state.recording {
                    self.state
                        .engine
                        .step_index()
                        .saturating_sub(self.recording_start_step) as f64
                        / 60.0
                } else {
                    0.0
                };
                (elapsed, elapsed.max(1.0))
            };
            ui.monospace(format!(
                "{:02}:{:04.1}",
                (seconds / 60.0) as u32,
                seconds % 60.0
            ));
            let mut seek = seconds;
            let slider = ui
                .scope(|ui| {
                    ui.style_mut().spacing.slider_width = timeline_width;
                    ui.add(egui::Slider::new(&mut seek, 0.0..=duration).show_value(false))
                })
                .inner;
            if slider.changed() {
                if let Some(t) = &mut self.state.timeline {
                    if let Err(e) = t.seek_seconds(seek) {
                        self.status = e;
                    }
                }
            }
            if let Some(t) = &self.state.timeline {
                let max = t.take().steps.len().max(1) as f32;
                let track = slider.rect.shrink2(egui::vec2(7.0, 0.0));
                let marker_x = |step: usize| track.left() + track.width() * (step as f32 / max);
                if let (Some(start), Some(end)) =
                    (self.trail_markers.in_step, self.trail_markers.out_step)
                {
                    let span = egui::Rect::from_min_max(
                        egui::pos2(marker_x(start), track.bottom() - 5.0),
                        egui::pos2(marker_x(end), track.bottom() - 1.0),
                    );
                    ui.painter()
                        .rect_filled(span, 2.0, egui::Color32::from_rgb(30, 220, 220));
                }
                for (marker, color) in [
                    (self.trail_markers.in_step, egui::Color32::GREEN),
                    (self.trail_markers.out_step, egui::Color32::YELLOW),
                ] {
                    if let Some(step) = marker {
                        let x = marker_x(step);
                        ui.painter().line_segment(
                            [egui::pos2(x, track.top()), egui::pos2(x, track.bottom())],
                            egui::Stroke::new(2.0, color),
                        );
                    }
                }
            }
            ui.monospace(format!(
                "{:02}:{:04.1}",
                (duration / 60.0) as u32,
                duration % 60.0
            ));
        });
        if self.state.timeline.is_some() {
            ui.horizontal(|ui| {
                if ui.button("Set In").clicked() {
                    self.set_range_action(RangeAction::SetIn);
                }
                if ui.button("Set Out").clicked() {
                    self.set_range_action(RangeAction::SetOut);
                }
                if ui.button("Clear range").clicked() {
                    self.trail_markers.clear();
                    self.status = "Range cleared".into();
                }
                if let Some(t) = &self.state.timeline {
                    ui.monospace(self.trail_markers.describe(t.take().steps.len()));
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            let prior_tracking = self.tracking.clone();
            ui.label("Input:");
            egui::ComboBox::from_id_salt("input-mode")
                .selected_text(match self.input_mode { InputMode::Synthetic => "Synthetic dancer", InputMode::Cameras => "Cameras", InputMode::External => "External" })
                .show_ui(ui, |ui| {
                    for (mode, label) in [(InputMode::Synthetic, "Synthetic dancer"), (InputMode::Cameras, "Cameras"), (InputMode::External, "External")] {
                        if ui.selectable_label(self.input_mode == mode, label).clicked() { self.set_input_mode(mode); }
                    }
                });
            if self.input_mode == InputMode::Synthetic {
                ui.label("Dancers");
                ui.add(egui::Slider::new(&mut self.tracking.synthetic_count,1..=4));
            } else {
                let before = self.tracking.clone();
                ui.label("Tracking");
                ui.selectable_value(&mut self.tracking.mode, TrackingMode::Single, "Single");
                ui.selectable_value(&mut self.tracking.mode, TrackingMode::Multi, "Multi");
                if self.tracking.mode == TrackingMode::Multi {
                    ui.label("Max people");
                    ui.add(egui::Slider::new(&mut self.tracking.max_people,1..=4));
                }
                tolerance_combo(ui, "tolerance-input", &mut self.tracking.tolerance_px);
                if self.tracking.needs_restart(&before, self.input_mode == InputMode::Cameras &&
                    self.supervisor.as_ref().is_some_and(|s| matches!(s.phase(),SourcePhase::Preparing | SourcePhase::Live))) {
                    self.status = "Tracking changed; restarting sensing source".into();
                    self.start_cameras();
                }
            }
            if self.tracking != prior_tracking {
                if let Err(e)=self.tracking.save(&self.storage.tracking_settings()) { self.status=e; }
            }
            let mut open_calibration=false;
            let mut start_cameras=false;
            if self.input_mode == InputMode::Cameras {
                if let Some(s) = &mut self.supervisor {
                    for (label, selected) in [("A", &mut self.selected_a), ("B", &mut self.selected_b)] {
                        let empty = if label == "B" { "None (one camera)" } else { "Select" };
                        egui::ComboBox::from_id_salt(format!("camera-{label}"))
                            .selected_text(s.cameras().iter().find(|c| c.id == *selected).map(|c| c.name.as_str()).unwrap_or(if selected.is_empty() { empty } else { selected.as_str() }))
                            .show_ui(ui, |ui| {
                                if label == "B" { ui.selectable_value(selected, String::new(), "None (one camera)").on_hover_text("Track with camera A only: position from the feet on the floor; jumps read as moving away"); }
                                for c in s.cameras() { ui.selectable_value(selected, c.id.clone(), &c.name).on_hover_text(&c.id); }
                            });
                    }
                    if self.selected_b.is_empty() && !self.selected_a.is_empty() { ui.colored_label(egui::Color32::YELLOW, "one camera"); }
                    if ui.button("Refresh").clicked() { if let Err(e) = s.refresh() { self.status = e; } }
                    if ui.button("Start").clicked() { start_cameras=true; }
                    if ui.button("Stop").clicked() { s.stop(); }
                    if ui.button("Calibrate").clicked() { open_calibration=true; }
                    if !s.message().is_empty() { ui.label(format!("{:?}: {}", s.phase(), s.message())); }
                    if s.phase() == SourcePhase::Error {
                        egui::CollapsingHeader::new("Source log").default_open(true).show(ui, |ui| { ui.monospace(s.log_tail()); });
                    }
                    if self.status.contains("marks-example") && ui.button("Copy marks example").clicked() {
                        match locate_root().and_then(|r| copy_marks(&r)) { Ok(()) => self.status = "Copied sensing/marks.json; edit floor coordinates before calibration".into(), Err(e) => self.status = e }
                    }
                } else { ui.colored_label(egui::Color32::RED, "sensing/run-mac.sh missing"); }
            }
            if start_cameras { self.start_cameras(); }
            if open_calibration { self.open_calibration(); }
            let center_label=if self.center_sampler.phase()==CenterPhase::Error{"Retry center"}else{"Set center"};
            if ui.add_enabled(self.can_set_center(now),egui::Button::new(center_label)).clicked(){self.begin_set_center(now);}
            let phase = self.supervisor.as_ref().map(|s| s.phase()).unwrap_or(SourcePhase::Stopped);
            let color = match phase { SourcePhase::Live => egui::Color32::GREEN, SourcePhase::Error => egui::Color32::RED, SourcePhase::Preparing | SourcePhase::Calibrating => egui::Color32::YELLOW, _ => egui::Color32::GRAY };
            ui.colored_label(color, if self.input_mode == InputMode::Cameras { format!("{:?}", phase) } else if self.input_mode == InputMode::External { "External".into() } else { "Synthetic".into() });
            if self.input_mode == InputMode::Cameras {
                if let Some(fps) = self.supervisor.as_ref().and_then(|s| s.pair_fps()) { ui.label(format!("pair {fps:.1} fps")); }
                if let Some(w) = self.supervisor.as_ref().filter(|s| s.phase() == SourcePhase::Live).and_then(|s| s.warning()) { ui.colored_label(egui::Color32::from_rgb(255, 110, 100), w); }
            }
            if self.input_mode == InputMode::External { ui.label(format!("{} ({})", self.source, input_space_label(self.space))); }
            ui.label(format!("{:.1} packets/s  age {}  rejected {}", self.packet_rate, packet_age_label(self.last_packet_at.map(|t| now.duration_since(t))), self.rejected));
            ui.label(tracking_status(self.tracked_count,self.outside_count));
            let senders = self.receiver.as_ref().map_or(0, |r| r.active_senders(Duration::from_secs(2)));
            if senders > 1 {
                ui.colored_label(egui::Color32::from_rgb(255, 110, 100), format!("{senders} sensing processes are sending: an older one is still running and makes the view flicker. Quit the app and restart the Mac to stop it."));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let rec = if self.state.recording {
                egui::RichText::new("● REC").color(egui::Color32::RED)
            } else {
                egui::RichText::new("REC")
            };
            if ui
                .add_enabled(
                    self.state.transport_enabled(TransportAction::Record),
                    egui::Button::new(rec),
                )
                .clicked()
            {
                self.do_transport(TransportAction::Record);
            }
            for (label, action) in [
                ("|<", TransportAction::Start),
                ("<|", TransportAction::StepBack),
                (
                    if self.state.timeline.as_ref().is_some_and(|t| t.is_playing()) {
                        "PAUSE"
                    } else {
                        "PLAY"
                    },
                    TransportAction::PlayPause,
                ),
                ("STOP", TransportAction::Stop),
                ("|>", TransportAction::StepForward),
                (">|", TransportAction::End),
            ] {
                if ui
                    .add_enabled(
                        self.state.transport_enabled(action),
                        egui::Button::new(label),
                    )
                    .clicked()
                {
                    self.do_transport(action);
                }
            }
            if let Some(t) = &mut self.state.timeline {
                let mut speed = self.shuttle.speed();
                if ui
                    .add(egui::Slider::new(&mut speed, -8.0..=8.0).text("Shuttle"))
                    .changed()
                {
                    let _ = self.shuttle.set_speed(speed);
                    let _ = t.set_speed(speed);
                    if speed == 0.0 { t.pause() } else { t.play() }
                }
                ui.label(format!("{speed:.2}x"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Take:");
            egui::ComboBox::from_id_salt("take-select")
                .selected_text(if self.selected_take.is_empty() {
                    "Choose take"
                } else {
                    self.take_entries
                        .iter()
                        .find(|e| e.path.display().to_string() == self.selected_take)
                        .map(|e| e.label.as_str())
                        .unwrap_or(&self.selected_take)
                })
                .show_ui(ui, |ui| {
                    for e in &self.take_entries {
                        ui.selectable_value(
                            &mut self.selected_take,
                            e.path.display().to_string(),
                            &e.label,
                        );
                    }
                });
            if ui
                .add_enabled(!self.state.recording, egui::Button::new("Open"))
                .clicked()
                && !self.selected_take.is_empty()
            {
                self.open_take(PathBuf::from(&self.selected_take));
            }
            if ui.button("Refresh takes").clicked() {
                self.refresh_takes();
            }
            if !self.selected_take.is_empty() && ui.button("Show take").clicked() {
                self.open_external(&PathBuf::from(&self.selected_take), true);
            }
            if ui.button("Import old takes").clicked() {
                match locate_root().and_then(|root| import_old_takes(&root, self.storage.root())) {
                    Ok(counts) => {
                        self.refresh_takes();
                        self.status = format!(
                            "Imported {} old takes; skipped {} existing names",
                            counts.copied, counts.skipped
                        );
                    }
                    Err(e) => self.status = e,
                }
            }
            if ui.button("Live").clicked() {
                self.state.timeline = None;
            }
            ui.separator();
            ui.label("Export:");
            egui::ComboBox::from_id_salt("export-format")
                .selected_text(self.export_options.format.label())
                .show_ui(ui, |ui| {
                    for (f, label) in [
                        (Format::Ply, "PLY"),
                        (Format::Glb, "glTF"),
                        (Format::StlCubes, "STL cubes"),
                        (Format::StlSurface, "STL surface"),
                        (Format::FluidStl, "Fluid surface STL"),
                        (Format::FluidPly, "Fluid surface PLY"),
                        (Format::FluidGlb, "Fluid surface glTF"),
                        (Format::TrailStl, "Motion trail STL"),
                        (Format::TrailPly, "Motion trail PLY"),
                        (Format::TrailGlb, "Motion trail glTF"),
                    ] {
                        ui.selectable_value(&mut self.export_options.format, f, label);
                    }
                });
            if ui
                .add_enabled(self.export_rx.is_none(), egui::Button::new("Export"))
                .clicked()
            {
                self.start_export();
            }
            if let Some(e) = &self.export_error {
                ui.colored_label(egui::Color32::from_rgb(255, 120, 110), e);
            }
            if let Some(cancel) = &self.export_cancel {
                ui.label(format!(
                    "{}%",
                    self.export_progress.load(Ordering::Relaxed) / 10
                ));
                if ui.button("Cancel").clicked() {
                    cancel.store(true, Ordering::Relaxed);
                    self.status = "Cancelling trail export…".into();
                }
            }
            if let Some(path) = self
                .last_export
                .clone()
                .filter(|_| self.export_rx.is_none())
            {
                if ui.button("Show export").clicked() {
                    self.open_external(&path, true);
                }
            }
            ui.small("Export controls: left panel > Export");
        });
        if !self.selected_take.is_empty() {
            ui.small(format!("Selected take: {}", self.selected_take));
        }
        ui.label(&self.status);
    }
    fn export_options_ui(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.export_options.displaced_only, "Displaced only");
        let fluid_still = matches!(
            self.export_options.format,
            Format::FluidStl | Format::FluidPly | Format::FluidGlb
        );
        let trail = self.export_options.format.is_trail();
        if fluid_still || trail {
            if trail {
                if self.trail_options.style == TrailStyle::SweptVolume {
                    ui.small(
                        "Swept volume uses movement from In; Threshold is movement in metres.",
                    );
                }
                ui.horizontal(|ui| {
                    ui.label("Trail style:");
                    ui.selectable_value(
                        &mut self.trail_options.style,
                        TrailStyle::SweptVolume,
                        "Swept volume",
                    );
                    ui.selectable_value(
                        &mut self.trail_options.style,
                        TrailStyle::FlowLines,
                        "Flow lines",
                    );
                });
                ui.add(
                    egui::Slider::new(&mut self.trail_options.sample_every_steps, 1..=120)
                        .text("Sample every steps"),
                );
                if let Some(t) = &self.state.timeline {
                    let max = t.take().steps.len();
                    match self.trail_markers.range(max) {
                        Ok(_) => ui.label(format!("Range: {}", self.trail_markers.describe(max))),
                        Err(e) => ui.colored_label(egui::Color32::YELLOW, format!("Range: {e}")),
                    };
                    ui.horizontal(|ui| {
                        if ui.button("Set In here").clicked() {
                            self.set_range_action(RangeAction::SetIn);
                        }
                        if ui.button("Set Out here").clicked() {
                            self.set_range_action(RangeAction::SetOut);
                        }
                        if ui.button("Whole take").clicked() {
                            self.trail_markers.clear();
                            self.status = "Range: whole take".into();
                        }
                    });
                    ui.small("Move the timeline, then Set In / Set Out (keys I / O). No range: whole take.");
                } else {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        "Motion trail needs a take: choose it under Take, then Open",
                    );
                }
                if self.trail_options.style == TrailStyle::FlowLines {
                    ui.add(
                        egui::Slider::new(&mut self.trail_options.tube_radius_m, 0.001..=0.2)
                            .text("Tube radius (m)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.trail_options.path_threshold_m, 0.0..=1.0)
                            .text("Path movement (m)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.trail_options.max_paths, 1..=5000)
                            .text("Path cap"),
                    );
                    if self.preview.mesh().is_some() {
                        ui.small(format!(
                            "Paths dropped: {}",
                            self.preview_dropped.load(Ordering::Relaxed)
                        ));
                    }
                }
            }
            if fluid_still || self.trail_options.style == TrailStyle::SweptVolume {
                ui.add(
                    egui::Slider::new(&mut self.export_options.fluid.smoothness, 0.0..=1.0)
                        .text("Smoothness"),
                );
            }
            ui.checkbox(&mut self.preview_shape, "Preview shape");
            let spacing = self
                .state
                .timeline
                .as_ref()
                .map(|t| t.take().settings.spacing_m)
                .unwrap_or(self.state.engine.settings().spacing_m);
            if fluid_still || self.trail_options.style == TrailStyle::SweptVolume {
                let mut detail = self.export_options.fluid.detail_m.unwrap_or(spacing * 0.25);
                if ui
                    .add(egui::Slider::new(&mut detail, spacing * 0.1..=spacing).text("Detail (m)"))
                    .changed()
                {
                    self.export_options.fluid.detail_m = Some(detail);
                }
                ui.add(
                    egui::DragValue::new(&mut self.export_options.fluid.remove_below_m3)
                        .speed(0.00001)
                        .range(0.0..=1.0)
                        .prefix("Remove small pieces < ")
                        .suffix(" m³"),
                );
                ui.small(format!("Cell size: {:.3} m", detail));
            }
            if self.preview.is_busy() {
                ui.spinner();
                ui.small("Computing shape…");
            }
            if let Some(mesh) = self.preview.mesh() {
                ui.small(format!(
                    "Estimated triangles: {} (exact preview mesh)",
                    mesh.triangles.len()
                ));
            }
            if let Some(error) = self.preview.error() {
                ui.colored_label(egui::Color32::RED, error);
            }
        }
        if matches!(self.export_options.format, Format::Ply | Format::Glb) {
            ui.horizontal(|ui| {
                ui.label("Geometry:");
                ui.selectable_value(&mut self.export_options.geometry, Geometry::Cubes, "Cubes");
                ui.selectable_value(
                    &mut self.export_options.geometry,
                    Geometry::Points,
                    "Points",
                );
            });
            ui.small("Points are for point-cloud tools (Blender geometry nodes, CloudCompare); they do not preview in Quick Look.");
        }
        if !fluid_still && !trail {
            ui.checkbox(&mut self.export_options.blocky, "Blocky surface");
        }
        let spacing = self
            .state
            .timeline
            .as_ref()
            .map(|t| t.take().settings.spacing_m)
            .unwrap_or(self.state.engine.settings().spacing_m);
        let shown = self.export_options.ui_values(spacing);
        if self.export_options.displaced_only {
            metric_option(
                ui,
                "Threshold",
                &mut self.export_options.threshold_m,
                shown.threshold_m,
                spacing * 0.1,
            );
        }
        if !fluid_still && !trail {
            metric_option(
                ui,
                "Cube edge",
                &mut self.export_options.cube_edge_m,
                shown.cube_edge_m,
                spacing * 0.25,
            );
            metric_option(
                ui,
                "Surface radius",
                &mut self.export_options.surface_radius_m,
                shown.surface_radius_m,
                spacing * 1.5,
            );
            ui.add(egui::Slider::new(&mut self.export_options.iso_level, 0.0..=0.99).text("Iso"));
        }
        ui.label("Export folder:");
        let folder = match &self.export_folder.folder {
            Some(dir) => dir.display().to_string(),
            None => format!("{} (default)", self.storage.exports().display()),
        };
        ui.small(folder);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.folder_picker.is_none(),
                    egui::Button::new("Choose folder…"),
                )
                .clicked()
            {
                self.choose_export_folder();
            }
            if self.export_folder.folder.is_some() && ui.button("Default").clicked() {
                self.set_export_folder(None);
            }
        });
        ui.label("File name (optional, automatic when empty):");
        let mut shown = self.export_destination.display().to_owned();
        if ui.text_edit_singleline(&mut shown).changed() {
            self.export_destination.user_typed(&shown);
        }
    }
    /// Live camera thumbnails from sensing in the top-right corner of the view.
    fn draw_live_preview(&mut self, ui: &egui::Ui, view: egui::Rect) {
        let Some(preview) = &self.live_preview else {
            return;
        };
        for side in 0..2 {
            if let Some(frame) = preview.take(side) {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                match &mut self.live_textures[side] {
                    Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                    slot => {
                        *slot = Some(ui.ctx().load_texture(
                            format!("live-preview-{side}"),
                            image,
                            egui::TextureOptions::LINEAR,
                        ))
                    }
                }
            }
        }
        if !self.show_camera_preview {
            return;
        }
        let width = (view.width() * 0.28).clamp(160.0, 480.0);
        let mut top = view.top() + 44.0;
        for side in 0..2 {
            let fresh = preview
                .age(side)
                .is_some_and(|a| a < Duration::from_secs(2));
            let Some(texture) = self.live_textures[side].as_ref().filter(|_| fresh) else {
                continue;
            };
            let size = texture.size_vec2();
            let height = width * size.y / size.x.max(1.0);
            let rect = egui::Rect::from_min_size(
                egui::pos2(view.right() - width - 12.0, top),
                egui::vec2(width, height),
            );
            let painter = ui.painter();
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            painter.rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, egui::Color32::from_gray(160)),
                egui::StrokeKind::Outside,
            );
            painter.text(
                rect.left_top() + egui::vec2(6.0, 4.0),
                egui::Align2::LEFT_TOP,
                ["Camera A", "Camera B"][side],
                egui::FontId::proportional(14.0),
                egui::Color32::WHITE,
            );
            top += height + 8.0;
        }
        ui.ctx().request_repaint();
    }
    fn view_with_center_overlay(&mut self, ui: &mut egui::Ui, now: Instant) {
        let view = draw_view_controls(ui, &mut self.camera);
        self.draw_live_preview(ui, view);
        let mode = view_mode_label(self.state.timeline.as_ref(), &self.selected_take);
        ui.painter().text(
            view.left_top() + egui::vec2(12.0, 12.0),
            egui::Align2::LEFT_TOP,
            mode,
            egui::FontId::proportional(20.0),
            egui::Color32::WHITE,
        );
        let label = match self.center_sampler.phase() {
            CenterPhase::Countdown => Some(format!(
                "Set center in {}",
                self.center_sampler
                    .remaining(now.duration_since(self.clock_origin))
                    .as_secs_f32()
                    .ceil() as u32
            )),
            CenterPhase::Sampling => Some("Hold still: sampling pelvis".into()),
            _ => None,
        };
        if let Some(label) = label {
            ui.painter().text(
                view.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(44.0),
                egui::Color32::WHITE,
            );
        }
    }
    fn calibration_screen(&mut self, ui: &mut egui::Ui) {
        let mut close = false;
        let volume = self.state.engine.settings().volume_size_m;
        let screen = self.calibration.as_mut().unwrap();
        let n = screen.cameras();
        let live = screen
            .preview
            .as_ref()
            .is_some_and(|p| p.phase() == PreviewPhase::Live);
        // Row 1: the actions that move the calibration forward, and the tolerance.
        ui.horizontal(|ui| {
            ui.heading("Camera calibration");
            if ui.button("Back").clicked() {
                close = true;
            }
            ui.separator();
            if ui
                .add_enabled(
                    screen.clicks.can_calibrate(
                        screen
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.phase() == PreviewPhase::Live),
                    ) && screen.solve_rx.is_none(),
                    egui::Button::new("Calibrate"),
                )
                .clicked()
            {
                if let Err(e) = screen.solve() {
                    screen.status = e;
                }
            }
            if ui.button("Redo").clicked() {
                screen.reset_clicks();
            }
            if ui
                .add_enabled(screen.result.is_some(), egui::Button::new("Accept"))
                .clicked()
            {
                close = true;
            }
            ui.separator();
            let before = self.tracking.tolerance_px;
            tolerance_combo(ui, "tolerance-calibration", &mut self.tracking.tolerance_px);
            if self.tracking.tolerance_px != before {
                if let Err(e) = self.tracking.save(&self.storage.tracking_settings()) {
                    screen.status = e;
                }
            }
        });
        // Row 2: what to do next, in one line; a failure in its own red box.
        let mut failure = None;
        let next = if screen.solve_rx.is_some() {
            "Calibrating… keep the cameras still.".to_string()
        } else if let Some(results) = &screen.result {
            let (ok, verdict) = calibration_verdict(results, self.tracking.tolerance_px);
            if ok {
                format!("{verdict} Saved: press Accept, then Start the cameras to test.")
            } else {
                failure = Some(verdict);
                "Fix the points or the marks table, then press Calibrate again.".to_string()
            }
        } else {
            screen.clicks.next_step(live)
        };
        ui.colored_label(
            egui::Color32::from_rgb(120, 200, 255),
            egui::RichText::new(format!("Next: {next}")).strong(),
        );
        if let Some(verdict) = failure {
            egui::Frame::new()
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgb(255, 110, 100),
                ))
                .inner_margin(6.0)
                .corner_radius(4.0)
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 110, 100),
                        egui::RichText::new(format!("FAILED: {verdict}")).strong(),
                    );
                });
        }
        // Row 3: status in one small grey line; the full preview message on hover.
        let mut status = vec![screen.status.clone()];
        if let Some(preview) = &screen.preview {
            status.push(format!("previews {:?}", preview.phase()));
        }
        status.retain(|s| !s.is_empty());
        ui.label(egui::RichText::new(status.join(" · ")).small().weak())
            .on_hover_text(format!(
                "The running sensing source was stopped. Keep the cameras fixed while clicking the measured marks.{}",
                screen
                    .preview
                    .as_ref()
                    .map(|p| format!("\nPreviews: {}", p.message()))
                    .unwrap_or_default()
            ));
        // Lens step, folded away once every camera has one.
        let lens_done = screen.lens[..n].iter().all(|l| matches!(l, Some(Ok(_))));
        let lens_summary = (0..n)
            .map(|side| {
                let cam = ["A", "B"][side];
                match &screen.lens[side] {
                    Some(Ok(info)) => format!("{cam} {}", info.summary()),
                    Some(Err(_)) => format!("{cam} failed"),
                    None => format!("{cam} not measured"),
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        egui::CollapsingHeader::new(format!("Lens step (wide-angle cameras): {lens_summary}"))
            .id_salt("calibration-lens")
            .default_open(false)
            .open(screen.open_sections.then_some(true))
            .show(ui, |ui| {
                for side in 0..n {
                    if let Some(Err(e)) = &screen.lens[side] {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 110, 100),
                            format!("{} failed: {e}", ["A", "B"][side]),
                        );
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let capturing = screen.lens_capture.is_some();
                    if ui
                        .add_enabled(
                            screen.lens_rx.is_none(),
                            egui::Button::new(if capturing {
                                "Stop capturing"
                            } else {
                                "Capture board frames"
                            }),
                        )
                        .clicked()
                    {
                        screen.toggle_lens_capture();
                    }
                    ui.label(if n == 2 {
                        format!(
                            "frames A {} / B {}",
                            screen.lens_frames[0], screen.lens_frames[1]
                        )
                    } else {
                        format!("frames A {}", screen.lens_frames[0])
                    });
                    if ui
                        .add_enabled(
                            !capturing
                                && screen.lens_rx.is_none()
                                && screen.lens_frames[..n].iter().all(|&f| f > 0),
                            egui::Button::new(if screen.lens_rx.is_some() {
                                "Computing lens…"
                            } else {
                                "Compute lens"
                            }),
                        )
                        .clicked()
                    {
                        screen.compute_lens();
                    }
                    if ui
                        .add_enabled(
                            !capturing && screen.lens_rx.is_none(),
                            egui::Button::new("Delete frames"),
                        )
                        .clicked()
                    {
                        screen.delete_lens_frames();
                    }
                });
                if !lens_done {
                    ui.small("Print sensing/checkerboard-9x6-A3.pdf at 100 % and glue it flat; press Capture board frames; show the board to camera A for about 30 s (move slowly over the whole image, tilted and near/far), then to camera B; Stop; Compute lens; then click the marks and Calibrate.");
                }
            });
        // The camera images take the remaining height above the folded marks table.
        let reserve = if screen.marks_open || screen.open_sections {
            260.0
        } else {
            40.0
        };
        let image_height = (ui.available_height() - reserve - 70.0).max(200.0);
        ui.columns(n, |cols| {
            for side in 0..n {
                draw_calibration_preview(&mut cols[side], screen, side, image_height);
            }
        });
        let header = egui::CollapsingHeader::new(format!(
            "Marks table: {} marks in metres (mark 0 is the origin)",
            screen.clicks.marks.marks().len()
        ))
        .id_salt("calibration-marks-table")
        .default_open(false)
        .open(screen.open_sections.then_some(true))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                    if ui.button("Save marks").clicked() {
                        match screen
                            .clicks
                            .marks
                            .save(&screen.root.join("sensing/marks.json"))
                        {
                            Ok(()) => screen.status = "Marks saved".into(),
                            Err(e) => screen.status = e,
                        }
                    }
                    if ui.button("Add mark").clicked() {
                        screen.clicks.marks.add([0.0, 0.0, 0.0]);
                        screen.reset_clicks();
                    }
                    if ui
                        .button(format!(
                            "Marks from volume ({:.2} x {:.2} m)",
                            volume[0], volume[2]
                        ))
                        .on_hover_text("Replace the table with the 4 floor corners and 4 edge midpoints of the volume. Tape the floor at these positions.")
                        .clicked()
                    {
                        match MarksTable::from_volume(volume) {
                            Ok(marks) => {
                                screen.clicks.marks = marks;
                                screen.reset_clicks();
                                screen.status = format!(
                                    "Marks set from the volume floor {:.2} x {:.2} m; press Save marks to keep them",
                                    volume[0], volume[2]
                                );
                            }
                            Err(e) => screen.status = e,
                        }
                    }
            });
            ui.small("Editing marks clears clicks.");
            let mut edit: Option<(usize, [f32; 3])> = None;
            let mut action: Option<(usize, i32)> = None;
            let visible_marks = screen.clicks.marks.marks().to_vec();
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    for (i, p) in visible_marks.iter().copied().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{i}:"));
                            let mut next = p;
                            for axis in 0..3 {
                                ui.add(
                                    egui::DragValue::new(&mut next[axis])
                                        .speed(0.01)
                                        .prefix(["x ", "y ", "z "][axis])
                                        .suffix(" m"),
                                );
                            }
                            if next != p {
                                edit = Some((i, next));
                            }
                            if ui.small_button("Up").clicked() {
                                action = Some((i, -1));
                            }
                            if ui.small_button("Down").clicked() {
                                action = Some((i, 1));
                            }
                            if ui.small_button("Delete").clicked() {
                                action = Some((i, 0));
                            }
                            for side in 0..n {
                                let status = match screen.clicks.states(side).get(i) {
                                    Some(Click::Point(_)) => "set",
                                    Some(Click::Hidden) => "hidden",
                                    _ => "next",
                                };
                                ui.label(format!("{}:{status}", ["A", "B"][side]));
                                if ui
                                    .small_button(format!("Hide {}", ["A", "B"][side]))
                                    .clicked()
                                {
                                    if let Err(e) = screen.clicks.mark_hidden(side, i) {
                                        screen.status = e;
                                    }
                                }
                            }
                        });
                    }
                });
            if let Some((i, p)) = edit {
                let _ = screen.clicks.marks.set(i, p);
                screen.reset_clicks();
            }
            if let Some((i, direction)) = action {
                let result = match direction {
                    -1 if i > 0 => screen.clicks.marks.move_mark(i, i - 1),
                    1 if i + 1 < screen.clicks.marks.marks().len() => {
                        screen.clicks.marks.move_mark(i, i + 1)
                    }
                    0 => screen.clicks.marks.delete(i),
                    _ => Ok(()),
                };
                if let Err(e) = result {
                    screen.status = e;
                } else {
                    screen.reset_clicks();
                }
            }
        });
        screen.marks_open = header.body_returned.is_some();
        if close {
            self.calibration = None;
        }
    }
    /// The folder exports go to: the chosen one, or the data folder's `exports/` (created).
    fn export_dir(&self) -> Result<PathBuf, String> {
        match &self.export_folder.folder {
            None => self.storage.ensure_exports(),
            Some(dir) => resolve_export_dir(Some(dir), &self.storage.exports()),
        }
    }
    /// An export that could not start or failed: shown in red next to the Export button.
    fn fail_export(&mut self, e: String) {
        self.status = format!("Export failed: {e}");
        self.export_error = Some(e);
    }
    fn choose_export_folder(&mut self) {
        let start = self
            .export_dir()
            .ok()
            .filter(|d| d.is_dir())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        self.folder_picker = Some(FolderPicker::start(folder_picker_command(
            cfg!(target_os = "macos"),
            &start,
        )));
        self.status = "Choosing export folder…".into();
    }
    fn set_export_folder(&mut self, folder: Option<PathBuf>) {
        let next = ExportFolderSettings { folder };
        match next.save(&self.storage.export_settings()) {
            Ok(()) => {
                self.status = match &next.folder {
                    Some(dir) => format!("Export folder: {}", dir.display()),
                    None => format!(
                        "Export folder: {} (default)",
                        self.storage.exports().display()
                    ),
                };
                self.export_folder = next;
                self.export_destination.clear();
                self.export_error = None;
            }
            Err(e) => self.status = e,
        }
    }
    fn start_export(&mut self) {
        if self.export_rx.is_some() {
            return;
        }
        if self.export_options.format.is_trail() {
            self.start_trail_export();
            return;
        }
        let snapshot = self.state.snapshot();
        let options = self.export_options.clone();
        let dir = match self.export_dir() {
            Ok(dir) => dir,
            Err(e) => {
                self.fail_export(e);
                return;
            }
        };
        let name = if self.state.timeline.is_some() {
            PathBuf::from(&self.selected_take)
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or("take")
                .to_owned()
        } else {
            "live".to_owned()
        };
        let sec = self
            .state
            .timeline
            .as_ref()
            .map(|t| t.step_index() as f64 / 60.0)
            .unwrap_or(self.state.engine.step_index() as f64 / 60.0);
        let p = match self
            .export_destination
            .resolve(&dir, &name, sec, options.format)
        {
            Ok(path) => path,
            Err(e) => {
                self.fail_export(e);
                return;
            }
        };
        if let Some(parent) = p.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.fail_export(format!("Create export folder {}: {e}", parent.display()));
                return;
            }
        }
        self.export_destination.show_written(&p);
        self.last_export = Some(p.clone());
        let (tx, rx) = mpsc::channel();
        self.export_rx = Some(rx);
        self.export_error = None;
        self.status = "Exporting...".into();
        std::thread::spawn(move || {
            let result = export_to_path(&snapshot, &options, &p)
                .map(|(c, n)| export_status(options.format, c, n, &p));
            let _ = tx.send(result);
        });
    }
    fn start_trail_export(&mut self) {
        let Some(timeline) = &self.state.timeline else {
            self.fail_export("Open a take first (Take > Open) to export a motion trail".into());
            return;
        };
        let range = match self.trail_markers.range(timeline.take().steps.len()) {
            Ok(range) => range,
            Err(e) => {
                self.fail_export(e);
                return;
            }
        };
        if let Err(e) = self.trail_options.validate() {
            self.fail_export(e);
            return;
        }
        let take = timeline.take().clone();
        let dir = match self.export_dir() {
            Ok(dir) => dir,
            Err(e) => {
                self.fail_export(e);
                return;
            }
        };
        let name = PathBuf::from(&self.selected_take)
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("take")
            .to_owned();
        let format = self.export_options.format;
        let path = match self.export_destination.resolve_trail(
            &dir,
            &name,
            range,
            self.trail_options.style,
            format,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.fail_export(e);
                return;
            }
        };
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.fail_export(format!("Create export folder {}: {e}", parent.display()));
                return;
            }
        }
        let options = self.trail_options;
        let fluid = self.export_options.fluid;
        let selection = self.export_options.selection();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicUsize::new(0));
        self.export_cancel = Some(cancel.clone());
        self.export_progress = progress.clone();
        self.export_destination.show_written(&path);
        self.last_export = Some(path.clone());
        let (tx, rx) = mpsc::channel();
        self.export_rx = Some(rx);
        self.export_error = None;
        self.status = "Exporting motion trail…".into();
        std::thread::spawn(move || {
            let result = export_trail_to_path(
                &take,
                range,
                selection,
                fluid,
                options,
                format.extension(),
                &path,
                Some(&cancel),
                &progress,
            )
            .map(|(built, counts, size)| {
                format!(
                    "{}; {} samples, {} paths dropped",
                    export_status(format, counts, size, &path),
                    built.samples,
                    built.dropped
                )
            });
            let _ = tx.send(result);
        });
    }
    fn update_preview(&mut self, now: Instant) {
        if self.export_options.format.is_trail() {
            self.update_trail_preview(now);
            return;
        }
        if !matches!(
            self.export_options.format,
            Format::FluidStl | Format::FluidPly | Format::FluidGlb
        ) {
            if self.preview.key().is_some() {
                self.preview.clear();
            }
            return;
        }
        let step = self
            .state
            .timeline
            .as_ref()
            .map(|t| t.step_index())
            .unwrap_or(self.state.engine.step_index() / 60 * 60);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.selected_take.hash(&mut hasher);
        self.state.timeline.is_some().hash(&mut hasher);
        step.hash(&mut hasher);
        self.export_options.displaced_only.hash(&mut hasher);
        self.export_options
            .threshold_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .smoothness
            .to_bits()
            .hash(&mut hasher);
        self.export_options
            .fluid
            .detail_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .radius_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .remove_below_m3
            .to_bits()
            .hash(&mut hasher);
        let key = hasher.finish();
        if self.preview.key() != Some(key) {
            let snapshot = self.state.snapshot();
            let selection = self.export_options.selection();
            let options = self.export_options.fluid;
            let now_ms = now.duration_since(self.clock_origin).as_millis() as u64;
            self.preview.request(key, now_ms, move |cancel| {
                sbf_export::fluid::fluid_mesh_with_cancel(
                    &snapshot,
                    selection,
                    options,
                    Some(cancel),
                )
                .map_err(|e| e.to_string())
            });
        }
        self.preview
            .poll(now.duration_since(self.clock_origin).as_millis() as u64);
    }
    fn update_trail_preview(&mut self, now: Instant) {
        let Some(timeline) = &self.state.timeline else {
            if self.preview.key().is_some() {
                self.preview.clear();
            }
            return;
        };
        if !self.preview_shape {
            if self.preview.key().is_some() {
                self.preview.clear();
            }
            return;
        }
        let Ok(range) = self.trail_markers.range(timeline.take().steps.len()) else {
            if self.preview.key().is_some() {
                self.preview.clear();
            }
            return;
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        "trail".hash(&mut hasher);
        self.selected_take.hash(&mut hasher);
        range.in_step.hash(&mut hasher);
        range.out_step.hash(&mut hasher);
        self.trail_options.style.label().hash(&mut hasher);
        self.trail_options.sample_every_steps.hash(&mut hasher);
        self.trail_options.tube_radius_m.to_bits().hash(&mut hasher);
        self.trail_options
            .path_threshold_m
            .to_bits()
            .hash(&mut hasher);
        self.trail_options.max_paths.hash(&mut hasher);
        self.export_options.displaced_only.hash(&mut hasher);
        self.export_options
            .threshold_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .smoothness
            .to_bits()
            .hash(&mut hasher);
        self.export_options
            .fluid
            .detail_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .radius_m
            .map(f32::to_bits)
            .hash(&mut hasher);
        self.export_options
            .fluid
            .remove_below_m3
            .to_bits()
            .hash(&mut hasher);
        let key = hasher.finish();
        if self.preview.key() != Some(key) {
            let take = timeline.take().clone();
            let selection = self.export_options.selection();
            let fluid = self.export_options.fluid;
            let options = self.trail_options;
            let dropped = Arc::new(AtomicUsize::new(0));
            self.preview_dropped = dropped.clone();
            self.preview.request(
                key,
                now.duration_since(self.clock_origin).as_millis() as u64,
                move |cancel| {
                    let progress = AtomicUsize::new(0);
                    let built = trail_mesh(
                        &take,
                        range,
                        selection,
                        fluid,
                        options,
                        Some(cancel),
                        &progress,
                    )?;
                    dropped.store(built.dropped, Ordering::Relaxed);
                    Ok(built.mesh)
                },
            );
        }
        self.preview
            .poll(now.duration_since(self.clock_origin).as_millis() as u64);
    }
    fn frame(&mut self) {
        let now = Instant::now();
        if let Some(s) = &mut self.supervisor {
            s.poll();
        }
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.frames += 1;
        self.fps = if self.fps == 0.0 {
            1.0 / dt.max(0.001)
        } else {
            self.fps * 0.9 + 0.1 / dt.max(0.001)
        };
        if let Some(rx) = &self.export_rx {
            if let Ok(r) = rx.try_recv() {
                match r {
                    Ok(msg) => self.status = msg,
                    Err(e) => {
                        self.last_export = None;
                        self.fail_export(e);
                    }
                }
                self.export_rx = None;
                self.export_cancel = None;
            }
        }
        if let Some(r) = self.folder_picker.as_ref().and_then(|p| p.poll()) {
            self.folder_picker = None;
            match r {
                Ok(Some(dir)) => self.set_export_folder(Some(dir)),
                Ok(None) => self.status = "Export folder unchanged".into(),
                Err(e) => self.status = e,
            }
        }
        if let Some(r) = &self.receiver {
            if let Some(p) = r.take_latest() {
                self.center_sampler
                    .observe(now.duration_since(self.clock_origin), pelvis_xz(&p));
                if p.effective_people().len() != 1 {
                    self.center_sampler.reject_people_count();
                }
                self.tracked_count = p.effective_people().len();
                self.outside_count = p.outside;
                self.accepted += 1;
                self.source = p.source.clone();
                self.space = Some(p.space);
                self.last_packet_at = Some(now);
                self.last_center_packet = Some(p.clone());
                self.last_packet = Some(p);
            }
            let counts = r.rejection_counts();
            self.rejected = counts.iter().sum();
        }
        self.center_sampler
            .observe(now.duration_since(self.clock_origin), None);
        if self.center_sampler.phase() == CenterPhase::Error {
            self.status = self.center_sampler.message().into();
        }
        self.finish_center_if_ready();
        if let Some(calibration) = &mut self.calibration {
            calibration.poll(&self.egui_ctx);
        }
        if self.state.timeline.is_none() {
            let budget = sbf_app::step_budget(self.accum, dt);
            self.accum = budget.remaining_seconds;
            self.dropped_since_stats |= budget.dropped_time;
            let start = Instant::now();
            for _ in 0..budget.steps {
                if self.synthetic {
                    if let Err(e) = self.state.engine.step_synthetic_count(
                        self.state.engine.step_index() as f32 * FIXED_DT,
                        self.tracking.synthetic_count,
                    ) {
                        self.status = e;
                    }
                    self.tracked_count = self.tracking.synthetic_count as usize;
                    self.outside_count = 0;
                } else {
                    let p = self.last_packet.take();
                    if let Err(e) = self.state.engine.step_with_pose(p) {
                        self.rejected += 1;
                        self.last_reason = e.clone();
                        self.status = e;
                    }
                }
                self.sim_steps += 1;
            }
            self.sim_ms = start.elapsed().as_secs_f32() * 1000.0;
        } else if let Some(t) = &mut self.state.timeline {
            if let Err(e) = t.advance(dt as f64) {
                self.status = e;
            }
        }
        self.update_preview(now);
        if now.duration_since(self.stats_at) >= Duration::from_secs(1) {
            let secs = now.duration_since(self.stats_at).as_secs_f32();
            self.packet_rate = (self.accepted - self.last_stats_packets) as f32 / secs;
            self.sim_ratio = self.sim_steps as f32 * FIXED_DT / secs;
            self.behind = self.state.timeline.is_none()
                && (self.dropped_since_stats || self.sim_ratio < 0.95);
            self.dropped_since_stats = false;
            self.sim_steps = 0;
            self.last_stats_packets = self.accepted;
            self.stats_at = now;
            eprintln!(
                "fps={:.1} sim_ms={:.2} render_ms={:.2} sim_ratio={:.2} dots={} packets_per_s={:.1}",
                self.frames as f32 / secs,
                self.sim_ms,
                self.render_ms,
                self.sim_ratio,
                self.state.engine.lattice().rest().len(),
                self.packet_rate
            );
            self.frames = 0;
        }
        let window = self.window.as_ref().unwrap().clone();
        let input = self.egui_state.as_mut().unwrap().take_egui_input(&window);
        let ctx = self.egui_ctx.clone();
        let mut output = ctx.run_ui(input, |ui| {
            egui::Panel::bottom("transport")
                .min_size(150.0)
                .show(ui, |ui| self.transport_bar(ui, now));
            egui::Panel::left("controls")
                .default_size(340.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.panels(ui, now, None));
                });
            if self.calibration.is_some() {
                egui::CentralPanel::default().show(ui, |ui| self.calibration_screen(ui));
            } else {
                egui::CentralPanel::no_frame()
                    .show(ui, |ui| self.view_with_center_overlay(ui, now));
            }
        });
        self.egui_state
            .as_mut()
            .unwrap()
            .handle_platform_output(&window, output.platform_output);
        let scale = window.scale_factor() as f32;
        let jobs = ctx.tessellate(output.shapes, scale);
        let area = if self.tracking.show_area {
            self.area_outline().unwrap_or_default()
        } else {
            Vec::new()
        };
        let r = self.renderer.as_mut().unwrap();
        r.set_preview_mesh(
            self.preview.generation(),
            if self.preview_shape {
                self.preview.mesh()
            } else {
                None
            },
        );
        let ui = self.egui_renderer.as_mut().unwrap();
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                ui.update_texture(&r.device, &r.queue, *id, delta);
            }
        }
        let size = window.inner_size();
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.width, size.height],
            pixels_per_point: scale,
        };
        let (lat, caps, settings) = if let Some(t) = &self.state.timeline {
            (t.lattice(), t.influencers(), &t.take().settings)
        } else {
            (
                self.state.engine.lattice(),
                self.state.engine.influencers(),
                self.state.engine.settings(),
            )
        };
        let dots = render::dots(lat);
        let caps = if self.show_dancer { caps } else { &[] };
        let colored = if self.show_dancer {
            self.state
                .timeline
                .as_ref()
                .map(|t| t.colored_influencers())
                .unwrap_or_else(|| self.state.engine.colored_influencers())
        } else {
            &[]
        };
        r.set_overlays(colored, area);
        match self.surface.as_ref().unwrap().get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                self.render_ms = r.draw(
                    &view,
                    &dots,
                    caps,
                    settings.volume_size_m,
                    settings.initial_xz_m,
                    self.camera,
                    self.style,
                    Some((ui, &jobs, &screen)),
                ) as f32;
                r.queue.present(frame);
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => self
                .surface
                .as_ref()
                .unwrap()
                .configure(&r.device, self.config.as_ref().unwrap()),
            other => eprintln!("surface: {other:?}"),
        }
        for id in &output.textures_delta.free {
            ui.free_texture(id);
        }
        output.textures_delta.clear();
    }
    fn panels(&mut self, ui: &mut egui::Ui, _now: Instant, expand: Option<&str>) {
        ui.heading("SpaceBodyFlow");
        ui.label(&self.status);
        if self.state.timeline.is_none() && self.behind {
            ui.colored_label(egui::Color32::YELLOW, format!("Simulation slower than real time ({:.0}%); recorded takes play faster than reality", self.sim_ratio * 100.0));
        }
        section(
            ui,
            "Volume",
            expand == Some("all") || expand == Some("Volume"),
            |ui| {
                for i in 0..3 {
                    ui.add(
                        egui::DragValue::new(&mut self.draft.volume_size_m[i])
                            .speed(0.1)
                            .prefix(["W ", "H ", "D "][i])
                            .suffix(" m"),
                    );
                }
                ui.add(
                    egui::DragValue::new(&mut self.draft.spacing_m)
                        .speed(0.01)
                        .prefix("Spacing ")
                        .suffix(" m"),
                );
                ui.label(format!(
                    "Dots: {}",
                    self.draft
                        .validate()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|e| e)
                ));
                if ui.button("Apply volume").clicked() {
                    self.apply();
                }
                if self.draft.volume_size_m != self.state.engine.settings().volume_size_m
                    || self.draft.spacing_m != self.state.engine.settings().spacing_m
                {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        "Changed; press Apply volume to use and save it",
                    );
                }
                if let Some(e) = &self.apply_error {
                    ui.colored_label(egui::Color32::from_rgb(255, 110, 100), e);
                }
            },
        );
        section(
            ui,
            "Dancer",
            expand == Some("all") || expand == Some("Dancer"),
            |ui| {
                for i in 0..2 {
                    ui.add(
                        egui::DragValue::new(&mut self.draft.initial_xz_m[i])
                            .speed(0.05)
                            .prefix(["X ", "Z "][i])
                            .suffix(" m"),
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.draft.placement == PlacementMode::Free, "Free")
                        .clicked()
                    {
                        if let Err(e) = self.state.free_allowed(self.space) {
                            self.status = e;
                        } else {
                            self.draft.placement = PlacementMode::Free;
                            self.apply();
                        }
                    }
                    if ui
                        .selectable_label(self.draft.placement == PlacementMode::Locked, "Locked")
                        .clicked()
                    {
                        self.draft.placement = PlacementMode::Locked;
                        self.apply();
                        if self.state.engine.settings().placement != PlacementMode::Locked {
                            self.draft.placement = self.state.engine.settings().placement;
                        }
                    }
                });
                if self.space == Some(Space::Camera) {
                    ui.label("camera space requires Locked placement");
                }
                if ui.button("Apply position").clicked() {
                    self.apply();
                }
                if ui.button("Align").clicked() {
                    if let Some(p) = &self.last_center_packet {
                        if let Err(e) = self.state.engine.align(p) {
                            self.status = e;
                        }
                    } else {
                        self.status = "No current pose to align".into();
                    }
                }
                ui.add(egui::Slider::new(&mut self.center_countdown, 0..=10).text("Countdown s"));
                if ui
                    .add_enabled(
                        self.can_set_center(Instant::now()),
                        egui::Button::new(if self.center_sampler.phase() == CenterPhase::Error {
                            "Retry set center"
                        } else {
                            "Set center from dancer"
                        }),
                    )
                    .clicked()
                {
                    self.begin_set_center(Instant::now());
                }
                if ui
                    .button("Center on taped area")
                    .on_hover_text(
                        "Move the volume so the taped floor area (calibration marks) sits in its middle",
                    )
                    .clicked()
                {
                    self.center_on_taped_area();
                }
                if self.state.engine.settings().room_to_volume_m.is_some()
                    && ui.button("Clear center").clicked()
                {
                    self.clear_center();
                }
                if let Some(offset) = self.state.engine.settings().room_to_volume_m {
                    let initial = self.state.engine.settings().initial_xz_m;
                    ui.label(format!(
                        "Center set {}",
                        self.state
                            .engine
                            .settings()
                            .center_set_at_utc
                            .as_deref()
                            .unwrap_or("time unknown")
                    ));
                    ui.label(format!(
                        "Pelvis {:.2}, {:.2} m in room",
                        initial[0] - offset[0],
                        initial[1] - offset[2]
                    ));
                } else {
                    ui.label("Center: automatic (first pose)");
                }
                ui.label(format!(
                    "Position: {}",
                    dancer_position_label(
                        self.state
                            .timeline
                            .as_ref()
                            .and_then(|t| t.dancer_position())
                            .or_else(|| self.state.engine.dancer_position())
                    )
                ));
                let positions = self
                    .state
                    .timeline
                    .as_ref()
                    .map(|t| t.dancer_positions())
                    .unwrap_or_else(|| self.state.engine.dancer_positions());
                for (id, pos) in positions {
                    ui.label(format!(
                        "Person {id}: {:.2}, {:.2}, {:.2} m",
                        pos[0], pos[1], pos[2]
                    ));
                }
            },
        );
        section(
            ui,
            "Simulation",
            expand == Some("all") || expand == Some("Simulation"),
            |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.draft.mode, SimMode::Bounce, "Bounce");
                    ui.selectable_value(&mut self.draft.mode, SimMode::Persist, "Persist");
                });
                ui.add(egui::DragValue::new(&mut self.draft.sensitivity).prefix("Sensitivity "));
                ui.add(egui::DragValue::new(&mut self.draft.stiffness).prefix("Stiffness "));
                ui.add(egui::DragValue::new(&mut self.draft.damping).prefix("Damping "));
                ui.add(
                    egui::Slider::new(&mut self.draft.restitution, 0.0..=1.0).text("Restitution"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.draft.influence_radius_m)
                        .prefix("Radius ")
                        .suffix(" m"),
                );
                if ui.button("Apply simulation").clicked() {
                    self.apply();
                }
                if ui.button("Reset dots").clicked() {
                    self.status = match self.state.reset_dots() {
                        Ok(()) => "Dots reset to rest".into(),
                        Err(e) => e,
                    };
                }
            },
        );
        section(
            ui,
            "Display",
            expand == Some("all") || expand == Some("Display"),
            |ui| {
                ui.checkbox(&mut self.show_dancer, "Show dancer");
                ui.checkbox(&mut self.show_camera_preview, "Camera preview")
                    .on_hover_text(
                        "Live camera images with the detected skeleton, while the cameras run",
                    );
                if ui
                    .checkbox(&mut self.tracking.show_area, "Tracking area")
                    .changed()
                {
                    if let Err(e) = self.tracking.save(&self.storage.tracking_settings()) {
                        self.status = e;
                    }
                }
                if self.tracking.show_area {
                    if let Err(hint) = self.area_outline() {
                        ui.small(hint);
                    }
                }
                if ui.button("Reset view").clicked() {
                    self.camera = Camera::default();
                }
                ui.add(egui::Slider::new(&mut self.style.dot_size, 0.4..=2.5).text("Dot size"));
                ui.add(
                    egui::Slider::new(&mut self.style.rest_opacity, 0.0..=0.2).text("Rest opacity"),
                );
            },
        );
        section(
            ui,
            "Export",
            expand == Some("all") || expand == Some("Export"),
            |ui| self.export_options_ui(ui),
        );
        section(
            ui,
            "Settings",
            expand == Some("all") || expand == Some("Settings"),
            |ui| {
                ui.label("Data folder");
                ui.small(self.storage.root().display().to_string());
                ui.text_edit_singleline(&mut self.data_folder_draft);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.storage.overridden(),
                            egui::Button::new("Apply data folder"),
                        )
                        .clicked()
                    {
                        self.apply_data_folder();
                    }
                    if ui
                        .button(if cfg!(target_os = "macos") {
                            "Open in Finder"
                        } else {
                            "Open folder"
                        })
                        .clicked()
                    {
                        let path = self.storage.root().to_path_buf();
                        self.open_external(&path, false);
                    }
                });
                if self.storage.overridden() {
                    ui.small("SBF_DATA_DIR controls this folder for this run");
                }
                ui.small(
                    "Camera marks and calibration remain in sensing/ in this repository checkout.",
                );
                ui.separator();
                ui.label("Pose listen address");
                ui.text_edit_singleline(&mut self.draft.pose_listen_addr);
                if ui.button("Apply listen address").clicked() {
                    self.receiver = None;
                    match UdpPoseReceiver::bind(&self.draft.pose_listen_addr) {
                        Ok(r) => {
                            self.receiver = Some(r);
                            self.apply();
                        }
                        Err(e) => self.status = e,
                    }
                }
                if ui.button("Reset to defaults").clicked() {
                    self.draft = Settings::default();
                    self.apply();
                }
                if ui.button("Save settings").clicked() {
                    self.persist();
                }
            },
        );
        ui.label(format!(
            "FPS {:.1} sim {:.2} ms render {:.2} ms",
            self.fps, self.sim_ms, self.render_ms
        ));
    }
}
/// Calibration tolerance presets; a combo (not a drag) so sensing restarts once per change.
fn tolerance_combo(ui: &mut egui::Ui, id: &str, tolerance: &mut f32) {
    let label = |t: f32| {
        if t <= 5.0 {
            "Tolerance 5 px (normal)".to_string()
        } else {
            format!("Tolerance {t:.0} px (quick test)")
        }
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*tolerance))
        .show_ui(ui, |ui| {
            for t in [5.0, 10.0, 20.0, 30.0, 50.0] {
                ui.selectable_value(tolerance, t, label(t));
            }
        })
        .response
        .on_hover_text("Accepted calibration error. 5 px is normal. Higher lets you test tracking with a poor calibration; positions are less accurate.");
    if *tolerance > 5.0 {
        ui.colored_label(egui::Color32::YELLOW, "test tolerance");
    }
}
fn draw_calibration_preview(
    ui: &mut egui::Ui,
    screen: &mut CalibrationUi,
    side: usize,
    max_height: f32,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{}: {}", ["A", "B"][side], screen.names[side])).strong(),
        );
        if ui.button("Undo").clicked() {
            screen.clicks.undo(side);
        }
        if ui.button("Clear").clicked() {
            screen.clicks.clear(side);
        }
        ui.add(egui::Slider::new(&mut screen.zoom[side], 1.0..=8.0).text("Zoom"));
    });
    let hint = "Click a point to select it for fine-tuning: arrows move 1 px (Shift: 10 px), click or drag to move it, Esc deselects. Hold Shift and scroll or pinch to zoom (centred on the selected point).";
    if screen
        .selected
        .is_some_and(|(s, i)| s == side && screen.clicks.point(side, i).is_none())
    {
        screen.selected = None; // the point was undone or cleared
    }
    let selected = screen.selected.filter(|(s, _)| *s == side).map(|(_, i)| i);
    if let Some(i) = selected {
        let p = screen.clicks.point(side, i).unwrap_or([0.0, 0.0]);
        ui.horizontal(|ui| {
            ui.colored_label(
                egui::Color32::YELLOW,
                format!("Selected mark {i} at x {:.1}, y {:.1} px", p[0], p[1]),
            );
            if ui.small_button("Deselect").clicked() {
                screen.selected = None;
            }
        });
    } else if let Some(i) = screen.clicks.next_index(side) {
        let mark = screen.clicks.marks.marks()[i];
        ui.horizontal(|ui| {
            ui.label(format!(
                "Click mark {i} (x {:.2}, y {:.2}, z {:.2})",
                mark[0], mark[1], mark[2]
            ));
            if ui
                .small_button("Not visible")
                .on_hover_text("This camera cannot see the mark; skip it")
                .clicked()
            {
                if let Err(e) = screen.clicks.mark_hidden(side, i) {
                    screen.status = e;
                }
            }
        });
    } else {
        ui.horizontal(|ui| {
            ui.label("All marks assigned");
            if let Some(result) = screen.result.as_ref().and_then(|r| r.get(side)) {
                let errors = result
                    .mark_indices
                    .iter()
                    .zip(&result.reprojection_errors_px)
                    .map(|(mark, error)| format!("Mark {mark}: {error:.2} px"))
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.colored_label(
                    result.rms_color(),
                    format!(
                        "RMS {:.2} px, worst mark {}",
                        result.rms_px, result.worst_mark
                    ),
                )
                .on_hover_text(format!("FOV {:.1}°\n{errors}", result.fov_used_degrees));
            }
        });
    }
    let source = screen.sizes[side];
    let width = ui.available_width().max(100.0);
    let height = (width * source[1].max(1) as f32 / source[0].max(1) as f32)
        .min(max_height)
        .clamp(200.0, 720.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());
    let response = response.on_hover_text(hint);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, egui::Color32::from_gray(22));
    let focus = selected.and_then(|i| screen.clicks.point(side, i));
    let (scale, offset) = preview_transform(
        [rect.width(), rect.height()],
        source,
        screen.zoom[side],
        focus,
    );
    let image_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(offset[0], offset[1]),
        egui::vec2(source[0] as f32 * scale, source[1] as f32 * scale),
    );
    if let Some(texture) = &screen.textures[side] {
        painter.image(
            texture.id(),
            image_rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Preparing preview...",
            egui::FontId::proportional(18.0),
            egui::Color32::GRAY,
        );
    }
    screen.zoom[side] = apply_preview_zoom(ui.ctx(), response.hovered(), screen.zoom[side]);
    let to_screen = |p: [f32; 2]| image_rect.min + egui::vec2(p[0] * scale, p[1] * scale);
    let on_screen: Vec<Option<[f32; 2]>> = (0..screen.clicks.states(side).len())
        .map(|i| {
            screen.clicks.point(side, i).map(|p| {
                let q = to_screen(p);
                [q.x, q.y]
            })
        })
        .collect();
    if response.drag_started() {
        if let Some(pos) = response.interact_pointer_pos() {
            screen.dragging[side] = pick_point(&on_screen, [pos.x, pos.y], 14.0);
            if let Some(i) = screen.dragging[side] {
                screen.selected = Some((side, i));
            }
        }
    }
    if response.dragged() {
        if let (Some(i), Some(pos)) = (screen.dragging[side], response.interact_pointer_pos()) {
            let p = [
                ((pos.x - image_rect.min.x) / scale).clamp(0.0, source[0] as f32),
                ((pos.y - image_rect.min.y) / scale).clamp(0.0, source[1] as f32),
            ];
            let _ = screen.clicks.adjust(side, i, p);
        }
    }
    if response.drag_stopped() {
        screen.dragging[side] = None;
    }
    if response.clicked() {
        if let Some(pos) = response
            .interact_pointer_pos()
            .filter(|p| image_rect.contains(*p))
        {
            let p = [
                (pos.x - image_rect.min.x) / scale,
                (pos.y - image_rect.min.y) / scale,
            ];
            if let Some(i) = pick_point(&on_screen, [pos.x, pos.y], 14.0) {
                // Clicking an existing point selects it for fine-tuning.
                screen.selected = Some((side, i));
            } else if let Some(i) = selected {
                let _ = screen.clicks.adjust(side, i, p);
            } else if screen.result.is_none() {
                if let Err(e) = screen.clicks.click(side, p) {
                    screen.status = e;
                }
            }
        }
    }
    if let Some(i) = selected {
        let (dir, coarse, escape) = ui.input(|input| {
            let mut d = [0, 0];
            if input.key_pressed(egui::Key::ArrowLeft) {
                d[0] -= 1;
            }
            if input.key_pressed(egui::Key::ArrowRight) {
                d[0] += 1;
            }
            if input.key_pressed(egui::Key::ArrowUp) {
                d[1] -= 1;
            }
            if input.key_pressed(egui::Key::ArrowDown) {
                d[1] += 1;
            }
            (
                d,
                input.modifiers.shift,
                input.key_pressed(egui::Key::Escape),
            )
        });
        if escape {
            screen.selected = None;
        } else if dir != [0, 0] && !ui.ctx().text_edit_focused() {
            if let Some(p) = screen.clicks.point(side, i) {
                let _ = screen.clicks.adjust(side, i, nudge(p, dir, coarse, source));
            }
        }
    }
    for (i, state) in screen.clicks.states(side).iter().enumerate() {
        if let Click::Point(point) = state {
            let pos = to_screen(*point);
            let worst = screen
                .result
                .as_ref()
                .and_then(|results| results.iter().find(|r| r.camera_id == screen.ids[side]))
                .is_some_and(|r| r.worst_mark == i);
            painter.circle_filled(
                pos,
                5.0,
                if worst {
                    egui::Color32::RED
                } else {
                    egui::Color32::GREEN
                },
            );
            if selected == Some(i) {
                painter.circle_stroke(pos, 11.0, egui::Stroke::new(2.0, egui::Color32::YELLOW));
                painter.line_segment(
                    [pos - egui::vec2(18.0, 0.0), pos + egui::vec2(18.0, 0.0)],
                    egui::Stroke::new(1.0, egui::Color32::YELLOW),
                );
                painter.line_segment(
                    [pos - egui::vec2(0.0, 18.0), pos + egui::vec2(0.0, 18.0)],
                    egui::Stroke::new(1.0, egui::Color32::YELLOW),
                );
            }
            painter.text(
                pos + egui::vec2(8.0, -8.0),
                egui::Align2::LEFT_CENTER,
                i.to_string(),
                egui::FontId::proportional(16.0),
                egui::Color32::WHITE,
            );
        }
    }
    if let Some(result) = screen
        .result
        .as_ref()
        .and_then(|results| results.iter().find(|r| r.camera_id == screen.ids[side]))
    {
        for (i, p) in result
            .mark_indices
            .iter()
            .zip(&result.reprojected_points_px)
        {
            let pos = to_screen(*p);
            let color = if *i == result.worst_mark {
                egui::Color32::RED
            } else {
                egui::Color32::YELLOW
            };
            painter.line_segment(
                [pos - egui::vec2(6.0, 0.0), pos + egui::vec2(6.0, 0.0)],
                egui::Stroke::new(2.0, color),
            );
            painter.line_segment(
                [pos - egui::vec2(0.0, 6.0), pos + egui::vec2(0.0, 6.0)],
                egui::Stroke::new(2.0, color),
            );
        }
    }
}
impl ApplicationHandler for App {
    /// Cmd-Q on macOS ends the event loop without CloseRequested; stop sensing here too, or it
    /// keeps running in its own process group after the app is gone.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(s) = &mut self.supervisor {
            s.stop();
        }
        self.calibration = None;
    }
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("SpaceBodyFlow")
                    .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0)),
            )
            .unwrap(),
        );
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: if cfg!(target_os = "macos") {
                wgpu::Backends::METAL
            } else {
                wgpu::Backends::VULKAN
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(window.clone()).unwrap();
        let dots = render::dots(self.state.engine.lattice());
        let renderer = pollster::block_on(Renderer::from_instance(
            instance,
            size.width,
            size.height,
            &dots,
            Some(&surface),
        ))
        .unwrap();
        let config = surface
            .get_default_config(&renderer.adapter, size.width, size.height)
            .unwrap();
        let config = wgpu::SurfaceConfiguration {
            format: renderer.format,
            ..config
        };
        surface.configure(&renderer.device, &config);
        let es = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let er = egui_wgpu::Renderer::new(&renderer.device, config.format, Default::default());
        self.window = Some(window);
        self.surface = Some(surface);
        self.config = Some(config);
        self.renderer = Some(renderer);
        self.egui_state = Some(es);
        self.egui_renderer = Some(er);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let WindowEvent::CloseRequested = event {
            if let Some(s) = &mut self.supervisor {
                s.stop();
            }
            self.calibration = None;
            el.exit();
            return;
        }
        let Some(window) = &self.window else { return };
        let response = self
            .egui_state
            .as_mut()
            .unwrap()
            .on_window_event(window, &event);
        match &event {
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                if let (Some(r), Some(s), Some(c)) =
                    (&mut self.renderer, &self.surface, &mut self.config)
                {
                    r.resize(size.width, size.height);
                    c.width = size.width;
                    c.height = size.height;
                    s.configure(&r.device, c);
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            // I / O set the trail range even while a slider or button holds egui focus;
            // only a text field being edited keeps them.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed
                && response.consumed
                && !self.egui_ctx.text_edit_focused()
                && matches!(&event.logical_key, Key::Character(s)
                    if s.chars().next().and_then(|c| range_key_action(c, false)).is_some()) =>
            {
                if let Key::Character(s) = &event.logical_key {
                    if let Some(action) = s.chars().next().and_then(|c| range_key_action(c, false))
                    {
                        self.set_range_action(action);
                    }
                }
            }
            _ if response.consumed => {}
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.egui_ctx.egui_wants_keyboard_input() {
                    return;
                }
                if event.logical_key == Key::Named(NamedKey::Space) {
                    if let Some(action) = key_action(TransportKey::Space, false) {
                        self.do_transport(action);
                    }
                }
                if let Key::Character(s) = &event.logical_key {
                    if let Some(c) = s.chars().next() {
                        if let Some(action) = range_key_action(c, false) {
                            self.set_range_action(action);
                        }
                        if c.eq_ignore_ascii_case(&'r') {
                            if let Some(action) = key_action(TransportKey::R, false) {
                                self.do_transport(action);
                            }
                        }
                        if "jkl".contains(c) {
                            self.shuttle.key(c);
                            if let Some(t) = &mut self.state.timeline {
                                let _ = t.set_speed(self.shuttle.speed());
                                if c == 'k' { t.pause() } else { t.play() }
                            }
                        }
                        match c {
                            '+' | '=' => self.camera.apply(ViewGesture::Zoom(1.0)),
                            '-' => self.camera.apply(ViewGesture::Zoom(-1.0)),
                            'f' | 'F' => self.camera = Camera::default(),
                            _ => {}
                        }
                    }
                }
                if let Key::Named(key) = &event.logical_key {
                    let gesture = match key {
                        NamedKey::ArrowLeft => Some(ViewGesture::Orbit { dx: -12.0, dy: 0.0 }),
                        NamedKey::ArrowRight => Some(ViewGesture::Orbit { dx: 12.0, dy: 0.0 }),
                        NamedKey::ArrowUp => Some(ViewGesture::Orbit { dx: 0.0, dy: -12.0 }),
                        NamedKey::ArrowDown => Some(ViewGesture::Orbit { dx: 0.0, dy: 12.0 }),
                        _ => None,
                    };
                    if let Some(g) = gesture {
                        self.camera.apply(g);
                    }
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            let next = self.last_frame + Duration::from_nanos(16_666_667);
            if Instant::now() >= next {
                w.request_redraw()
            } else {
                el.set_control_flow(ControlFlow::WaitUntil(next));
            }
        }
    }
}
