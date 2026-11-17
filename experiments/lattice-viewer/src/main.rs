mod pose;
mod render;
mod sim;
use clap::Parser;
use lattice_bench::{Capsule, dancer};
use pose::{Placement, PoseTracker};
use render::{Camera, DotStyle, Renderer};
use sim::Simulation;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    screenshot: Option<PathBuf>,
    #[arg(long, default_value_t = 180)]
    frames: u32,
    #[arg(long, default_value_t = 0.1)]
    spacing: f32,
    #[arg(long, default_value = "bounce")]
    mode: String,
    #[arg(long, default_value_t = 35.0)]
    yaw: f32,
    #[arg(long, default_value_t = 22.0)]
    pitch: f32,
    #[arg(long, default_value_t = 9601)]
    pose_port: u16,
    #[arg(long)]
    rest_opacity: Option<f32>,
    #[arg(long, default_value_t = render::DEFAULT_DOT_SIZE)]
    dot_size: f32,
    #[arg(long)]
    live: bool,
}
fn main() -> Result<(), String> {
    let args = Args::parse();
    if ![0.2, 0.1, 0.075, 0.05]
        .iter()
        .any(|x| (args.spacing - x).abs() < 0.0001)
    {
        return Err("spacing must be 0.2, 0.1, 0.075, or 0.05 m".into());
    }
    if args.mode != "bounce" && args.mode != "persist" {
        return Err("mode must be bounce or persist".into());
    }
    let mut style = DotStyle::for_spacing(args.spacing);
    let auto_opacity = args.rest_opacity.is_none();
    if let Some(opacity) = args.rest_opacity {
        style.rest_opacity = opacity;
    }
    if !style.rest_opacity.is_finite() || !(0.0..=0.2).contains(&style.rest_opacity) {
        return Err("rest opacity must be between 0 and 0.2".into());
    }
    if !args.dot_size.is_finite() || !(0.4..=2.5).contains(&args.dot_size) {
        return Err("dot size must be between 0.4 and 2.5".into());
    }
    style.dot_size = args.dot_size;
    let mut sim = Simulation::new(args.spacing);
    sim.params.mode = if args.mode == "persist" { 1 } else { 0 };
    let camera = Camera {
        yaw: args.yaw,
        pitch: args.pitch,
        ..Default::default()
    };
    if let Some(path) = args.screenshot {
        let start = Instant::now();
        let mut total = 0.0;
        for _ in 0..args.frames {
            let caps = dancer(sim.time);
            let t = Instant::now();
            sim.step(&caps);
            total += t.elapsed().as_secs_f64() * 1000.0;
        }
        let caps = dancer(sim.time);
        let mut renderer = pollster::block_on(Renderer::new(1600, 900, &sim.dots, None))?;
        let render_ms = renderer.screenshot(&path, &sim.dots, &caps, camera, style)?;
        let max_displacement = sim
            .dots
            .iter()
            .map(|d| ((0..3).map(|i| (d.pos[i] - d.rest[i]).powi(2)).sum::<f32>()).sqrt())
            .fold(0.0f32, f32::max);
        println!(
            "screenshot={} mode={} spacing={:.3} dots={} steps={} rest_opacity={:.4} dot_size={:.2} mean_sim_ms={:.3} render_submit_ms={:.3} max_displacement_m={:.3} total_wall_s={:.3}",
            path.display(),
            args.mode,
            args.spacing,
            sim.dots.len(),
            args.frames,
            style.rest_opacity,
            style.dot_size,
            total / args.frames.max(1) as f64,
            render_ms,
            max_displacement,
            start.elapsed().as_secs_f64()
        );
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("pose UDP".into())
        .spawn(move || {
            let socket = match UdpSocket::bind(("127.0.0.1", args.pose_port)) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("pose listener bind failed: {e}");
                    return;
                }
            };
            eprintln!("Pose listener: 127.0.0.1:{}", args.pose_port);
            let mut data = [0u8; 65536];
            while let Ok((n, _)) = socket.recv_from(&mut data) {
                if tx.send((data[..n].to_vec(), Instant::now())).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(sim, camera, rx, style, auto_opacity);
    app.live = args.live;
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}
struct App {
    sim: Simulation,
    camera: Camera,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    pose_rx: mpsc::Receiver<(Vec<u8>, Instant)>,
    tracker: PoseTracker,
    placement: Placement,
    live: bool,
    paused: bool,
    radius_scale: f32,
    dot_style: DotStyle,
    auto_opacity: bool,
    last_frame: Instant,
    accum: f32,
    synthetic_caps: Vec<Capsule>,
    fps: f32,
    sim_ms: f32,
    render_ms: f32,
    packet_rate: f32,
    last_count: u64,
    last_stats: Instant,
    drag: Option<MouseButton>,
    last_cursor: Option<(f64, f64)>,
}
impl App {
    fn new(
        sim: Simulation,
        camera: Camera,
        pose_rx: mpsc::Receiver<(Vec<u8>, Instant)>,
        dot_style: DotStyle,
        auto_opacity: bool,
    ) -> Self {
        Self {
            sim,
            camera,
            window: None,
            surface: None,
            config: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            pose_rx,
            tracker: PoseTracker::new(),
            placement: Placement::default(),
            live: false,
            paused: false,
            radius_scale: 1.0,
            dot_style,
            auto_opacity,
            last_frame: Instant::now(),
            accum: 0.0,
            synthetic_caps: vec![],
            fps: 0.0,
            sim_ms: 0.0,
            render_ms: 0.0,
            packet_rate: 0.0,
            last_count: 0,
            last_stats: Instant::now(),
            drag: None,
            last_cursor: None,
        }
    }
    fn frame(&mut self) {
        let now = Instant::now();
        let delta = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        while let Ok((data, at)) = self.pose_rx.try_recv() {
            self.tracker
                .ingest_bytes(&data, at, self.placement, 0.42 * self.radius_scale);
        }
        self.tracker.expire(now);
        let secs = now.duration_since(self.last_stats).as_secs_f32();
        if secs >= 1.0 {
            self.packet_rate = (self.tracker.packet_count - self.last_count) as f32 / secs;
            self.last_count = self.tracker.packet_count;
            self.last_stats = now;
            eprintln!(
                "frame fps={:.1} sim_ms={:.2} render_submit_ms={:.2} dots={} pose_pps={:.1}",
                self.fps,
                self.sim_ms,
                self.render_ms,
                self.sim.dots.len(),
                self.packet_rate
            );
        }
        self.fps = if self.fps == 0.0 {
            1.0 / delta.max(0.001)
        } else {
            self.fps * 0.9 + 0.1 / delta.max(0.001)
        };
        if !self.paused {
            self.accum = (self.accum + delta).min(0.1);
            let start = Instant::now();
            while self.accum >= self.sim.params.dt {
                self.synthetic_caps = dancer(self.sim.time);
                for c in &mut self.synthetic_caps {
                    c.a[3] *= self.radius_scale;
                    c.b[3] *= self.radius_scale;
                }
                let caps = if self.live {
                    &self.tracker.capsules
                } else {
                    &self.synthetic_caps
                };
                self.sim.step(caps);
                self.accum -= self.sim.params.dt;
            }
            self.sim_ms = start.elapsed().as_secs_f32() * 1000.0;
        }
        let window = self.window.as_ref().unwrap();
        let egui_state = self.egui_state.as_mut().unwrap();
        let input = egui_state.take_egui_input(window.as_ref());
        let output = self.egui_ctx.run_pass(input, |ctx| {
            egui::Window::new("Lattice viewer")
                .default_pos([12.0, 12.0])
                .default_width(270.0)
                .show(ctx, |ui| {
                    ui.label("6 × 6 × 6 m volume");
                    ui.horizontal(|ui| {
                        ui.label("Mode");
                        ui.selectable_value(&mut self.sim.params.mode, 0, "Bounce");
                        ui.selectable_value(&mut self.sim.params.mode, 1, "Persist");
                    });
                    ui.add(
                        egui::Slider::new(&mut self.sim.params.sensitivity, 1.0..=40.0)
                            .text("Sensitivity"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.sim.params.stiffness, 0.0..=40.0)
                            .text("Stiffness"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.sim.params.damping, 0.0..=15.0).text("Damping"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.sim.params.restitution, 0.0..=1.0)
                            .text("Restitution"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.radius_scale, 0.25..=2.0).text("Radius scale"),
                    );
                    if ui
                        .add(
                            egui::Slider::new(&mut self.dot_style.rest_opacity, 0.0..=0.2)
                                .text("Rest dot opacity"),
                        )
                        .changed()
                    {
                        self.auto_opacity = false;
                    }
                    ui.add(
                        egui::Slider::new(&mut self.dot_style.dot_size, 0.4..=2.5).text("Dot size"),
                    );
                    egui::ComboBox::from_label("Spacing")
                        .selected_text(format!("{} cm", self.sim.spacing * 100.0))
                        .show_ui(ui, |ui| {
                            for s in [0.2, 0.1, 0.075, 0.05] {
                                if ui
                                    .selectable_label(
                                        (self.sim.spacing - s).abs() < 0.001,
                                        format!("{} cm", s * 100.0),
                                    )
                                    .clicked()
                                {
                                    self.sim.rebuild(s);
                                    if self.auto_opacity {
                                        self.dot_style.rest_opacity =
                                            render::default_rest_opacity(s);
                                    }
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Reset lattice").clicked() {
                            self.sim.reset();
                        }
                        if ui
                            .button(if self.paused { "Resume" } else { "Pause" })
                            .clicked()
                        {
                            self.paused = !self.paused;
                        }
                        if ui.button("Reset view").clicked() {
                            self.camera = Camera::default();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Source");
                        ui.selectable_value(&mut self.live, false, "Synthetic dancer");
                        ui.selectable_value(&mut self.live, true, "Live pose");
                    });
                    if self.live {
                        ui.checkbox(&mut self.placement.mirror, "Mirror camera X");
                        ui.label("Camera pelvis anchor (m)");
                        for i in 0..3 {
                            ui.add(
                                egui::DragValue::new(&mut self.placement.anchor[i])
                                    .speed(0.05)
                                    .prefix(["X ", "Y ", "Z "][i]),
                            );
                        }
                        ui.label("Room offset (m)");
                        for i in 0..3 {
                            ui.add(
                                egui::DragValue::new(&mut self.placement.room_offset[i])
                                    .speed(0.05)
                                    .prefix(["X ", "Y ", "Z "][i]),
                            );
                        }
                    }
                    ui.separator();
                    ui.label(format!(
                        "FPS {:.1} | sim {:.2} ms | render {:.2} ms",
                        self.fps, self.sim_ms, self.render_ms
                    ));
                    ui.label(format!(
                        "Dots {} | pose {:.1} packets/s",
                        self.sim.dots.len(),
                        self.packet_rate
                    ));
                    ui.label(format!(
                        "Last pose: {}",
                        self.tracker
                            .last_at
                            .map(|t| format!("{:.2} s ago", now.duration_since(t).as_secs_f32()))
                            .unwrap_or_else(|| "never".into())
                    ));
                    ui.label(format!(
                        "Ignored: malformed {} | version {}",
                        self.tracker.invalid_count, self.tracker.wrong_version_count
                    ));
                });
        });
        egui_state.handle_platform_output(window.as_ref(), output.platform_output);
        let pixels_per_point = window.scale_factor() as f32;
        let primitives = self.egui_ctx.tessellate(output.shapes, pixels_per_point);
        let renderer = self.renderer.as_mut().unwrap();
        let ui = self.egui_renderer.as_mut().unwrap();
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                ui.update_texture(&renderer.device, &renderer.queue, *id, delta);
            }
        }
        let size = window.inner_size();
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.width, size.height],
            pixels_per_point,
        };
        let surface = self.surface.as_ref().unwrap();
        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let caps = if self.live {
                    &self.tracker.capsules
                } else {
                    &self.synthetic_caps
                };
                self.render_ms = renderer.draw(
                    &view,
                    &self.sim.dots,
                    caps,
                    self.camera,
                    self.dot_style,
                    Some((ui, &primitives, &screen)),
                ) as f32;
                renderer.queue.present(frame);
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                surface.configure(&renderer.device, self.config.as_ref().unwrap());
            }
            other => eprintln!("surface status: {other:?}"),
        }
        for id in &output.textures_delta.free {
            ui.free_texture(id);
        }
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("SpaceBodyFlow lattice viewer")
                        .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0)),
                )
                .unwrap(),
        );
        let size = window.inner_size();
        let backend = if cfg!(target_os = "macos") {
            wgpu::Backends::METAL
        } else {
            wgpu::Backends::VULKAN
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backend,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(window.clone()).unwrap();
        let renderer = pollster::block_on(Renderer::from_instance(
            instance,
            size.width,
            size.height,
            &self.sim.dots,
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
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer =
            egui_wgpu::Renderer::new(&renderer.device, config.format, Default::default());
        self.window = Some(window);
        self.surface = Some(surface);
        self.config = Some(config);
        self.renderer = Some(renderer);
        self.egui_state = Some(egui_state);
        self.egui_renderer = Some(egui_renderer);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let WindowEvent::CloseRequested = event {
            event_loop.exit();
            return;
        }
        let window = match &self.window {
            Some(w) => w,
            None => return,
        };
        let response = self
            .egui_state
            .as_mut()
            .unwrap()
            .on_window_event(window.as_ref(), &event);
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
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == winit::event::ElementState::Pressed {
                    self.drag = Some(*button);
                } else {
                    self.drag = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let (Some(button), Some((x, y))) = (self.drag, self.last_cursor) {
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
                self.last_cursor = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => {
                    self.camera.distance =
                        (self.camera.distance * (-y * 0.1).exp()).clamp(2.0, 40.0);
                }
                MouseScrollDelta::PixelDelta(p) => {
                    let scale = self.camera.distance * 0.0007;
                    self.camera.pan[0] -= p.x as f32 * scale;
                    self.camera.pan[1] += p.y as f32 * scale;
                }
            },
            WindowEvent::PinchGesture { delta, .. } if delta.is_finite() => {
                self.camera.distance =
                    (self.camera.distance * (-(*delta as f32)).exp()).clamp(2.0, 40.0);
            }
            WindowEvent::PanGesture { delta, .. } => {
                let scale = self.camera.distance * 0.0015;
                self.camera.pan[0] -= delta.x * scale;
                self.camera.pan[1] += delta.y * scale;
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            let next = self.last_frame + Duration::from_nanos(16_666_667);
            if Instant::now() >= next {
                w.request_redraw();
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(next));
            }
        }
    }
}

#[cfg(test)]
mod ui_font_tests {
    /// egui 0.37 ships no fonts unless the `default_fonts` feature is on; without
    /// it every label renders as replacement boxes (seen on the Mac, 2026-11-17).
    #[test]
    fn panel_text_has_glyphs() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |_ui| {});
        let ok = ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.0), "Mode Sensitivity 0.1 fps"));
        assert!(ok, "egui has no glyphs for panel text; enable egui's default_fonts feature");
    }
}
