//! Smooth, closed implicit surfaces shared by still and range exports.
use super::{
    ExportCounts, ExportError, Selected, Selection, Snapshot, TETRAHEDRA, checked_u32,
    oriented_smooth_triangle, stl_header, triangle, write_f32, write_u32,
};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

const ISO: f32 = 0.25;
const MAX_GRID_SAMPLES: usize = 20_000_000;

#[derive(Clone, Copy, Debug)]
pub struct FluidOptions {
    pub smoothness: f32,
    pub detail_m: Option<f32>,
    pub radius_m: Option<f32>,
    pub remove_below_m3: f32,
}
impl Default for FluidOptions {
    fn default() -> Self {
        Self {
            smoothness: 0.65,
            detail_m: None,
            radius_m: None,
            remove_below_m3: 0.0001,
        }
    }
}
impl FluidOptions {
    pub fn validate(&self, spacing: f32, volume: [f32; 3]) -> Result<(f32, f32), ExportError> {
        if !self.smoothness.is_finite() || !(0.0..=1.0).contains(&self.smoothness) {
            return Err(ExportError::InvalidOption("smoothness must be in [0,1]"));
        }
        let step = self.detail_m.unwrap_or(spacing * 0.25);
        if !step.is_finite() || step < spacing * 0.0999 || step > spacing {
            return Err(ExportError::InvalidOption(
                "detail must be from 0.1 to 1 lattice spacing",
            ));
        }
        let radius = self
            .radius_m
            .unwrap_or(spacing * (0.65 + 3.0 * self.smoothness));
        if !radius.is_finite() || radius < spacing * 0.1 || radius > spacing * 8.0 {
            return Err(ExportError::InvalidOption(
                "fluid radius must be from 0.1 to 8 lattice spacings",
            ));
        }
        let max_volume = volume.iter().map(|v| *v as f64).product::<f64>();
        if !self.remove_below_m3.is_finite()
            || self.remove_below_m3 < 0.0
            || self.remove_below_m3 as f64 > max_volume
        {
            return Err(ExportError::InvalidOption(
                "small-piece volume must be finite and within the volume",
            ));
        }
        Ok((step, radius))
    }
}

#[derive(Clone, Debug)]
pub struct FluidMesh {
    /// Outward triangles in metres, with shared positions bit-identical.
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// Smooth outward normals at each triangle vertex.
    pub vertex_normals: Vec<[[f32; 3]; 3]>,
    pub source_dots: usize,
    pub components: usize,
    pub cell_size_m: f32,
}
impl FluidMesh {
    fn counts(&self) -> Result<ExportCounts, ExportError> {
        Ok(ExportCounts {
            dots: self.source_dots,
            vertices: self
                .triangles
                .len()
                .checked_mul(3)
                .ok_or(ExportError::TooLarge)?,
            triangles: self.triangles.len(),
            grid_cell_size_m: Some(self.cell_size_m),
        })
    }
}

#[derive(Clone)]
struct FieldGrid {
    origin: [f32; 3],
    step: f32,
    dims: [usize; 3],
    values: Vec<f32>,
}
impl FieldGrid {
    fn index(&self, p: [usize; 3]) -> usize {
        (p[0] * self.dims[1] + p[1]) * self.dims[2] + p[2]
    }
    fn point(&self, id: usize) -> [f32; 3] {
        let z = id % self.dims[2];
        let y = (id / self.dims[2]) % self.dims[1];
        let x = id / (self.dims[1] * self.dims[2]);
        [
            self.origin[0] + x as f32 * self.step,
            self.origin[1] + y as f32 * self.step,
            self.origin[2] + z as f32 * self.step,
        ]
    }
    fn crossing(&self, a: usize, b: usize) -> [f32; 3] {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        let va = self.values[a] as f64;
        let vb = self.values[b] as f64;
        let t = (va / (va - vb)).clamp(0.01, 0.99);
        let pa = self.point(a);
        let pb = self.point(b);
        std::array::from_fn(|axis| (pa[axis] as f64 + t * (pb[axis] - pa[axis]) as f64) as f32)
    }
    fn outward_normal(&self, p: [f32; 3]) -> [f32; 3] {
        let mut lo = [0usize; 3];
        let mut t = [0.0f32; 3];
        for a in 0..3 {
            let cell = ((p[a] - self.origin[a]) / self.step).clamp(0.0, (self.dims[a] - 1) as f32);
            lo[a] = (cell.floor() as usize).min(self.dims[a] - 2);
            t[a] = (cell - lo[a] as f32).clamp(0.0, 1.0);
        }
        let mut gradient = [0.0f32; 3];
        for corner in 0..8 {
            let bits = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
            let value = self.values[self.index(std::array::from_fn(|a| lo[a] + bits[a]))];
            for axis in 0..3 {
                let sign = if bits[axis] == 0 { -1.0 } else { 1.0 };
                let mut weight = sign;
                for other in 0..3 {
                    if other != axis {
                        weight *= if bits[other] == 0 {
                            1.0 - t[other]
                        } else {
                            t[other]
                        };
                    }
                }
                gradient[axis] += value * weight;
            }
        }
        let len = gradient.iter().map(|v| v * v).sum::<f32>().sqrt();
        if len < 1e-12 {
            [0.0, 1.0, 0.0]
        } else {
            gradient.map(|v| -v / len)
        }
    }
}

