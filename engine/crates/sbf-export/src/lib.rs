//! Export volume-frame lattice snapshots. X, Y and Z map directly to glTF X,
//! Y and Z: both frames are right-handed, Y-up, and measured in metres.
//! STL coordinates are multiplied by 1000 for millimetre-oriented slicers.
use std::fmt;
use std::io::{self, Write};

pub mod fluid;

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub volume_size_m: [f32; 3],
    pub spacing_m: f32,
    pub rest: Vec<[f32; 3]>,
    pub position: Vec<[f32; 3]>,
    pub velocity: Vec<[f32; 3]>,
}

#[derive(Debug)]
pub enum ExportError {
    InvalidSnapshot(&'static str),
    InvalidOption(&'static str),
    EmptySelection,
    EmptySurface,
    Cancelled,
    TooLarge,
    Io(io::Error),
}
impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSnapshot(s) => write!(f, "invalid snapshot: {s}"),
            Self::InvalidOption(s) => write!(f, "invalid export option: {s}"),
            Self::EmptySelection => write!(f, "no dots selected for export"),
            Self::EmptySurface => write!(f, "surface has no triangles"),
            Self::Cancelled => write!(f, "export cancelled"),
            Self::TooLarge => write!(f, "export exceeds format or memory limits"),
            Self::Io(e) => write!(f, "export write failed: {e}"),
        }
    }
}
impl std::error::Error for ExportError {}
impl From<io::Error> for ExportError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), ExportError> {
        if !self.spacing_m.is_finite() || self.spacing_m <= 0.0 {
            return Err(ExportError::InvalidSnapshot(
                "spacing must be finite and positive",
            ));
        }
        if self
            .volume_size_m
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.0)
        {
            return Err(ExportError::InvalidSnapshot(
                "volume size must be finite and positive",
            ));
        }
        if self.rest.len() != self.position.len() || self.rest.len() != self.velocity.len() {
            return Err(ExportError::InvalidSnapshot("array lengths differ"));
        }
        if self
            .rest
            .iter()
            .chain(&self.position)
            .chain(&self.velocity)
            .flatten()
            .any(|v| !v.is_finite())
        {
            return Err(ExportError::InvalidSnapshot(
                "coordinates and velocity must be finite",
            ));
        }
        Ok(())
    }
}

/// `Displaced` selects dots whose Euclidean displacement is strictly above the
/// threshold. `None` uses 10% of the lattice spacing.
#[derive(Clone, Copy, Debug)]
pub enum Selection {
    All,
    Displaced { threshold_m: Option<f32> },
}
impl Default for Selection {
    fn default() -> Self {
        Self::Displaced { threshold_m: None }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CubeOptions {
    pub edge_m: Option<f32>,
}
impl Default for CubeOptions {
    fn default() -> Self {
        Self { edge_m: None }
    }
}

/// `iso_level` is in [0, 1). A dot contributes field value
/// `1 - distance / radius_m`; the effective radius is
/// `radius_m * (1 - iso_level)`. Default radius is 1.5 lattice spacings,
/// default iso level is zero.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceOptions {
    pub radius_m: Option<f32>,
    pub iso_level: f32,
    pub style: SurfaceStyle,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceStyle {
    #[default]
    Smooth,
    Blocky,
}
impl Default for SurfaceOptions {
    fn default() -> Self {
        Self {
            radius_m: None,
            iso_level: 0.0,
            style: SurfaceStyle::Smooth,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExportCounts {
    pub dots: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub grid_cell_size_m: Option<f32>,
}

struct Selected<'a> {
    snapshot: &'a Snapshot,
    mode: Selection,
    threshold2: f32,
    count: usize,
}
impl<'a> Selected<'a> {
    fn new(snapshot: &'a Snapshot, mode: Selection) -> Result<Self, ExportError> {
        snapshot.validate()?;
        let threshold = match mode {
            Selection::All => 0.0,
            Selection::Displaced { threshold_m } => threshold_m.unwrap_or(snapshot.spacing_m * 0.1),
        };
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(ExportError::InvalidOption(
                "threshold must be finite and nonnegative",
            ));
        }
        let mut selected = Self {
            snapshot,
            mode,
            threshold2: threshold * threshold,
            count: 0,
        };
        selected.count = (0..snapshot.rest.len())
            .filter(|&i| selected.includes(i))
            .count();
        if selected.count == 0 {
            return Err(ExportError::EmptySelection);
        }
        Ok(selected)
    }
    fn includes(&self, i: usize) -> bool {
        match self.mode {
            Selection::All => true,
            Selection::Displaced { .. } => displacement2(self.snapshot, i) > self.threshold2,
        }
    }
    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.snapshot.rest.len()).filter(|&i| self.includes(i))
    }
}
fn displacement2(s: &Snapshot, i: usize) -> f32 {
    (0..3)
        .map(|a| (s.position[i][a] - s.rest[i][a]).powi(2))
        .sum()
}
fn write_f32(w: &mut impl Write, x: f32) -> Result<(), ExportError> {
    Ok(w.write_all(&x.to_le_bytes())?)
}
fn write_u32(w: &mut impl Write, x: u32) -> Result<(), ExportError> {
    Ok(w.write_all(&x.to_le_bytes())?)
}
fn checked_u32(n: usize) -> Result<u32, ExportError> {
    u32::try_from(n).map_err(|_| ExportError::TooLarge)
}

pub fn export_ply(
    snapshot: &Snapshot,
    selection: Selection,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let header = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty float vx\nproperty float vy\nproperty float vz\nproperty float displacement\nend_header\n",
        selected.count
    );
    writer.write_all(header.as_bytes())?;
    for i in selected.indices() {
        for v in snapshot.position[i].into_iter().chain(snapshot.velocity[i]) {
            write_f32(writer, v)?;
        }
        write_f32(writer, displacement2(snapshot, i).sqrt())?;
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices: selected.count,
        triangles: 0,
        grid_cell_size_m: None,
    })
}

