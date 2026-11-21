use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use sbf_app::multi::person_color;
use sbf_core::lattice::Capsule;
use sbf_export::fluid::FluidMesh;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Dot {
    pub rest: [f32; 4],
    pub pos: [f32; 4],
    pub vel: [f32; 4],
}
pub fn dots(l: &sbf_core::lattice::Lattice) -> Vec<Dot> {
    l.rest()
        .iter()
        .zip(l.positions())
        .zip(l.velocities())
        .map(|((r, p), v)| Dot {
            rest: [r[0], r[1], r[2], 0.0],
            pos: [p[0], p[1], p[2], 0.0],
            vel: [v[0], v[1], v[2], 0.0],
        })
        .collect()
}
use std::sync::mpsc;
use std::time::Instant;
use wgpu::util::DeviceExt;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    matrix: [[f32; 4]; 4],
    viewport: [f32; 2],
    pad: [f32; 2],
    dot_style: [f32; 4],
}
pub const DEFAULT_DOT_SIZE: f32 = 1.0;

pub fn default_rest_opacity(spacing: f32) -> f32 {
    (0.1 * (spacing / 0.1).powi(4)).min(0.2)
}

#[derive(Clone, Copy)]
pub struct DotStyle {
    pub rest_opacity: f32,
    pub dot_size: f32,
}
impl DotStyle {
    pub fn for_spacing(spacing: f32) -> Self {
        Self {
            rest_opacity: default_rest_opacity(spacing),
            dot_size: DEFAULT_DOT_SIZE,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Line {
    pos: [f32; 4],
    color: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    pos: [f32; 4],
    normal: [f32; 4],
}
pub use sbf_app::ViewCamera as Camera;
fn camera_uniform(
    camera: &Camera,
    w: u32,
    h: u32,
    style: DotStyle,
    volume: [f32; 3],
) -> CameraUniform {
    let (sy, cy) = camera.yaw.to_radians().sin_cos();
    let (sp, cp) = camera.pitch.to_radians().sin_cos();
    let eye = {
        Vec3::from_array(volume) * 0.5
            + Vec3::from_array(camera.pan)
            + camera.distance * Vec3::new(sy * cp, sp, cy * cp)
    };
    let target = Vec3::from_array(volume) * 0.5 + Vec3::from_array(camera.pan);
    let view = Mat4::look_at_rh(eye, target, Vec3::Y);
    let proj = Mat4::perspective_rh(
        50.0f32.to_radians(),
        w as f32 / h.max(1) as f32,
        0.05,
        100.0,
    );
    CameraUniform {
        matrix: (proj * view).to_cols_array_2d(),
        viewport: [w as f32, h as f32],
        pad: [0.0; 2],
        dot_style: [style.rest_opacity, style.dot_size, 0.0, 0.0],
    }
}
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::Adapter,
    pub format: wgpu::TextureFormat,
    dot_buffer: wgpu::Buffer,
    dot_capacity: usize,
    camera_buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    dot_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
    mesh_buffer: Option<wgpu::Buffer>,
    mesh_vertices: u32,
    mesh_generation: Option<u64>,
    depth: wgpu::TextureView,
    width: u32,
    height: u32,
    colored_capsules: Vec<(u32, Capsule)>,
    area_outline: Vec<[f32; 3]>,
}
impl Renderer {
    pub async fn new(
        width: u32,
        height: u32,
        dots: &[Dot],
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        let backend = if cfg!(target_os = "macos") {
            wgpu::Backends::METAL
        } else {
            wgpu::Backends::VULKAN
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backend,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        Self::from_instance(instance, width, height, dots, surface).await
    }
    pub async fn from_instance(
        instance: wgpu::Instance,
        width: u32,
        height: u32,
        dots: &[Dot],
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| e.to_string())?;
        let format = surface
            .map(|s| {
                let formats = s.get_capabilities(&adapter).formats;
                if formats.contains(&FORMAT) {
                    FORMAT
                } else {
                    formats[0]
                }
            })
            .unwrap_or(FORMAT);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        eprintln!(
            "GPU: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let dot_capacity = dots.len().max(1);
        let dot_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("CPU dot upload"),
            contents: bytemuck::cast_slice(dots),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: dot_buffer.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view pipeline"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        let depth_state = Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        });
        let mk = |entry_v: &str,
                  entry_f: &str,
                  topology: wgpu::PrimitiveTopology,
                  vertex_buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                  solid_depth: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry_v),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry_v),
                    buffers: vertex_buffers,
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: if solid_depth {
                    Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth24Plus,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: Default::default(),
                        bias: Default::default(),
                    })
                } else {
                    depth_state.clone()
                },
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry_f),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let dot_pipeline = mk(
            "dot_vertex",
            "dot_fragment",
            wgpu::PrimitiveTopology::TriangleList,
            &[],
            false,
        );
        let line_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Line>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 16,
                    shader_location: 1,
                },
            ],
        };
        let line_pipeline = mk(
            "line_vertex",
            "line_fragment",
            wgpu::PrimitiveTopology::LineList,
            &[Some(line_layout)],
            false,
        );
        let mesh_pipeline = mk(
            "mesh_vertex",
            "mesh_fragment",
            wgpu::PrimitiveTopology::TriangleList,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<MeshVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 16,
                        shader_location: 1,
                    },
                ],
            })],
            true,
        );
        let depth = make_depth(&device, width, height);
        Ok(Self {
            device,
            queue,
            adapter,
            format,
            dot_buffer,
            dot_capacity,
            camera_buffer,
            bind,
            dot_pipeline,
            line_pipeline,
            mesh_pipeline,
            mesh_buffer: None,
            mesh_vertices: 0,
            mesh_generation: None,
            depth,
            width,
            height,
            colored_capsules: Vec::new(),
            area_outline: Vec::new(),
        })
    }
    pub fn set_overlays(&mut self, capsules: &[(u32, Capsule)], area: Vec<[f32; 3]>) {
        self.colored_capsules = capsules.to_vec();
        self.area_outline = area;
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        self.width = w.max(1);
        self.height = h.max(1);
        self.depth = make_depth(&self.device, self.width, self.height);
    }
    pub fn set_preview_mesh(&mut self, generation: u64, mesh: Option<&FluidMesh>) {
        let Some(mesh) = mesh else {
            self.mesh_buffer = None;
            self.mesh_vertices = 0;
            self.mesh_generation = None;
            return;
        };
        if self.mesh_generation == Some(generation) {
            return;
        }
        let mut vertices = Vec::with_capacity(mesh.triangles.len() * 3);
        for (triangle, normals) in mesh.triangles.iter().zip(&mesh.vertex_normals) {
            for (point, n) in triangle.iter().zip(normals) {
                vertices.push(MeshVertex {
                    pos: [point[0], point[1], point[2], 1.0],
                    normal: [n[0], n[1], n[2], 0.0],
                });
            }
        }
        self.mesh_vertices = vertices.len() as u32;
        self.mesh_buffer = Some(self.device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("fluid preview"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            },
        ));
        self.mesh_generation = Some(generation);
    }
    pub fn upload(&mut self, dots: &[Dot]) {
        if dots.len() != self.dot_capacity {
            self.dot_capacity = dots.len();
            self.dot_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("CPU dot upload"),
                    contents: bytemuck::cast_slice(dots),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                });
            let layout = self.dot_pipeline.get_bind_group_layout(0);
            self.bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("view"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.dot_buffer.as_entire_binding(),
                    },
                ],
            });
        } else {
            self.queue
                .write_buffer(&self.dot_buffer, 0, bytemuck::cast_slice(dots));
        }
    }
    pub fn draw(
        &mut self,
        view: &wgpu::TextureView,
        dots: &[Dot],
        caps: &[Capsule],
        volume: [f32; 3],
        marker: [f32; 2],
        camera: Camera,
        style: DotStyle,
        mut egui: Option<(
            &mut egui_wgpu::Renderer,
            &[egui::ClippedPrimitive],
            &egui_wgpu::ScreenDescriptor,
        )>,
    ) -> f64 {
        let start = Instant::now();
        self.upload(dots);
        let mut uniform = camera_uniform(&camera, self.width, self.height, style, volume);
        uniform.dot_style[2] = if self.mesh_buffer.is_some() { 1.0 } else { 0.0 };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let lines = scene_lines(
            caps,
            &self.colored_capsules,
            &self.area_outline,
            volume,
            marker,
        );
        let line_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("box grid and capsules"),
                contents: bytemuck::cast_slice(&lines),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewer frame"),
            });
        if let Some((ui, jobs, screen)) = &mut egui {
            ui.update_buffers(&self.device, &self.queue, &mut encoder, jobs, screen);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D view"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.018,
                            g: 0.027,
                            b: 0.052,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_pipeline(&self.dot_pipeline);
            pass.draw(0..6, 0..dots.len() as u32);
            if let Some(mesh) = &self.mesh_buffer {
                pass.set_pipeline(&self.mesh_pipeline);
                pass.set_vertex_buffer(0, mesh.slice(..));
                pass.draw(0..self.mesh_vertices, 0..1);
            }
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, line_buf.slice(..));
            pass.draw(0..lines.len() as u32, 0..1);
        }
        if let Some((ui, jobs, screen)) = egui {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("controls"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            ui.render(&mut pass.forget_lifetime(), jobs, screen);
        }
        self.queue.submit(Some(encoder.finish()));
        start.elapsed().as_secs_f64() * 1000.0
    }
    pub fn screenshot(
        &mut self,
        path: &std::path::Path,
        dots: &[Dot],
        caps: &[Capsule],
        volume: [f32; 3],
        marker: [f32; 2],
        camera: Camera,
        style: DotStyle,
        egui: Option<(
            &mut egui_wgpu::Renderer,
            &[egui::ClippedPrimitive],
            &egui_wgpu::ScreenDescriptor,
        )>,
    ) -> Result<f64, String> {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screenshot"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let ms = self.draw(&view, dots, caps, volume, marker, camera, style, egui);
        let padded = ((self.width * 4 + 255) / 256) * 256;
        let bytes = (padded * self.height) as u64;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read screenshot"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let map = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let mut rgba = vec![0u8; (self.width * self.height * 4) as usize];
        for row in 0..self.height as usize {
            let src = &map[row * padded as usize..row * padded as usize + self.width as usize * 4];
            rgba[row * self.width as usize * 4..(row + 1) * self.width as usize * 4]
                .copy_from_slice(src);
        }
        drop(map);
        buffer.unmap();
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&rgba))
            .map_err(|e| e.to_string())?;
        Ok(ms)
    }
}
fn make_depth(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth24Plus,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
fn scene_lines(
    caps: &[Capsule],
    colored: &[(u32, Capsule)],
    area: &[[f32; 3]],
    volume: [f32; 3],
    marker: [f32; 2],
) -> Vec<Line> {
    let mut lines = Vec::new();
    let grid = [0.19, 0.28, 0.39, 0.55];
    let box_color = [0.42, 0.58, 0.72, 0.9];
    let mut add = |a: [f32; 3], b: [f32; 3], color: [f32; 4]| {
        lines.push(Line {
            pos: [a[0], a[1], a[2], 1.0],
            color,
        });
        lines.push(Line {
            pos: [b[0], b[1], b[2], 1.0],
            color,
        });
    };
    for i in 0..=12 {
        let x = i as f32 / 12.0;
        add(
            [x * volume[0], 0.0, 0.0],
            [x * volume[0], 0.0, volume[2]],
            grid,
        );
        add(
            [0.0, 0.0, x * volume[2]],
            [volume[0], 0.0, x * volume[2]],
            grid,
        );
    }
    for &x in &[0.0, volume[0]] {
        for &y in &[0.0, volume[1]] {
            add([x, y, 0.0], [x, y, volume[2]], box_color);
        }
        for &z in &[0.0, volume[2]] {
            add([x, 0.0, z], [x, volume[1], z], box_color);
        }
    }
    for &y in &[0.0, volume[1]] {
        for &z in &[0.0, volume[2]] {
            add([0.0, y, z], [volume[0], y, z], box_color);
        }
    }
    add(
        [marker[0] - 0.15, 0.0, marker[1]],
        [marker[0] + 0.15, 0.0, marker[1]],
        [1.0, 0.35, 0.35, 1.0],
    );
    add(
        [marker[0], 0.0, marker[1] - 0.15],
        [marker[0], 0.0, marker[1] + 0.15],
        [1.0, 0.35, 0.35, 1.0],
    );
    for i in 0..area.len() {
        let mut a = area[i];
        let mut b = area[(i + 1) % area.len()];
        a[1] += 0.008;
        b[1] += 0.008;
        add(a, b, [0.28, 1.0, 0.72, 1.0]);
    }
    if colored.is_empty() {
        for c in caps {
            add(c.a, c.b, person_color(0));
        }
    } else {
        for (id, c) in colored {
            add(c.a, c.b, person_color(*id));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_opacity_scales_with_lattice_density() {
        assert!((default_rest_opacity(0.1) - 0.1).abs() < 1e-6);
        assert!((default_rest_opacity(0.05) - 0.00625).abs() < 1e-6);
        assert!((default_rest_opacity(0.2) - 0.2).abs() < 1e-6);
    }
}
