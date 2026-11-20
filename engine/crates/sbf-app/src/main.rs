mod render;
use render::{Camera, DotStyle, Renderer};
use sbf_app::{
    AppState, ExportOptions, Format, Shuttle, default_export_path, export_to_path, load_settings,
    save_settings,
};
use sbf_core::{
    pose::{Packet, Space, UdpPoseReceiver},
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
    window::{Window, WindowId},
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--screenshot" {
        return screenshots(PathBuf::from(&args[2]));
    }
    if args.len() != 1 && !(args.len() == 3 && args[1] == "--spacing") {
        return Err("usage: sbf-app [--screenshot DIR] [--spacing METRES]".into());
    }
    let (mut settings, message) = load_settings(&PathBuf::from("settings.json"));
    if args.len() == 3 {
        settings.spacing_m = args[2].parse().map_err(|_| "invalid spacing")?;
        settings.validate()?;
    }
    let state = AppState::new(settings)?;
    let mut app = App::new(state);
    if let Some(m) = message {
        app.status = m;
    }
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}
fn utc_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}
fn screenshots(dir: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut s = Settings::default();
    s.spacing_m = 0.2;
    let mut app = AppState::new(s)?;
    app.engine.start_recording()?;
    let mut mean = 0.0;
    for i in 0..120 {
        let start = Instant::now();
        app.engine.step_synthetic(i as f32 * FIXED_DT);
        mean += start.elapsed().as_secs_f64() * 1000.0;
    }
    let dots = render::dots(app.engine.lattice());
    let caps = app.engine.influencers().to_vec();
    let mut r = pollster::block_on(Renderer::new(1000, 650, &dots, None))?;
    for name in [
        "Volume",
        "Dancer Free",
        "Dancer Locked",
        "Input",
        "Simulation",
        "Record",
    ] {
        let p = dir.join(format!("{name}.png"));
        r.screenshot(
            &p,
            &dots,
            &caps,
            [6.0; 3],
            [3.0; 2],
            Camera::default(),
            DotStyle::for_spacing(0.2),
            name,
        )?;
        println!("screenshot={}", p.display());
    }
    let take = app.engine.stop_recording()?;
    let mut timeline = sbf_core::Timeline::new(take)?;
    timeline.seek_step(60)?;
    let tdots = render::dots(timeline.lattice());
    let p = dir.join("playback-middle.png");
    r.screenshot(
        &p,
        &tdots,
        timeline.influencers(),
        [6.0; 3],
        [3.0; 2],
        Camera::default(),
        DotStyle::for_spacing(0.2),
        "Playback",
    )?;
    let out = std::env::temp_dir().join(format!(
        "sbf-app-screenshot-{}.ply",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let snapshot = sbf_app::snapshot_from_lattice(timeline.lattice(), &timeline.take().settings);
    let mut options = ExportOptions::default();
    options.displaced_only = false;
    let (counts, size) = export_to_path(&snapshot, &options, &out)?;
    let p = dir.join("export-result.png");
    r.screenshot(
        &p,
        &tdots,
        &[],
        [6.0; 3],
        [3.0; 2],
        Camera::default(),
        DotStyle::for_spacing(0.2),
        "Export",
    )?;
    println!(
        "screenshot={} export={} dots={} bytes={} mean_sim_ms={:.3}",
        p.display(),
        out.display(),
        counts.dots,
        size,
        mean / 120.0
    );
    Ok(())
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
    show_dancer: bool,
    camera: Camera,
    style: DotStyle,
    shuttle: Shuttle,
    status: String,
    take_path: String,
    recent: Vec<PathBuf>,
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
    drag: Option<MouseButton>,
    cursor: Option<(f64, f64)>,
}
impl App {
    fn new(state: AppState) -> Self {
        let draft = state.engine.settings().clone();
        let style = DotStyle::for_spacing(draft.spacing_m);
        let mut recent: Vec<PathBuf> = std::fs::read_dir("takes")
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "sbftake"))
            .collect();
        recent.sort();
        recent.reverse();
        let (receiver, status) = match UdpPoseReceiver::bind(&draft.pose_listen_addr) {
            Ok(r) => (Some(r), String::new()),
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
            status,
            take_path: String::new(),
            recent,
            export_options: ExportOptions::default(),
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
            drag: None,
            cursor: None,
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
            Err(e) => self.status = e,
        }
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
            self.accum = (self.accum + dt).min(0.1);
            let start = Instant::now();
            while self.accum >= FIXED_DT {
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
                self.accum -= FIXED_DT;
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
            self.last_stats_packets = self.accepted;
            self.stats_at = now;
            eprintln!(
                "fps={:.1} sim_ms={:.2} render_ms={:.2} dots={} packets_per_s={:.1}",
                self.frames as f32 / secs,
                self.sim_ms,
                self.render_ms,
                self.state.engine.lattice().rest().len(),
                self.packet_rate
            );
            self.frames = 0;
        }
        let window = self.window.as_ref().unwrap().clone();
        let input = self.egui_state.as_mut().unwrap().take_egui_input(&window);
        let ctx = self.egui_ctx.clone();
        let mut output = ctx.run_ui(input, |ui| {
            ui.set_max_width(290.0);
            egui::Frame::window(ui.style()).show(ui, |ui| {
                self.panels(ui, now);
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
    fn panels(&mut self, ui: &mut egui::Ui, now: Instant) {
        ui.heading("SpaceBodyFlow");
        ui.label(&self.status);
        ui.collapsing("Volume", |ui| {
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
        });
        ui.collapsing("Dancer", |ui| {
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
            ui.label(format!("Source: {} | space: {:?}", self.source, self.space));
            ui.label(format!(
                "{:.1} packets/s | age: {}",
                self.packet_rate,
                self.last_packet_at
                    .map(|t| format!("{:.2}s", now.duration_since(t).as_secs_f32()))
                    .unwrap_or("never".into())
            ));
            ui.label(format!("Rejected: {} {}", self.rejected, self.last_reason));
            ui.label(format!(
                "Position: {:?}",
                self.state
                    .timeline
                    .as_ref()
                    .and_then(|t| t.dancer_position())
                    .or_else(|| self.state.engine.dancer_position())
            ));
            ui.checkbox(&mut self.show_dancer, "Show dancer");
        });
        ui.collapsing("Input", |ui| {
            ui.checkbox(&mut self.synthetic, "Synthetic dancer");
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
        });
        ui.collapsing("Simulation", |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.draft.mode, SimMode::Bounce, "Bounce");
                ui.selectable_value(&mut self.draft.mode, SimMode::Persist, "Persist");
            });
            ui.add(egui::DragValue::new(&mut self.draft.sensitivity).prefix("Sensitivity "));
            ui.add(egui::DragValue::new(&mut self.draft.stiffness).prefix("Stiffness "));
            ui.add(egui::DragValue::new(&mut self.draft.damping).prefix("Damping "));
            ui.add(egui::Slider::new(&mut self.draft.restitution, 0.0..=1.0).text("Restitution"));
            ui.add(egui::DragValue::new(&mut self.draft.influence_radius_m).prefix("Radius "));
            if ui.button("Apply simulation").clicked() {
                self.apply();
            }
        });
        ui.collapsing("Record and takes", |ui| {
            if !self.state.recording {
                if ui.button("Record").clicked() {
                    match self.state.engine.start_recording() {
                        Ok(()) => {
                            self.state.recording = true;
                            self.status = "Recording".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
            } else if ui.button("Stop and save").clicked() {
                match self.state.engine.stop_recording() {
                    Ok(t) => {
                        self.state.recording = false;
                        let dir = PathBuf::from("takes");
                        let path = dir.join(format!("{}.sbftake", utc_stamp()));
                        match std::fs::create_dir_all(&dir)
                            .and_then(|_| std::fs::File::create(&path))
                        {
                            Ok(f) => match t.save(f) {
                                Ok(()) => {
                                    self.status = format!("Saved {}", path.display());
                                    self.recent.insert(0, path);
                                }
                                Err(e) => self.status = e,
                            },
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    Err(e) => self.status = e,
                }
            }
            ui.text_edit_singleline(&mut self.take_path);
            if ui.button("Open take").clicked() {
                self.open_take(PathBuf::from(&self.take_path));
            }
            for p in self.recent.clone().iter().take(5) {
                if ui.button(p.display().to_string()).clicked() {
                    self.open_take(p.clone());
                }
            }
            if self.state.timeline.is_some() && ui.button("Return to Live").clicked() {
                self.state.timeline = None;
            }
        });
        if self.state.timeline.is_some() {
            ui.collapsing("Timeline", |ui| {
                let t = self.state.timeline.as_mut().unwrap();
                let mut sec = t.step_index() as f64 / 60.0;
                if ui
                    .add(egui::Slider::new(&mut sec, 0.0..=t.duration_seconds()).text("Time s"))
                    .changed()
                {
                    if let Err(e) = t.seek_seconds(sec) {
                        self.status = e;
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("-1").clicked() {
                        let _ = t.jog(-1);
                    }
                    if ui
                        .button(if t.is_playing() { "Pause" } else { "Play" })
                        .clicked()
                    {
                        if t.is_playing() { t.pause() } else { t.play() }
                    }
                    if ui.button("+1").clicked() {
                        let _ = t.jog(1);
                    }
                });
                let mut speed = self.shuttle.speed();
                if ui
                    .add(egui::Slider::new(&mut speed, -8.0..=8.0).text("Speed"))
                    .changed()
                {
                    let _ = self.shuttle.set_speed(speed);
                    let _ = t.set_speed(speed);
                    t.play();
                }
                ui.label("J reverse, K pause, L forward");
            });
        }
        ui.collapsing("Export", |ui| {
            for (f, label) in [
                (Format::Ply, "PLY"),
                (Format::Glb, "glTF"),
                (Format::StlCubes, "STL cubes"),
                (Format::StlSurface, "STL surface"),
            ] {
                ui.selectable_value(&mut self.export_options.format, f, label);
            }
            ui.checkbox(&mut self.export_options.displaced_only, "Displaced only");
            ui.checkbox(&mut self.export_options.blocky, "Blocky surface");
            for (v, label) in [
                (&mut self.export_options.threshold_m, "Threshold m"),
                (&mut self.export_options.cube_edge_m, "Cube edge m"),
                (
                    &mut self.export_options.surface_radius_m,
                    "Surface radius m",
                ),
            ] {
                let mut n = v.unwrap_or(0.0);
                ui.add(egui::DragValue::new(&mut n).prefix(label));
                *v = if n == 0.0 { None } else { Some(n) };
            }
            ui.add(
                egui::Slider::new(&mut self.export_options.iso_level, 0.0..=0.99).text("Iso level"),
            );
            ui.text_edit_singleline(&mut self.export_path);
            if ui
                .add_enabled(
                    self.export_rx.is_none(),
                    egui::Button::new("Export current state"),
                )
                .clicked()
            {
                self.start_export();
            }
        });
        ui.collapsing("Settings", |ui| {
            if ui.button("Reset to defaults").clicked() {
                self.draft = Settings::default();
                self.apply();
            }
            if ui.button("Save settings").clicked() {
                self.persist();
            }
        });
        if ui.button("Reset view").clicked() {
            self.camera = Camera::default();
        }
        ui.add(egui::Slider::new(&mut self.style.dot_size, 0.4..=2.5).text("Dot size"));
        ui.add(egui::Slider::new(&mut self.style.rest_opacity, 0.0..=0.2).text("Rest opacity"));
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
            _ if response.consumed => {}
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let winit::keyboard::Key::Character(s) = &event.logical_key {
                    if let Some(c) = s.chars().next() {
                        if "jkl".contains(c) {
                            self.shuttle.key(c);
                            if let Some(t) = &mut self.state.timeline {
                                let _ = t.set_speed(self.shuttle.speed());
                                if c == 'k' { t.pause() } else { t.play() }
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.drag = if *state == ElementState::Pressed {
                    Some(*button)
                } else {
                    None
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let (Some(button), Some((x, y))) = (self.drag, self.cursor) {
                    let dx = (position.x - x) as f32;
                    let dy = (position.y - y) as f32;
                    match button {
                        MouseButton::Left => {
                            self.camera.yaw += dx * 0.25;
                            self.camera.pitch = (self.camera.pitch - dy * 0.25).clamp(-85.0, 85.0);
                        }
                        MouseButton::Right => {
                            let scale = self.camera.distance * 0.0015;
                            self.camera.pan[0] -= dx * scale;
                            self.camera.pan[1] += dy * scale;
                        }
                        _ => {}
                    }
                }
                self.cursor = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => {
                    self.camera.distance =
                        (self.camera.distance * (-y * 0.1).exp()).clamp(2.0, 40.0)
                }
                MouseScrollDelta::PixelDelta(p) => {
                    self.camera.distance =
                        (self.camera.distance * (-p.y as f32 * 0.001).exp()).clamp(2.0, 40.0)
                }
            },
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