/// Binary glTF 2.0 POINTS mesh, with COLOR_0 as grayscale displacement
/// normalized by the maximum displacement in this selection. POSITION is in
/// metres with unchanged volume-frame axes.
pub fn export_glb(
    snapshot: &Snapshot,
    selection: Selection,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut max_displacement = 0.0f32;
    for i in selected.indices() {
        for a in 0..3 {
            min[a] = min[a].min(snapshot.position[i][a]);
            max[a] = max[a].max(snapshot.position[i][a]);
        }
        max_displacement = max_displacement.max(displacement2(snapshot, i).sqrt());
    }
    let pos_len = selected
        .count
        .checked_mul(12)
        .ok_or(ExportError::TooLarge)?;
    let bin_len = pos_len.checked_mul(2).ok_or(ExportError::TooLarge)?;
    let _ = checked_u32(bin_len)?;
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"sbf-export"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"COLOR_0":1}},"mode":0}}]}}],"buffers":[{{"byteLength":{bin_len}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len},"target":34962}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{pos_len},"target":34962}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5126,"count":{},"type":"VEC3"}}]}}"#,
        selected.count, min[0], min[1], min[2], max[0], max[1], max[2], selected.count
    );
    let json_len = (json.len() + 3) & !3;
    let total_len = 12usize
        .checked_add(8 + json_len)
        .and_then(|v| v.checked_add(8 + bin_len))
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
    for i in selected.indices() {
        for v in snapshot.position[i] {
            write_f32(writer, v)?;
        }
    }
    for i in selected.indices() {
        let v = if max_displacement > 0.0 {
            displacement2(snapshot, i).sqrt() / max_displacement
        } else {
            0.0
        };
        for _ in 0..3 {
            write_f32(writer, v)?;
        }
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices: selected.count,
        triangles: 0,
        grid_cell_size_m: None,
    })
}

fn cube_edge(snapshot: &Snapshot, options: CubeOptions) -> Result<f32, ExportError> {
    let edge = options.edge_m.unwrap_or(snapshot.spacing_m * 0.25);
    if !edge.is_finite() || edge <= 0.0 {
        return Err(ExportError::InvalidOption(
            "cube edge must be finite and positive",
        ));
    }
    Ok(edge)
}

