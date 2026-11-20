mod render;
use render::{Camera, DotStyle, Renderer};
use sbf_app::{
    AppState, ExportOptions, Format, Shuttle, TakeEntry, TransportAction, TransportKey,
    ViewGesture, dancer_position_label, default_export_path, export_to_path, input_space_label,
    key_action, list_takes, load_settings, packet_age_label, save_settings,
    sensing::{SensingSupervisor, SourcePhase, copy_marks, locate_root},
    take_label,
};
use sbf_core::{
    pose::{Joint, Packet, Space, UdpPoseReceiver},
    settings::{FIXED_DT, PlacementMode, Settings, SimMode},
};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--screenshot" {
        return screenshots(PathBuf::from(&args[2]));
    }
    let mut cam_a = None;
    let mut cam_b = None;
    let mut spacing = None;
    let mut i = 1;
    while i < args.len() {
        if i + 1 >= args.len() {
            return Err(format!("{} needs a value", args[i]));
        }
        match args[i].as_str() {
            "--cam-a" => cam_a = Some(args[i + 1].clone()),
            "--cam-b" => cam_b = Some(args[i + 1].clone()),
            "--spacing" => {
                spacing = Some(args[i + 1].parse::<f32>().map_err(|_| "invalid spacing")?)
            }
            _ => return Err(format!("Unknown option: {}", args[i])),
        }
        i += 2;
    }
    if cam_a.is_some() != cam_b.is_some() {
        return Err("Both --cam-a and --cam-b are required".into());
    }
    let (mut settings, message) = load_settings(&PathBuf::from("settings.json"));
    if let Some(spacing) = spacing {
        settings.spacing_m = spacing;
        settings.validate()?;
    }
    let state = AppState::new(settings)?;
    let mut app = App::new(state);
    if let (Some(a), Some(b)) = (cam_a, cam_b) {
        app.selected_a = a;
        app.selected_b = b;
        app.set_input_mode(InputMode::Cameras);
        app.start_cameras();
    }
    if let Some(m) = message {
        app.status = m;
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
fn screenshot_app(
    renderer: &mut Renderer,
    app: &mut App,
    path: &std::path::Path,
    expand: &str,
) -> Result<(), String> {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::Panel::bottom("transport").min_size(150.0).show(ui, |ui| app.transport_bar(ui, Instant::now()));
            egui::Panel::left("controls").default_size(280.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| app.panels(ui, Instant::now(), Some(expand)));
            });
            egui::CentralPanel::no_frame().show(ui, |ui| {
                ui.horizontal(|ui| { for label in ["+", "-", "Front", "Top", "Side", "Perspective"] { let _ = ui.button(label); } });
                ui.label("Drag orbit · right/middle or modifier drag pan · scroll orbit · Shift scroll pan · pinch zoom");
            });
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
    let dots = render::dots(lat);
    let visible_caps = if app.show_dancer { caps } else { &[] };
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
        let mut app = App::new(state);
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
    let mut recording_app = App::new(state);
    screenshot_app(
        &mut renderer,
        &mut recording_app,
        &dir.join("recording.png"),
        "Display",
    )?;
    recording_app.receiver = None;
    let mut state = recording_app.state;
    let take = state.engine.stop_recording()?;
    state.recording = false;
    state.timeline = Some(sbf_core::Timeline::new(take)?);
    state.timeline.as_mut().unwrap().seek_step(30)?;
    let mut app = App::new(state);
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
    let mut error_app = App::new(AppState::new(Settings::default())?);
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
    app.export_path = out.display().to_string();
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
    draft: Settings,
    receiver: Option<UdpPoseReceiver>,
    last_packet: Option<Packet>,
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
    selected_take: String,
    recording_start_step: usize,
    show_dancer: bool,
    camera: Camera,
    style: DotStyle,
    shuttle: Shuttle,
    status: String,
    recent: Vec<PathBuf>,
    take_entries: Vec<TakeEntry>,
    export_options: ExportOptions,
    export_path: String,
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
    drag: Option<MouseButton>,
    cursor: Option<(f64, f64)>,
    view_rect: egui::Rect,
    modifiers: ModifiersState,
}
impl App {
    fn new(state: AppState) -> Self {
        let draft = state.engine.settings().clone();
        let style = DotStyle::for_spacing(draft.spacing_m);
        let export_options = ExportOptions::ui_defaults(draft.spacing_m).0;
        let take_entries = list_takes(&PathBuf::from("takes")).unwrap_or_default();
        let recent = take_entries.iter().map(|e| e.path.clone()).collect();
        let (receiver, status) = match UdpPoseReceiver::bind(&draft.pose_listen_addr) {
            Ok(r) => (Some(r), String::new()),
            Err(e) => (None, e),
        };
        let (supervisor, root_error) = match locate_root().and_then(SensingSupervisor::new) {
            Ok(s) => (Some(s), String::new()),
            Err(e) => (None, e),
        };
        Self {
            state,
            draft,
            receiver,
            last_packet: None,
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
            camera: Camera::default(),
            style,
            shuttle: Shuttle::default(),
            status: if status.is_empty() {
                root_error
            } else {
                status
            },
            input_mode: InputMode::Synthetic,
            supervisor,
            selected_a: String::new(),
            selected_b: String::new(),
            selected_take: String::new(),
            recording_start_step: 0,
            recent,
            take_entries,
            export_options,
            export_path: String::new(),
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
            drag: None,
            cursor: None,
            view_rect: egui::Rect::NOTHING,
            modifiers: ModifiersState::empty(),
        }
    }
    fn persist(&mut self) {
        if let Err(e) = save_settings(
            &PathBuf::from("settings.json"),
            self.state.engine.settings(),
        ) {
            self.status = e;
        }
    }
    fn apply(&mut self) {
        match self.state.apply_settings(self.draft.clone()) {
            Ok(n) => {
                self.status = format!("Applied: {n} dots");
                self.style = DotStyle::for_spacing(self.draft.spacing_m);
                self.persist();
            }
            Err(e) => self.status = e,
        }
    }
    fn open_take(&mut self, path: PathBuf) {
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| self.state.open_take_bytes(&b))
        {
            Ok(()) => {
                self.status = format!("Playback: {}", path.display());
                self.recent.insert(0, path);
            }
            Err(e) => {
                self.state.timeline = None;
                self.status = e;
            }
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
                let dir = PathBuf::from("takes");
                let path = dir.join(format!("{}.sbftake", utc_stamp()));
                let result = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::File::create_new(&path))
                    .map_err(|e| e.to_string())
                    .and_then(|f| take.save(f));
                match result {
                    Ok(()) => {
                        self.status = format!("Saved {}", path.display());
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
        self.input_mode = mode;
        self.synthetic = mode == InputMode::Synthetic;
        self.last_packet = None;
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
            if let Err(e) = s.start(
                &self.selected_a,
                &self.selected_b,
                &self.draft.pose_listen_addr,
            ) {
                self.status = e;
            }
        } else {
            self.status = "sensing/run-mac.sh is unavailable; set SBF_ROOT".into();
        }
    }
    fn view_button(&mut self, label: &str) {
        match label {
            "+" => self.camera.apply(ViewGesture::Zoom(1.0)),
            "-" => self.camera.apply(ViewGesture::Zoom(-1.0)),
            "Front" => {
                self.camera.yaw = 0.0;
                self.camera.pitch = 0.0;
            }
            "Top" => self.camera.pitch = 85.0,
            "Side" => {
                self.camera.yaw = 90.0;
                self.camera.pitch = 0.0;
            }
            _ => self.camera = Camera::default(),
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
            ui.monospace(format!(
                "{:02}:{:04.1}",
                (duration / 60.0) as u32,
                duration % 60.0
            ));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Input:");
            egui::ComboBox::from_id_salt("input-mode")
                .selected_text(match self.input_mode { InputMode::Synthetic => "Synthetic dancer", InputMode::Cameras => "Cameras", InputMode::External => "External" })
                .show_ui(ui, |ui| {
                    for (mode, label) in [(InputMode::Synthetic, "Synthetic dancer"), (InputMode::Cameras, "Cameras"), (InputMode::External, "External")] {
                        if ui.selectable_label(self.input_mode == mode, label).clicked() { self.set_input_mode(mode); }
                    }
                });
            if self.input_mode == InputMode::Cameras {
                if let Some(s) = &mut self.supervisor {
                    for (label, selected) in [("A", &mut self.selected_a), ("B", &mut self.selected_b)] {
                        egui::ComboBox::from_id_salt(format!("camera-{label}"))
                            .selected_text(s.cameras().iter().find(|c| c.id == *selected).map(|c| c.name.as_str()).unwrap_or(if selected.is_empty() { "Select" } else { selected.as_str() }))
                            .show_ui(ui, |ui| { for c in s.cameras() { ui.selectable_value(selected, c.id.clone(), &c.name).on_hover_text(&c.id); } });
                    }
                    if ui.button("Refresh").clicked() { if let Err(e) = s.refresh() { self.status = e; } }
                    if ui.button("Start").clicked() { if let Err(e) = s.start(&self.selected_a, &self.selected_b, &self.draft.pose_listen_addr) { self.status = e; } }
                    if ui.button("Stop").clicked() { s.stop(); }
                    if ui.button("Calibrate").clicked() { if let Err(e) = s.calibrate(&self.selected_a, &self.selected_b) { self.status = e; } }
                    if !s.message().is_empty() { ui.label(format!("{:?}: {}", s.phase(), s.message())); }
                    if s.phase() == SourcePhase::Error {
                        egui::CollapsingHeader::new("Source log").default_open(true).show(ui, |ui| { ui.monospace(s.log_tail()); });
                    }
                    if self.status.contains("marks-example") && ui.button("Copy marks example").clicked() {
                        match locate_root().and_then(|r| copy_marks(&r)) { Ok(()) => self.status = "Copied sensing/marks.json; edit floor coordinates before calibration".into(), Err(e) => self.status = e }
                    }
                } else { ui.colored_label(egui::Color32::RED, "sensing/run-mac.sh missing"); }
            }
            let phase = self.supervisor.as_ref().map(|s| s.phase()).unwrap_or(SourcePhase::Stopped);
            let color = match phase { SourcePhase::Live => egui::Color32::GREEN, SourcePhase::Error => egui::Color32::RED, SourcePhase::Preparing | SourcePhase::Calibrating => egui::Color32::YELLOW, _ => egui::Color32::GRAY };
            ui.colored_label(color, if self.input_mode == InputMode::Cameras { format!("{:?}", phase) } else if self.input_mode == InputMode::External { "External".into() } else { "Synthetic".into() });
            if self.input_mode == InputMode::Cameras {
                if let Some(fps) = self.supervisor.as_ref().and_then(|s| s.pair_fps()) { ui.label(format!("pair {fps:.1} fps")); }
            }
            if self.input_mode == InputMode::External { ui.label(format!("{} ({})", self.source, input_space_label(self.space))); }
            ui.label(format!("{:.1} packets/s  age {}  rejected {}", self.packet_rate, packet_age_label(self.last_packet_at.map(|t| now.duration_since(t))), self.rejected));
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
                match list_takes(&PathBuf::from("takes")) {
                    Ok(entries) => {
                        self.recent = entries.iter().map(|e| e.path.clone()).collect();
                        self.take_entries = entries;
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
            egui::CollapsingHeader::new("Options").show(ui, |ui| {
                ui.checkbox(&mut self.export_options.displaced_only, "Displaced only");
                ui.checkbox(&mut self.export_options.blocky, "Blocky surface");
                let spacing = self
                    .state
                    .timeline
                    .as_ref()
                    .map(|t| t.take().settings.spacing_m)
                    .unwrap_or(self.state.engine.settings().spacing_m);
                let shown = self.export_options.ui_values(spacing);
                metric_option(
                    ui,
                    "Threshold",
                    &mut self.export_options.threshold_m,
                    shown.threshold_m,
                    spacing * 0.1,
                );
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
                ui.add(
                    egui::Slider::new(&mut self.export_options.iso_level, 0.0..=0.99).text("Iso"),
                );
                ui.label("Destination:");
                ui.text_edit_singleline(&mut self.export_path);
            });
        });
        ui.label(&self.status);
    }
    fn start_export(&mut self) {
        if self.export_rx.is_some() {
            return;
        }
        let snapshot = self.state.snapshot();
        let options = self.export_options.clone();
        let p = if self.export_path.is_empty() {
            let dir = PathBuf::from("exports");
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.status = e.to_string();
                return;
            }
            let name = self
                .recent
                .first()
                .and_then(|p| p.file_stem())
                .and_then(|v| v.to_str())
                .unwrap_or("live");
            let sec = self
                .state
                .timeline
                .as_ref()
                .map(|t| t.step_index() as f64 / 60.0)
                .unwrap_or(self.state.engine.step_index() as f64 / 60.0);
            default_export_path(&dir, name, sec, options.format)
        } else {
            PathBuf::from(&self.export_path)
        };
        self.export_path = p.display().to_string();
        let (tx, rx) = mpsc::channel();
        self.export_rx = Some(rx);
        self.status = "Exporting...".into();
        std::thread::spawn(move || {
            let result = export_to_path(&snapshot, &options, &p).map(|(c, n)| {
                format!(
                    "Exported {}: {} dots, {} vertices, {} triangles, grid {:?} m, {} bytes",
                    p.display(),
                    c.dots,
                    c.vertices,
                    c.triangles,
                    c.grid_cell_size_m,
                    n
                )
            });
            let _ = tx.send(result);
        });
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
                self.status = r.unwrap_or_else(|e| e);
                self.export_rx = None;
            }
        }
        if let Some(r) = &self.receiver {
            if let Some(p) = r.take_latest() {
                self.accepted += 1;
                self.source = p.source.clone();
                self.space = Some(p.space);
                self.last_packet_at = Some(now);
                self.last_packet = Some(p);
            }
            let counts = r.rejection_counts();
            self.rejected = counts.iter().sum();
        }
        if self.state.timeline.is_none() {
            let budget = sbf_app::step_budget(self.accum, dt);
            self.accum = budget.remaining_seconds;
            self.dropped_since_stats |= budget.dropped_time;
            let start = Instant::now();
            for _ in 0..budget.steps {
                if self.synthetic {
                    self.state
                        .engine
                        .step_synthetic(self.state.engine.step_index() as f32 * FIXED_DT);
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
            egui::Panel::bottom("transport").min_size(150.0).show(ui, |ui| self.transport_bar(ui, now));
            egui::Panel::left("controls").default_size(280.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.panels(ui, now, None));
            });
            egui::CentralPanel::no_frame().show(ui, |ui| {
                self.view_rect = ui.available_rect_before_wrap();
                ui.horizontal(|ui| {
                    for label in ["+", "-", "Front", "Top", "Side", "Perspective"] {
                        if ui.button(label).clicked() { self.view_button(label); }
                    }
                });
                ui.label("Drag orbit · right/middle or modifier drag pan · scroll orbit · Shift scroll pan · pinch zoom");
            });
        });
        self.egui_state
            .as_mut()
            .unwrap()
            .handle_platform_output(&window, output.platform_output);
        let scale = window.scale_factor() as f32;
        let jobs = ctx.tessellate(output.shapes, scale);
        let r = self.renderer.as_mut().unwrap();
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
                    }
                });
                if self.space == Some(Space::Camera) {
                    ui.label("camera space requires Locked placement");
                }
                if ui.button("Apply position").clicked() {
                    self.apply();
                }
                if ui.button("Align").clicked() {
                    if let Some(p) = &self.last_packet {
                        if let Err(e) = self.state.engine.align(p) {
                            self.status = e;
                        }
                    } else {
                        self.status = "No current pose to align".into();
                    }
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
            },
        );
        section(
            ui,
            "Display",
            expand == Some("all") || expand == Some("Display"),
            |ui| {
                ui.checkbox(&mut self.show_dancer, "Show dancer");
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
            "Settings",
            expand == Some("all") || expand == Some("Settings"),
            |ui| {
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
impl ApplicationHandler for App {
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
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                if let (Some(button), Some((x, y))) = (self.drag, self.cursor) {
                    let dx = (position.x - x) as f32;
                    let dy = (position.y - y) as f32;
                    let pan = button == MouseButton::Right
                        || button == MouseButton::Middle
                        || self.modifiers.control_key()
                        || self.modifiers.alt_key();
                    self.camera.apply(if pan {
                        ViewGesture::Pan { dx, dy }
                    } else {
                        ViewGesture::Orbit { dx, dy }
                    });
                }
                self.cursor = Some((position.x, position.y));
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
            WindowEvent::MouseInput { state, button, .. } => {
                let in_view = self.cursor.is_some_and(|(x, y)| {
                    self.view_rect.contains(egui::pos2(
                        (x / window.scale_factor()) as f32,
                        (y / window.scale_factor()) as f32,
                    ))
                });
                self.drag = if *state == ElementState::Pressed && in_view {
                    Some(*button)
                } else {
                    None
                };
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let in_view = self.cursor.is_some_and(|(x, y)| {
                    self.view_rect.contains(egui::pos2(
                        (x / window.scale_factor()) as f32,
                        (y / window.scale_factor()) as f32,
                    ))
                });
                if in_view {
                    match delta {
                        MouseScrollDelta::LineDelta(_, y) => {
                            self.camera.apply(ViewGesture::Zoom(*y))
                        }
                        MouseScrollDelta::PixelDelta(p) => {
                            self.camera.apply(ViewGesture::TrackpadScroll {
                                dx: p.x as f32,
                                dy: p.y as f32,
                                shift: self.modifiers.shift_key(),
                            })
                        }
                    }
                }
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let in_view = self.cursor.is_some_and(|(x, y)| {
                    self.view_rect.contains(egui::pos2(
                        (x / window.scale_factor()) as f32,
                        (y / window.scale_factor()) as f32,
                    ))
                });
                if in_view && delta.is_finite() {
                    self.camera.apply(ViewGesture::Pinch(*delta as f32));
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
