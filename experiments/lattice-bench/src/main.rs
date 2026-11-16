use bytemuck::{Pod, Zeroable};
use clap::Parser;
use lattice_bench::{
    Capsule, Dot, Params, dancer, lattice_in_volume, spatial_masks, step_rayon, step_single,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wgpu::util::DeviceExt;

#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "0.2,0.1,0.075,0.05")]
    spacings: String,
    #[arg(long, default_value_t = 600)]
    steps: usize,
    #[arg(long, default_value = "results/")]
    out: PathBuf,
    #[arg(long, default_value = "6,6,6")]
    volume: String,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuCapsules([Capsule; 32]);
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: wgpu::Adapter,
    compute: wgpu::ComputePipeline,
    render: wgpu::RenderPipeline,
    texture: wgpu::Texture,
}
impl Gpu {
    async fn new() -> Result<Self, String> {
        let backends = if cfg!(target_os = "macos") {
            wgpu::Backends::METAL
        } else {
            wgpu::Backends::VULKAN
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lattice"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let compute = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("compute"),
            compilation_options: Default::default(),
            cache: None,
        });
        let render = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::PointList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen 1920x1080"),
            size: wgpu::Extent3d {
                width: 1920,
                height: 1080,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Ok(Self {
            device,
            queue,
            adapter,
            compute,
            render,
            texture,
        })
    }
    fn resources(&self, dots: &[Dot]) -> GpuRun {
        let dot = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("dots"),
                contents: bytemuck::cast_slice(dots),
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
            });
        let cap = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capsules"),
            size: std::mem::size_of::<GpuCapsules>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let masks = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spatial masks"),
            size: (12 * 12 * 12 * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = self.compute.get_bind_group_layout(0);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: dot.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: cap.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: masks.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let render_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.render.get_bind_group_layout(1),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: dot.as_entire_binding(),
            }],
        });
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: std::mem::size_of_val(dots) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        GpuRun {
            dot,
            cap,
            masks,
            params,
            bind,
            render_bind,
            read,
            count: dots.len() as u32,
        }
    }
    fn inputs(&self, r: &GpuRun, caps: &[Capsule], mut p: Params) {
        let mut all = [Capsule::zeroed(); 32];
        all[..caps.len()].copy_from_slice(caps);
        p.count = caps.len() as u32;
        self.queue
            .write_buffer(&r.cap, 0, bytemuck::cast_slice(&all));
        self.queue
            .write_buffer(&r.masks, 0, bytemuck::cast_slice(&spatial_masks(caps)));
        self.queue
            .write_buffer(&r.params, 0, bytemuck::bytes_of(&p));
    }
    fn dispatch(&self, r: &GpuRun, read: bool, render: bool) {
        let mut e = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        if !render {
            let mut pass = e.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compute);
            pass.set_bind_group(0, &r.bind, &[]);
            pass.dispatch_workgroups(r.count.div_ceil(256), 1, 1);
        }
        if render {
            let view = self.texture.create_view(&Default::default());
            let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.render);
            pass.set_bind_group(1, &r.render_bind, &[]);
            pass.draw(0..1, 0..r.count);
        }
        if read {
            e.copy_buffer_to_buffer(
                &r.dot,
                0,
                &r.read,
                0,
                r.count as u64 * std::mem::size_of::<Dot>() as u64,
            );
        }
        self.queue.submit(Some(e.finish()));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }
    fn read(&self, r: &GpuRun) -> Vec<Dot> {
        let slice = r.read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().unwrap();
        let out = bytemuck::cast_slice::<u8, Dot>(&data).to_vec();
        drop(data);
        r.read.unmap();
        out
    }
}
struct GpuRun {
    dot: wgpu::Buffer,
    cap: wgpu::Buffer,
    masks: wgpu::Buffer,
    params: wgpu::Buffer,
    bind: wgpu::BindGroup,
    render_bind: wgpu::BindGroup,
    read: wgpu::Buffer,
    count: u32,
}
fn stats(v: &mut [f64]) -> (f64, f64) {
    v.sort_by(|a, b| a.total_cmp(b));
    (
        v.iter().sum::<f64>() / v.len() as f64,
        v[((v.len() as f64 * 0.95).ceil() as usize).saturating_sub(1)],
    )
}
fn bench_cpu(mut dots: Vec<Dot>, steps: usize, parallel: bool) -> (f64, f64) {
    let mut times = Vec::with_capacity(steps);
    for n in 0..steps {
        let c = dancer(n as f32 / 60.0);
        let now = Instant::now();
        if parallel {
            step_rayon(&mut dots, &c, Params::default());
        } else {
            step_single(&mut dots, &c, Params::default());
        }
        times.push(now.elapsed().as_secs_f64() * 1000.0);
    }
    stats(&mut times)
}
fn bench_gpu(g: &Gpu, dots: &[Dot], steps: usize, read: bool, render: bool) -> (f64, f64) {
    let r = g.resources(dots);
    let mut times = Vec::with_capacity(steps);
    for n in 0..steps {
        let c = dancer(n as f32 / 60.0);
        let now = Instant::now();
        if !render {
            g.inputs(&r, &c, Params::default());
        }
        g.dispatch(&r, read, render);
        if read {
            let _ = g.read(&r);
        }
        times.push(now.elapsed().as_secs_f64() * 1000.0);
    }
    stats(&mut times)
}
fn difference(g: &Gpu, dots: &[Dot], steps: usize) -> f32 {
    let mut cpu = dots.to_vec();
    let r = g.resources(dots);
    for n in 0..steps {
        let c = dancer(n as f32 / 60.0);
        step_single(&mut cpu, &c, Params::default());
        g.inputs(&r, &c, Params::default());
        g.dispatch(&r, n + 1 == steps, false);
    }
    let gpu = g.read(&r);
    let cpu_motion = cpu
        .iter()
        .zip(dots)
        .map(|(a, b)| {
            (a.pos[0] - b.pos[0]).abs() + (a.pos[1] - b.pos[1]).abs() + (a.pos[2] - b.pos[2]).abs()
        })
        .fold(0.0, f32::max);
    let gpu_motion = gpu
        .iter()
        .zip(dots)
        .map(|(a, b)| {
            (a.pos[0] - b.pos[0]).abs() + (a.pos[1] - b.pos[1]).abs() + (a.pos[2] - b.pos[2]).abs()
        })
        .fold(0.0, f32::max);
    eprintln!("motion CPU={cpu_motion:.9} GPU={gpu_motion:.9}");
    cpu.iter()
        .zip(gpu)
        .map(|(a, b)| {
            (0..3)
                .map(|k| (a.pos[k] - b.pos[k]).abs())
                .fold(0.0, f32::max)
        })
        .fold(0.0, f32::max)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a = Args::parse();
    let values: Vec<f32> = a
        .volume
        .split(',')
        .map(|x| x.trim().parse())
        .collect::<Result<_, _>>()?;
    if values.len() != 3 || values.iter().any(|&x| x <= 0.0) {
        return Err("--volume requires three positive dimensions".into());
    }
    let volume = [values[0], values[1], values[2]];
    if a.steps == 0 {
        return Err("--steps must be positive".into());
    }
    fs::create_dir_all(&a.out)?;
    let gpu = pollster::block_on(Gpu::new())?;
    let info = gpu.adapter.get_info();
    println!("adapter: {} | backend: {:?}", info.name, info.backend);
    let host = std::env::var("HOSTNAME").unwrap_or_else(|_| {
        std::fs::read_to_string("/etc/hostname")
            .unwrap_or_else(|_| "host".into())
            .trim()
            .into()
    });
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut md = format!(
        "# Lattice benchmark\n\nAdapter: {} ({:?})\n\nSteps: {}\n\nTimestamp: {} UTC (Unix)\n\n| Spacing (m) | Dots | Snapshot MiB | CPU single mean/p95 ms | CPU rayon mean/p95 ms | GPU compute mean/p95 ms | GPU readback mean/p95 ms | Render only mean/p95 ms | Max position difference (m) |\n|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n",
        info.name, info.backend, a.steps, stamp
    );
    let mut csv = String::from(
        "spacing_m,dots,snapshot_bytes,cpu_single_mean_ms,cpu_single_p95_ms,cpu_rayon_mean_ms,cpu_rayon_p95_ms,gpu_mean_ms,gpu_p95_ms,gpu_readback_mean_ms,gpu_readback_p95_ms,render_mean_ms,render_p95_ms,max_pos_diff_m,status\n",
    );
    for x in a.spacings.split(',') {
        let s: f32 = x.trim().parse()?;
        let dots = lattice_in_volume(volume, s);
        let bytes = std::mem::size_of_val(dots.as_slice());
        println!(
            "spacing {s}: {} dots, {:.1} MiB",
            dots.len(),
            bytes as f64 / 1048576.0
        );
        // A single path that exceeds ten minutes would make the full run impractical; cap via elapsed time.
        let start = Instant::now();
        let single = bench_cpu(dots.clone(), a.steps, false);
        if start.elapsed() > Duration::from_secs(600) {
            csv.push_str(&format!("{s},{},{bytes},,,,,,,,,,,,timeout\n", dots.len()));
            continue;
        }
        let rayon = bench_cpu(dots.clone(), a.steps, true);
        let compute = bench_gpu(&gpu, &dots, a.steps, false, false);
        let read = bench_gpu(&gpu, &dots, a.steps, true, false);
        let render = bench_gpu(&gpu, &dots, a.steps, false, true);
        let diff = difference(&gpu, &dots, a.steps);
        md.push_str(&format!("| {s} | {} | {:.2} | {:.3}/{:.3} | {:.3}/{:.3} | {:.3}/{:.3} | {:.3}/{:.3} | {:.3}/{:.3} | {:.9} |\n",dots.len(),bytes as f64/1048576.0,single.0,single.1,rayon.0,rayon.1,compute.0,compute.1,read.0,read.1,render.0,render.1,diff));
        csv.push_str(&format!("{s},{},{bytes},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{diff},ok\n",dots.len(),single.0,single.1,rayon.0,rayon.1,compute.0,compute.1,read.0,read.1,render.0,render.1));
        println!("{}", md.lines().last().unwrap_or(""));
        fs::write(a.out.join(format!("{host}-{stamp}.md")), &md)?;
        fs::write(a.out.join(format!("{host}-{stamp}.csv")), &csv)?;
    }
    fs::write(a.out.join(format!("{host}-{stamp}.md")), &md)?;
    fs::write(a.out.join(format!("{host}-{stamp}.csv")), &csv)?;
    Ok(())
}