fn cube_faces(center: [f32; 3], edge: f32) -> [[[f32; 3]; 4]; 6] {
    let half = edge * 0.5;
    std::array::from_fn(|face| {
        let axis = face / 2;
        let sign = if face % 2 == 0 { -1.0 } else { 1.0 };
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (2, 0),
            _ => (0, 1),
        };
        let mut points = [[0.0; 3]; 4];
        for (i, (du, dv)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .into_iter()
            .enumerate()
        {
            points[i] = center;
            points[i][axis] += sign * half;
            points[i][u] += du * half;
            points[i][v] += dv * half;
        }
        if sign < 0.0 {
            [points[0], points[3], points[2], points[1]]
        } else {
            points
        }
    })
}

/// Closed triangle mesh in metres. The point export remains available through `export_ply`.
pub fn export_ply_cubes(
    snapshot: &Snapshot,
    selection: Selection,
    options: CubeOptions,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let edge = cube_edge(snapshot, options)?;
    let vertices = selected
        .count
        .checked_mul(24)
        .ok_or(ExportError::TooLarge)?;
    let triangles = selected
        .count
        .checked_mul(12)
        .ok_or(ExportError::TooLarge)?;
    let _ = checked_u32(vertices)?;
    let header = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {vertices}\nproperty float x\nproperty float y\nproperty float z\nproperty float vx\nproperty float vy\nproperty float vz\nproperty float displacement\nelement face {triangles}\nproperty list uchar int vertex_indices\nend_header\n"
    );
    writer.write_all(header.as_bytes())?;
    for i in selected.indices() {
        for face in cube_faces(snapshot.position[i], edge) {
            for point in face {
                for x in point.into_iter().chain(snapshot.velocity[i]) {
                    write_f32(writer, x)?;
                }
                write_f32(writer, displacement2(snapshot, i).sqrt())?;
            }
        }
    }
    for dot in 0..selected.count {
        for face in 0..6 {
            let start = checked_u32(dot * 24 + face * 4)?;
            for tri in [[0, 1, 2], [0, 2, 3]] {
                writer.write_all(&[3])?;
                for local in tri {
                    write_u32(writer, start + local)?;
                }
            }
        }
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices,
        triangles,
        grid_cell_size_m: None,
    })
}

/// Closed glTF triangle mesh in metres, with displacement as grayscale COLOR_0.
pub fn export_glb_cubes(
    snapshot: &Snapshot,
    selection: Selection,
    options: CubeOptions,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let edge = cube_edge(snapshot, options)?;
    let vertices = selected
        .count
        .checked_mul(24)
        .ok_or(ExportError::TooLarge)?;
    let triangles = selected
        .count
        .checked_mul(12)
        .ok_or(ExportError::TooLarge)?;
    let indices = triangles.checked_mul(3).ok_or(ExportError::TooLarge)?;
    let pos_len = vertices.checked_mul(12).ok_or(ExportError::TooLarge)?;
    let index_len = indices.checked_mul(4).ok_or(ExportError::TooLarge)?;
    let bin_len = pos_len
        .checked_mul(2)
        .and_then(|n| n.checked_add(index_len))
        .ok_or(ExportError::TooLarge)?;
    let _ = checked_u32(vertices)?;
    let _ = checked_u32(bin_len)?;
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut max_displacement = 0.0f32;
    for i in selected.indices() {
        for a in 0..3 {
            min[a] = min[a].min(snapshot.position[i][a] - edge * 0.5);
            max[a] = max[a].max(snapshot.position[i][a] + edge * 0.5);
        }
        max_displacement = max_displacement.max(displacement2(snapshot, i).sqrt());
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"sbf-export"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"COLOR_0":1}},"indices":2,"mode":4}}]}}],"buffers":[{{"byteLength":{bin_len}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len},"target":34962}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{pos_len},"target":34962}},{{"buffer":0,"byteOffset":{},"byteLength":{index_len},"target":34963}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{vertices},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5126,"count":{vertices},"type":"VEC3"}},{{"bufferView":2,"componentType":5125,"count":{indices},"type":"SCALAR"}}]}}"#,
        pos_len * 2,
        min[0],
        min[1],
        min[2],
        max[0],
        max[1],
        max[2]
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
    for i in selected.indices() {
        for face in cube_faces(snapshot.position[i], edge) {
            for point in face {
                for x in point {
                    write_f32(writer, x)?;
                }
            }
        }
    }
    for i in selected.indices() {
        let c = if max_displacement > 0.0 {
            displacement2(snapshot, i).sqrt() / max_displacement
        } else {
            0.0
        };
        for _ in 0..24 {
            for _ in 0..3 {
                write_f32(writer, c)?;
            }
        }
    }
    for dot in 0..selected.count {
        for face in 0..6 {
            let start = checked_u32(dot * 24 + face * 4)?;
            for tri in [[0, 1, 2], [0, 2, 3]] {
                for local in tri {
                    write_u32(writer, start + local)?;
                }
            }
        }
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices,
        triangles,
        grid_cell_size_m: None,
    })
}