fn cancelled(cancel: Option<&AtomicBool>) -> Result<(), ExportError> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(ExportError::Cancelled)
    } else {
        Ok(())
    }
}

fn grid_for_points(points: &[[f32; 3]], step: f32, radius: f32) -> Result<FieldGrid, ExportError> {
    if points.is_empty() {
        return Err(ExportError::EmptySelection);
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in points {
        for a in 0..3 {
            min[a] = min[a].min(p[a]);
            max[a] = max[a].max(p[a]);
        }
    }
    let mut origin = [0.0; 3];
    let mut dims = [0; 3];
    let mut cells = 1usize;
    for a in 0..3 {
        origin[a] = min[a] - radius - 2.0 * step;
        let extent = (max[a] - min[a] + 2.0 * radius + 4.0 * step) as f64 / step as f64;
        if !extent.is_finite() || extent > 10_000.0 {
            return Err(ExportError::TooLarge);
        }
        dims[a] = extent.ceil() as usize + 1;
        cells = cells.checked_mul(dims[a]).ok_or(ExportError::TooLarge)?;
        if cells > MAX_GRID_SAMPLES {
            return Err(ExportError::TooLarge);
        }
    }
    Ok(FieldGrid {
        origin,
        step,
        dims,
        values: vec![-ISO; cells],
    })
}

fn add_points(
    grid: &mut FieldGrid,
    points: &[[f32; 3]],
    radius: f32,
    cancel: Option<&AtomicBool>,
) -> Result<(), ExportError> {
    let r2 = radius * radius;
    for (i, p) in points.iter().enumerate() {
        if i % 256 == 0 {
            cancelled(cancel)?;
        }
        let lo: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] - radius - grid.origin[a]) / grid.step)
                .ceil()
                .max(0.0) as usize)
                .min(grid.dims[a] - 1)
        });
        let hi: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] + radius - grid.origin[a]) / grid.step)
                .floor()
                .max(0.0) as usize)
                .min(grid.dims[a] - 1)
        });
        for x in lo[0]..=hi[0] {
            let dx = grid.origin[0] + x as f32 * grid.step - p[0];
            for y in lo[1]..=hi[1] {
                let dy = grid.origin[1] + y as f32 * grid.step - p[1];
                for z in lo[2]..=hi[2] {
                    let dz = grid.origin[2] + z as f32 * grid.step - p[2];
                    let d2 = dx * dx + dy * dy + dz * dz;
                    if d2 < r2 {
                        let q = 1.0 - d2 / r2;
                        let id = grid.index([x, y, z]);
                        grid.values[id] += q * q;
                    }
                }
            }
        }
    }
    Ok(())
}