fn stl_header(w: &mut impl Write, triangles: usize) -> Result<(), ExportError> {
    w.write_all(&[0u8; 80])?;
    write_u32(w, checked_u32(triangles)?)
}
fn triangle(w: &mut impl Write, a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Result<(), ExportError> {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !length.is_finite() || length <= 0.0 {
        return Err(ExportError::InvalidOption(
            "degenerate triangle at output precision",
        ));
    }
    for x in n.map(|x| x / length).into_iter().chain(a).chain(b).chain(c) {
        write_f32(w, x)?;
    }
    w.write_all(&[0, 0])?;
    Ok(())
}
fn face(
    w: &mut impl Write,
    center: [f32; 3],
    half: f32,
    axis: usize,
    sign: i32,
) -> Result<(), ExportError> {
    // The positive (u,v) basis has cross product along the positive axis.
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let mut p = [[0.0; 3]; 4];
    for (k, (du, dv)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        p[k] = center;
        p[k][axis] += half * sign as f32;
        p[k][u] += half * du;
        p[k][v] += half * dv;
        for a in 0..3 {
            p[k][a] *= 1000.0;
        }
    }
    if sign > 0 {
        triangle(w, p[0], p[1], p[2])?;
        triangle(w, p[0], p[2], p[3])?;
    } else {
        triangle(w, p[0], p[2], p[1])?;
        triangle(w, p[0], p[3], p[2])?;
    }
    Ok(())
}
fn grid_face(
    writer: &mut impl Write,
    grid: &Grid,
    cell: [usize; 3],
    axis: usize,
    sign: i32,
) -> Result<(), ExportError> {
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let mut points = [[0.0f32; 3]; 4];
    for (i, (du, dv)) in [(0usize, 0usize), (1, 0), (1, 1), (0, 1)]
        .into_iter()
        .enumerate()
    {
        let mut vertex = cell;
        vertex[axis] += usize::from(sign > 0);
        vertex[u] += du;
        vertex[v] += dv;
        for a in 0..3 {
            points[i][a] = ((grid.origin[a] as f64 + (vertex[a] as f64 - 0.5) * grid.step as f64)
                * 1000.0) as f32;
        }
    }
    if sign > 0 {
        triangle(writer, points[0], points[1], points[2])?;
        triangle(writer, points[0], points[2], points[3])?;
    } else {
        triangle(writer, points[0], points[2], points[1])?;
        triangle(writer, points[0], points[3], points[2])?;
    }
    Ok(())
}

/// Binary STL cubes. Default edge length is 25% of spacing.
pub fn export_stl_cubes(
    snapshot: &Snapshot,
    selection: Selection,
    options: CubeOptions,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let edge = options.edge_m.unwrap_or(snapshot.spacing_m * 0.25);
    if !edge.is_finite() || edge <= 0.0 {
        return Err(ExportError::InvalidOption(
            "cube edge must be finite and positive",
        ));
    }
    let triangles = selected
        .count
        .checked_mul(12)
        .ok_or(ExportError::TooLarge)?;
    stl_header(writer, triangles)?;
    for i in selected.indices() {
        for axis in 0..3 {
            for sign in [-1, 1] {
                face(writer, snapshot.position[i], edge / 2.0, axis, sign)?;
            }
        }
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices: triangles * 3,
        triangles,
        grid_cell_size_m: None,
    })
}

struct Grid {
    origin: [f32; 3],
    step: f32,
    dims: [usize; 3],
    occupied: Vec<u8>,
}
impl Grid {
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.dims[1] + y) * self.dims[2] + z
    }
    fn center(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        [x, y, z].map_with_index(|a, i| self.origin[i] + a as f32 * self.step)
    }
    fn exposed(&self, x: usize, y: usize, z: usize, axis: usize, sign: i32) -> bool {
        let mut p = [x as isize, y as isize, z as isize];
        p[axis] += sign as isize;
        p[axis] < 0
            || p[axis] >= self.dims[axis] as isize
            || self.occupied[self.index(p[0] as usize, p[1] as usize, p[2] as usize)] == 0
    }
    fn close_diagonal_contacts(&mut self) {
        // A checkerboard of filled/empty cells around an edge would put four
        // faces on that edge. Fill its two empty cells so the boundary remains
        // a two-manifold. Repeat because one fill can expose another square.
        loop {
            let mut additions = Vec::new();
            for a in 0..3 {
                for b in (a + 1)..3 {
                    for x in 0..self.dims[0] {
                        for y in 0..self.dims[1] {
                            for z in 0..self.dims[2] {
                                let p = [x, y, z];
                                if p[a] + 1 >= self.dims[a] || p[b] + 1 >= self.dims[b] {
                                    continue;
                                }
                                let mut pa = p;
                                pa[a] += 1;
                                let mut pb = p;
                                pb[b] += 1;
                                let mut pab = pa;
                                pab[b] += 1;
                                let ids = [
                                    self.index(p[0], p[1], p[2]),
                                    self.index(pa[0], pa[1], pa[2]),
                                    self.index(pb[0], pb[1], pb[2]),
                                    self.index(pab[0], pab[1], pab[2]),
                                ];
                                let v = ids.map(|i| self.occupied[i] != 0);
                                if v[0] && v[3] && !v[1] && !v[2] {
                                    additions.extend([ids[1], ids[2]]);
                                }
                                if v[1] && v[2] && !v[0] && !v[3] {
                                    additions.extend([ids[0], ids[3]]);
                                }
                            }
                        }
                    }
                }
            }
            if additions.is_empty() {
                break;
            }
            for id in additions {
                self.occupied[id] = 1;
            }
        }
    }
}
trait MapWithIndex {
    fn map_with_index(self, f: impl FnMut(usize, usize) -> f32) -> [f32; 3];
}
impl MapWithIndex for [usize; 3] {
    fn map_with_index(self, mut f: impl FnMut(usize, usize) -> f32) -> [f32; 3] {
        [f(self[0], 0), f(self[1], 1), f(self[2], 2)]
    }
}

const TETRAHEDRA: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 3, 2, 7],
    [0, 2, 6, 7],
    [0, 6, 4, 7],
    [0, 4, 5, 7],
    [0, 5, 1, 7],
];

struct ScalarGrid {
    origin: [f32; 3],
    step: f32,
    dims: [usize; 3],
    values: Vec<f32>,
}
impl ScalarGrid {
    fn index(&self, p: [usize; 3]) -> usize {
        (p[0] * self.dims[1] + p[1]) * self.dims[2] + p[2]
    }
    fn point(&self, id: usize) -> [f32; 3] {
        let z = id % self.dims[2];
        let y = (id / self.dims[2]) % self.dims[1];
        let x = id / (self.dims[1] * self.dims[2]);
        [x, y, z].map_with_index(|v, a| self.origin[a] + v as f32 * self.step)
    }
    fn edge_point_mm(&self, a: usize, b: usize) -> [f32; 3] {
        // Canonical endpoint order gives byte-identical vertices wherever an
        // edge is shared by tetrahedra or neighbouring grid cells.
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        let va = self.values[a] as f64;
        let vb = self.values[b] as f64;
        // Keep crossings away from iso/grid coincidences: distinct edges can
        // otherwise round to the same written f32 millimetre coordinate.
        let t = (va / (va - vb)).clamp(0.01, 0.99);
        let pa = self.point(a);
        let pb = self.point(b);
        std::array::from_fn(|axis| {
            ((pa[axis] as f64 + t * (pb[axis] - pa[axis]) as f64) * 1000.0) as f32
        })
    }
}