fn remove_small(
    grid: &mut FieldGrid,
    threshold_m3: f32,
    cancel: Option<&AtomicBool>,
) -> Result<usize, ExportError> {
    let mut visited = vec![false; grid.values.len()];
    let mut components = 0usize;
    let cell_volume = (grid.step as f64).powi(3);
    for start in 0..grid.values.len() {
        if start % 100_000 == 0 {
            cancelled(cancel)?;
        }
        if visited[start] || grid.values[start] <= 0.0 {
            continue;
        }
        let mut region = Vec::new();
        let mut queue = vec![start];
        visited[start] = true;
        while let Some(id) = queue.pop() {
            region.push(id);
            let z = id % grid.dims[2];
            let y = (id / grid.dims[2]) % grid.dims[1];
            let x = id / (grid.dims[1] * grid.dims[2]);
            for (axis, positive) in [
                (0, false),
                (0, true),
                (1, false),
                (1, true),
                (2, false),
                (2, true),
            ] {
                let coord = [x, y, z][axis];
                if (!positive && coord == 0) || (positive && coord + 1 >= grid.dims[axis]) {
                    continue;
                }
                let stride = match axis {
                    0 => grid.dims[1] * grid.dims[2],
                    1 => grid.dims[2],
                    _ => 1,
                };
                let next = if positive { id + stride } else { id - stride };
                if !visited[next] && grid.values[next] > 0.0 {
                    visited[next] = true;
                    queue.push(next);
                }
            }
        }
        if region.len() as f64 * cell_volume < threshold_m3 as f64 {
            for id in region {
                grid.values[id] = -ISO;
            }
        } else {
            components += 1;
        }
    }
    Ok(components)
}

fn extract(
    grid: &FieldGrid,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<[[f32; 3]; 3]>, ExportError> {
    let mut triangles = Vec::new();
    for x in 0..grid.dims[0] - 1 {
        if x % 8 == 0 {
            cancelled(cancel)?;
        }
        for y in 0..grid.dims[1] - 1 {
            for z in 0..grid.dims[2] - 1 {
                let base = [x, y, z];
                let ids: [usize; 8] = std::array::from_fn(|corner| {
                    grid.index([
                        base[0] + (corner & 1),
                        base[1] + ((corner >> 1) & 1),
                        base[2] + ((corner >> 2) & 1),
                    ])
                });
                if ids.iter().all(|&id| grid.values[id] > 0.0)
                    || ids.iter().all(|&id| grid.values[id] <= 0.0)
                {
                    continue;
                }
                for tet in TETRAHEDRA {
                    let inside: Vec<usize> = tet
                        .iter()
                        .copied()
                        .filter(|&c| grid.values[ids[c]] > 0.0)
                        .collect();
                    if inside.is_empty() || inside.len() == 4 {
                        continue;
                    }
                    let outside: Vec<usize> = tet
                        .iter()
                        .copied()
                        .filter(|&c| grid.values[ids[c]] <= 0.0)
                        .collect();
                    let mut toward = [0.0f32; 3];
                    for &c in &outside {
                        let p = grid.point(ids[c]);
                        for a in 0..3 {
                            toward[a] += p[a] / outside.len() as f32;
                        }
                    }
                    for &c in &inside {
                        let p = grid.point(ids[c]);
                        for a in 0..3 {
                            toward[a] -= p[a] / inside.len() as f32;
                        }
                    }
                    let cross = |a: usize, b: usize| grid.crossing(ids[a], ids[b]);
                    match inside.len() {
                        1 => triangles.push(oriented_smooth_triangle(
                            [
                                cross(inside[0], outside[0]),
                                cross(inside[0], outside[1]),
                                cross(inside[0], outside[2]),
                            ],
                            toward,
                        )),
                        3 => triangles.push(oriented_smooth_triangle(
                            [
                                cross(outside[0], inside[0]),
                                cross(outside[0], inside[1]),
                                cross(outside[0], inside[2]),
                            ],
                            toward,
                        )),
                        2 => {
                            let p = [
                                cross(inside[0], outside[0]),
                                cross(inside[0], outside[1]),
                                cross(inside[1], outside[1]),
                                cross(inside[1], outside[0]),
                            ];
                            triangles.push(oriented_smooth_triangle([p[0], p[1], p[2]], toward));
                            triangles.push(oriented_smooth_triangle([p[0], p[2], p[3]], toward));
                        }
                        _ => unreachable!(),
                    }
                }
            }
        }
    }
    if triangles.is_empty() {
        return Err(ExportError::EmptySurface);
    }
    Ok(triangles)
}

pub fn fluid_mesh(
    snapshot: &Snapshot,
    selection: Selection,
    options: FluidOptions,
) -> Result<FluidMesh, ExportError> {
    fluid_mesh_with_cancel(snapshot, selection, options, None)
}
pub fn fluid_mesh_with_cancel(
    snapshot: &Snapshot,
    selection: Selection,
    options: FluidOptions,
    cancel: Option<&AtomicBool>,
) -> Result<FluidMesh, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let (step, radius) = options.validate(snapshot.spacing_m, snapshot.volume_size_m)?;
    let points: Vec<[f32; 3]> = selected.indices().map(|i| snapshot.position[i]).collect();
    let mut grid = grid_for_points(&points, step, radius)?;
    add_points(&mut grid, &points, radius, cancel)?;
    let components = remove_small(&mut grid, options.remove_below_m3, cancel)?;
    let triangles = extract(&grid, cancel)?;
    let vertex_normals = triangles
        .iter()
        .map(|triangle| triangle.map(|p| grid.outward_normal(p)))
        .collect();
    Ok(FluidMesh {
        triangles,
        vertex_normals,
        source_dots: selected.count,
        components,
        cell_size_m: step,
    })
}