fn oriented_smooth_triangle(points: [[f32; 3]; 3], toward_outside: [f32; 3]) -> [[f32; 3]; 3] {
    let [a, b, c] = points;
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let dot = (0..3)
        .map(|axis| n[axis] * toward_outside[axis])
        .sum::<f32>();
    if dot >= 0.0 { [a, b, c] } else { [a, c, b] }
}

fn smooth_surface(
    selected: &Selected<'_>,
    effective: f32,
    origin: [f32; 3],
    step: f32,
    dims: [usize; 3],
    cells: usize,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let mut grid = ScalarGrid {
        origin,
        step,
        dims,
        values: vec![-2.0 * step; cells],
    };
    let reach = effective + 2.0 * step;
    let reach2 = reach * reach;
    let bias = step * 0.0001; // Keeps exact grid/iso coincidences off a tetrahedron vertex.
    for i in selected.indices() {
        let p = selected.snapshot.position[i];
        let lo: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] - reach - origin[a]) / step).ceil().max(0.0) as usize).min(dims[a] - 1)
        });
        let hi: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] + reach - origin[a]) / step).floor().max(0.0) as usize).min(dims[a] - 1)
        });
        for x in lo[0]..=hi[0] {
            let dx = origin[0] + x as f32 * step - p[0];
            let dx2 = dx * dx;
            if dx2 > reach2 {
                continue;
            }
            for y in lo[1]..=hi[1] {
                let dy = origin[1] + y as f32 * step - p[1];
                let dxy2 = dx2 + dy * dy;
                if dxy2 > reach2 {
                    continue;
                }
                for z in lo[2]..=hi[2] {
                    let dz = origin[2] + z as f32 * step - p[2];
                    let distance2 = dxy2 + dz * dz;
                    if distance2 > reach2 {
                        continue;
                    }
                    let q = [x, y, z];
                    let distance = distance2.sqrt();
                    let id = grid.index(q);
                    grid.values[id] = grid.values[id].max(effective - distance + bias);
                }
            }
        }
    }
    let mut triangles: Vec<[[f32; 3]; 3]> = Vec::new();
    for x in 0..dims[0] - 1 {
        for y in 0..dims[1] - 1 {
            for z in 0..dims[2] - 1 {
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
                        .filter(|&corner| grid.values[ids[corner]] > 0.0)
                        .collect();
                    if inside.is_empty() || inside.len() == 4 {
                        continue;
                    }
                    let outside: Vec<usize> = tet
                        .iter()
                        .copied()
                        .filter(|&corner| grid.values[ids[corner]] <= 0.0)
                        .collect();
                    let mut toward = [0.0f32; 3];
                    for &corner in &outside {
                        let p = grid.point(ids[corner]);
                        for a in 0..3 {
                            toward[a] += p[a] / outside.len() as f32;
                        }
                    }
                    for &corner in &inside {
                        let p = grid.point(ids[corner]);
                        for a in 0..3 {
                            toward[a] -= p[a] / inside.len() as f32;
                        }
                    }
                    let cross = |a: usize, b: usize| grid.edge_point_mm(ids[a], ids[b]);
                    match inside.len() {
                        1 => {
                            let p = [
                                cross(inside[0], outside[0]),
                                cross(inside[0], outside[1]),
                                cross(inside[0], outside[2]),
                            ];
                            triangles.push(oriented_smooth_triangle(p, toward));
                        }
                        3 => {
                            let p = [
                                cross(outside[0], inside[0]),
                                cross(outside[0], inside[1]),
                                cross(outside[0], inside[2]),
                            ];
                            triangles.push(oriented_smooth_triangle(p, toward));
                        }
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
    stl_header(writer, triangles.len())?;
    for [a, b, c] in &triangles {
        triangle(writer, *a, *b, *c)?;
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices: triangles.len() * 3,
        triangles: triangles.len(),
        grid_cell_size_m: Some(step),
    })
}

/// Exports the padded level set with interpolated smooth triangles by default;
/// `SurfaceStyle::Blocky` preserves the cubical face extraction.
pub fn export_stl_surface(
    snapshot: &Snapshot,
    selection: Selection,
    options: SurfaceOptions,
    writer: &mut impl Write,
) -> Result<ExportCounts, ExportError> {
    let selected = Selected::new(snapshot, selection)?;
    let radius = options.radius_m.unwrap_or(snapshot.spacing_m * 1.5);
    if !radius.is_finite() || radius <= 0.0 {
        return Err(ExportError::InvalidOption(
            "surface radius must be finite and positive",
        ));
    }
    if !options.iso_level.is_finite() || !(0.0..1.0).contains(&options.iso_level) {
        return Err(ExportError::InvalidOption("iso level must be in [0,1)"));
    }
    let effective = radius * (1.0 - options.iso_level);
    let step = if selected.count > 100_000 {
        snapshot.spacing_m
    } else if selected.count > 10_000 {
        snapshot.spacing_m * 0.5
    } else {
        snapshot.spacing_m * 0.25
    };
    if options.style == SurfaceStyle::Smooth && effective < step * 0.5 {
        return Err(ExportError::EmptySurface);
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for i in selected.indices() {
        for a in 0..3 {
            min[a] = min[a].min(snapshot.position[i][a]);
            max[a] = max[a].max(snapshot.position[i][a]);
        }
    }
    let mut origin = [0.0; 3];
    let mut dims = [0; 3];
    let mut cells = 1usize;
    for a in 0..3 {
        origin[a] = min[a] - effective - step * 2.0;
        let extent = (max[a] - min[a] + 2.0 * effective + 4.0 * step) / step;
        if !extent.is_finite() || extent > usize::MAX as f32 {
            return Err(ExportError::TooLarge);
        }
        dims[a] = extent.ceil() as usize + 1;
        cells = cells.checked_mul(dims[a]).ok_or(ExportError::TooLarge)?;
    }
    // A byte per grid sample bounds memory, including at the 5 cm full volume.
    if cells > 200_000_000 {
        return Err(ExportError::TooLarge);
    }
    if options.style == SurfaceStyle::Smooth {
        return smooth_surface(&selected, effective, origin, step, dims, cells, writer);
    }
    let mut grid = Grid {
        origin,
        step,
        dims,
        occupied: vec![0; cells],
    };
    let r2 = effective * effective;
    for i in selected.indices() {
        let p = snapshot.position[i];
        let lo: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] - effective - origin[a]) / step).ceil().max(0.0) as usize).min(dims[a] - 1)
        });
        let hi: [usize; 3] = std::array::from_fn(|a| {
            (((p[a] + effective - origin[a]) / step).floor().max(0.0) as usize).min(dims[a] - 1)
        });
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    let c = grid.center(x, y, z);
                    if (0..3).map(|a| (c[a] - p[a]).powi(2)).sum::<f32>() <= r2 {
                        let at = grid.index(x, y, z);
                        grid.occupied[at] = 1;
                    }
                }
            }
        }
    }
    grid.close_diagonal_contacts();
    let mut faces = 0usize;
    for x in 0..dims[0] {
        for y in 0..dims[1] {
            for z in 0..dims[2] {
                if grid.occupied[grid.index(x, y, z)] != 0 {
                    for axis in 0..3 {
                        for sign in [-1, 1] {
                            if grid.exposed(x, y, z, axis, sign) {
                                faces += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    if faces == 0 {
        return Err(ExportError::EmptySurface);
    }
    let triangles = faces.checked_mul(2).ok_or(ExportError::TooLarge)?;
    stl_header(writer, triangles)?;
    for x in 0..dims[0] {
        for y in 0..dims[1] {
            for z in 0..dims[2] {
                if grid.occupied[grid.index(x, y, z)] != 0 {
                    for axis in 0..3 {
                        for sign in [-1, 1] {
                            if grid.exposed(x, y, z, axis, sign) {
                                grid_face(writer, &grid, [x, y, z], axis, sign)?;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(ExportCounts {
        dots: selected.count,
        vertices: triangles * 3,
        triangles,
        grid_cell_size_m: Some(step),
    })
}