pub fn write_fluid_stl(
    mesh: &FluidMesh,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let counts = mesh.counts()?;
    stl_header(writer, counts.triangles)?;
    for t in &mesh.triangles {
        triangle(
            writer,
            t[0].map(|x| x * 1000.0),
            t[1].map(|x| x * 1000.0),
            t[2].map(|x| x * 1000.0),
        )?;
    }
    Ok(counts)
}
pub fn write_fluid_ply(
    mesh: &FluidMesh,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let counts = mesh.counts()?;
    let _ = checked_u32(counts.vertices)?;
    let header = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        counts.vertices, counts.triangles
    );
    writer.write_all(header.as_bytes())?;
    for (t, normals) in mesh.triangles.iter().zip(&mesh.vertex_normals) {
        for (p, n) in t.iter().zip(normals) {
            for x in p.iter().chain(n.iter()) {
                write_f32(writer, *x)?;
            }
        }
    }
    for i in 0..counts.triangles {
        writer.write_all(&[3])?;
        for j in 0..3 {
            write_u32(writer, checked_u32(i * 3 + j)?)?;
        }
    }
    Ok(counts)
}
pub fn write_fluid_glb(
    mesh: &FluidMesh,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let counts = mesh.counts()?;
    let pos_len = counts
        .vertices
        .checked_mul(12)
        .ok_or(ExportError::TooLarge)?;
    let bin_len = pos_len.checked_mul(2).ok_or(ExportError::TooLarge)?;
    let _ = checked_u32(bin_len)?;
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for t in &mesh.triangles {
        for p in t {
            for a in 0..3 {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"sbf-export"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[0.28,0.7,0.82,1.0],"metallicFactor":0.05,"roughnessFactor":0.5}}}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"material":0,"mode":4}}]}}],"buffers":[{{"byteLength":{bin_len}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len},"target":34962}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{pos_len},"target":34962}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5126,"count":{},"type":"VEC3"}}]}}"#,
        counts.vertices, min[0], min[1], min[2], max[0], max[1], max[2], counts.vertices
    );
    let json_len = (json.len() + 3) & !3;
    let total_len = 12usize
        .checked_add(8 + json_len)
        .and_then(|n| n.checked_add(8 + bin_len))
        .ok_or(ExportError::TooLarge)?;
    write_u32(writer, 0x46546c67)?;
    write_u32(writer, 2)?;
    write_u32(writer, checked_u32(total_len)?)?;
    write_u32(writer, checked_u32(json_len)?)?;
    writer.write_all(b"JSON")?;
    writer.write_all(json.as_bytes())?;
    for _ in json.len()..json_len {
        writer.write_all(b" ")?;
    }
    write_u32(writer, checked_u32(bin_len)?)?;
    writer.write_all(b"BIN\0")?;
    for t in &mesh.triangles {
        for p in t {
            for x in p {
                write_f32(writer, *x)?;
            }
        }
    }
    for normals in &mesh.vertex_normals {
        for n in normals {
            for x in n {
                write_f32(writer, *x)?;
            }
        }
    }
    Ok(counts)
}
