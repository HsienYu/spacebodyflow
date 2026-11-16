use bytemuck::{Pod, Zeroable};
use rayon::prelude::*;

pub const VOLUME: [f32; 3] = [6.0; 3];
const CELL: f32 = 0.5;
const CELLS: usize = 12;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Dot {
    pub rest: [f32; 4],
    pub pos: [f32; 4],
    pub vel: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Capsule {
    pub a: [f32; 4], // xyz, radius
    pub b: [f32; 4],
    pub va: [f32; 4],
    pub vb: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Params {
    pub dt: f32,
    pub sensitivity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub restitution: f32,
    pub mode: u32,
    pub count: u32,
    pub _pad: u32,
}
impl Default for Params {
    fn default() -> Self {
        Self {
            dt: 1.0 / 60.0,
            sensitivity: 1.0,
            stiffness: 25.0,
            damping: 8.0,
            restitution: 0.3,
            mode: 0,
            count: 0,
            _pad: 0,
        }
    }
}

pub fn lattice(spacing: f32) -> Vec<Dot> {
    lattice_in_volume(VOLUME, spacing)
}

pub fn lattice_in_volume(volume: [f32; 3], spacing: f32) -> Vec<Dot> {
    assert!(spacing > 0.0 && volume.iter().all(|&v| v > 0.0));
    let dims: Vec<usize> = volume
        .iter()
        .map(|&x| (x / spacing).floor() as usize + 1)
        .collect();
    let mut out = Vec::with_capacity(dims.iter().product());
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let p = [
                    x as f32 * spacing,
                    y as f32 * spacing,
                    z as f32 * spacing,
                    0.0,
                ];
                out.push(Dot {
                    rest: p,
                    pos: p,
                    vel: [0.0; 4],
                });
            }
        }
    }
    out
}

fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// One bit per capsule in each 0.5 m cell. Rebuilt once per input frame.
pub fn spatial_masks(capsules: &[Capsule]) -> Vec<u32> {
    assert!(capsules.len() <= 32);
    let mut masks = vec![0u32; CELLS * CELLS * CELLS];
    for (i, c) in capsules.iter().enumerate() {
        let r = c.a[3].max(0.0);
        let lo = (0..3)
            .map(|k| ((c.a[k].min(c.b[k]) - r) / CELL).floor().max(0.0) as usize)
            .collect::<Vec<_>>();
        let hi = (0..3)
            .map(|k| {
                ((c.a[k].max(c.b[k]) + r) / CELL)
                    .floor()
                    .min((CELLS - 1) as f32)
                    .max(0.0) as usize
            })
            .collect::<Vec<_>>();
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    masks[x + CELLS * (y + CELLS * z)] |= 1 << i;
                }
            }
        }
    }
    masks
}
fn mask_at(p: [f32; 4], masks: &[u32]) -> u32 {
    if (0..3).any(|k| p[k] < 0.0 || p[k] >= VOLUME[k]) {
        return u32::MAX;
    }
    let x = (p[0] / CELL) as usize;
    let y = (p[1] / CELL) as usize;
    let z = (p[2] / CELL) as usize;
    masks[x + CELLS * (y + CELLS * z)]
}
fn update(dot_state: &mut Dot, capsules: &[Capsule], masks: &[u32], p: Params) {
    let mut force = [0.0f32; 3];
    let mut bits = mask_at(dot_state.pos, masks);
    while bits != 0 {
        let i = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        if i >= capsules.len() {
            continue;
        }
        let c = &capsules[i];
        let ab = sub(c.b, c.a);
        let ap = sub(dot_state.pos, c.a);
        let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0.0, 1.0);
        let nearest = [c.a[0] + ab[0] * t, c.a[1] + ab[1] * t, c.a[2] + ab[2] * t];
        let delta = [
            dot_state.pos[0] - nearest[0],
            dot_state.pos[1] - nearest[1],
            dot_state.pos[2] - nearest[2],
        ];
        let radius = c.a[3].max(0.0);
        if radius > 0.0 {
            let q = (dot(delta, delta).sqrt() / radius).clamp(0.0, 1.0);
            let falloff = 1.0 - (q * q * (3.0 - 2.0 * q));
            for (k, f) in force.iter_mut().enumerate() {
                *f += (c.va[k] + (c.vb[k] - c.va[k]) * t) * falloff * p.sensitivity;
            }
        }
    }
    for (k, f) in force.into_iter().enumerate() {
        // Capsule velocity is a target flow; the acceleration scale is per second.
        let spring = if p.mode == 0 {
            p.stiffness * (dot_state.rest[k] - dot_state.pos[k])
        } else {
            0.0
        };
        let drag = if p.mode == 0 {
            p.damping * (1.0 - p.restitution.clamp(0.0, 1.0) * 0.5)
        } else {
            p.damping
        };
        dot_state.vel[k] += (f + spring - drag * dot_state.vel[k]) * p.dt;
        dot_state.pos[k] += dot_state.vel[k] * p.dt;
    }
}
pub fn step_single(dots: &mut [Dot], capsules: &[Capsule], mut p: Params) {
    p.count = capsules.len() as u32;
    let masks = spatial_masks(capsules);
    for d in dots {
        update(d, capsules, &masks, p);
    }
}
pub fn step_rayon(dots: &mut [Dot], capsules: &[Capsule], mut p: Params) {
    p.count = capsules.len() as u32;
    let masks = spatial_masks(capsules);
    dots.par_iter_mut()
        .for_each(|d| update(d, capsules, &masks, p));
}

pub fn dancer(t: f32) -> Vec<Capsule> {
    let turn = 0.65 * (t * 0.55).sin();
    let (sn, cs) = turn.sin_cos();
    let crouch = 0.45 * ((t * 1.2).sin().max(0.0));
    let jump = 0.35 * ((t * 1.8).sin().max(0.0));
    let center = [
        3.0 + 0.5 * (t * 0.4).sin(),
        0.0,
        3.0 + 0.45 * (t * 0.37).cos(),
    ];
    let transform = |p: [f32; 3]| -> [f32; 4] {
        [
            center[0] + p[0] * cs - p[2] * sn,
            p[1] - crouch + jump,
            center[2] + p[0] * sn + p[2] * cs,
            0.0,
        ]
    };
    let swing = (t * 3.0).sin();
    let fast = (t * 7.0).sin();
    let pts = [
        [0.0, 1.0, 0.0],
        [0.0, 1.5, 0.0],
        [0.0, 1.85, 0.0],
        [0.0, 2.05, 0.0],
        [-0.3, 1.52, 0.0],
        [-0.58, 1.28 + 0.28 * swing, 0.0],
        [-0.8, 1.05 + 0.65 * fast, 0.1],
        [0.3, 1.52, 0.0],
        [0.58, 1.28 - 0.28 * swing, 0.0],
        [0.8, 1.05 - 0.65 * fast, -0.1],
        [-0.2, 1.0, 0.0],
        [-0.25, 0.55 + 0.2 * swing, 0.1],
        [-0.28, 0.08, 0.1 + 0.25 * swing],
        [0.2, 1.0, 0.0],
        [0.25, 0.55 - 0.2 * swing, -0.1],
        [0.28, 0.08, -0.1 - 0.25 * swing],
        [-0.78, 0.98 + 0.62 * fast, 0.12],
        [0.78, 0.98 - 0.62 * fast, -0.12],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (2, 4),
        (4, 5),
        (5, 6),
        (2, 7),
        (7, 8),
        (8, 9),
        (0, 10),
        (10, 11),
        (11, 12),
        (0, 13),
        (13, 14),
        (14, 15),
    ];
    let h = 1.0 / 600.0;
    edges
        .iter()
        .map(|&(a, b)| {
            let pa = transform(pts[a]);
            let pb = transform(pts[b]);
            // Analytic-like finite difference of the same deterministic pose path.
            let future = pose_point(t + h, a);
            let future_b = pose_point(t + h, b);
            let mut va = [0.0; 4];
            let mut vb = [0.0; 4];
            for k in 0..3 {
                va[k] = (future[k] - pa[k]) / h;
                vb[k] = (future_b[k] - pb[k]) / h;
            }
            let mut aa = pa;
            let bb = pb;
            aa[3] = if a == 3 || b == 3 { 0.2 } else { 0.16 };
            Capsule {
                a: aa,
                b: bb,
                va,
                vb,
            }
        })
        .collect()
}
fn pose_point(t: f32, idx: usize) -> [f32; 4] {
    // Reuse the pose generator at t without recursively computing velocity.
    let turn = 0.65 * (t * 0.55).sin();
    let (sn, cs) = turn.sin_cos();
    let crouch = 0.45 * (t * 1.2).sin().max(0.0);
    let jump = 0.35 * (t * 1.8).sin().max(0.0);
    let center = [
        3.0 + 0.5 * (t * 0.4).sin(),
        0.0,
        3.0 + 0.45 * (t * 0.37).cos(),
    ];
    let swing = (t * 3.0).sin();
    let fast = (t * 7.0).sin();
    let p = match idx {
        0 => [0.0, 1.0, 0.0],
        1 => [0.0, 1.5, 0.0],
        2 => [0.0, 1.85, 0.0],
        3 => [0.0, 2.05, 0.0],
        4 => [-0.3, 1.52, 0.0],
        5 => [-0.58, 1.28 + 0.28 * swing, 0.0],
        6 => [-0.8, 1.05 + 0.65 * fast, 0.1],
        7 => [0.3, 1.52, 0.0],
        8 => [0.58, 1.28 - 0.28 * swing, 0.0],
        9 => [0.8, 1.05 - 0.65 * fast, -0.1],
        10 => [-0.2, 1.0, 0.0],
        11 => [-0.25, 0.55 + 0.2 * swing, 0.1],
        12 => [-0.28, 0.08, 0.1 + 0.25 * swing],
        13 => [0.2, 1.0, 0.0],
        14 => [0.25, 0.55 - 0.2 * swing, -0.1],
        15 => [0.28, 0.08, -0.1 - 0.25 * swing],
        16 => [-0.78, 0.98 + 0.62 * fast, 0.12],
        _ => [0.78, 0.98 - 0.62 * fast, -0.12],
    };
    [
        center[0] + p[0] * cs - p[2] * sn,
        p[1] - crouch + jump,
        center[2] + p[0] * sn + p[2] * cs,
        0.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Capsule {
        Capsule {
            a: [1.0, 1.0, 1.0, 0.5],
            b: [1.0, 2.0, 1.0, 0.0],
            va: [2.0, 0.0, 0.0, 0.0],
            vb: [2.0, 0.0, 0.0, 0.0],
        }
    }
    fn bits(a: &[Dot], b: &[Dot]) -> bool {
        bytemuck::cast_slice::<Dot, u8>(a) == bytemuck::cast_slice::<Dot, u8>(b)
    }
    #[test]
    fn custom_volume_dimensions() {
        let d = lattice_in_volume([1.0, 2.0, 0.5], 0.5);
        assert_eq!(d.len(), 3 * 5 * 2);
        assert_eq!(d.last().unwrap().rest[..3], [1.0, 2.0, 0.5]);
    }
    #[test]
    fn dancer_is_active() {
        let c = dancer(0.0);
        assert_eq!(c.len(), 15);
        assert!(c.iter().any(|x| x.va[..3].iter().any(|v| v.abs() > 0.1)));
    }
    #[test]
    fn deterministic() {
        let mut a = lattice(0.2);
        let mut b = a.clone();
        for _ in 0..20 {
            step_single(&mut a, &[sample()], Params::default());
            step_single(&mut b, &[sample()], Params::default());
        }
        assert!(bits(&a, &b));
    }
    #[test]
    fn rayon_is_bit_identical() {
        let mut a = lattice(0.2);
        let mut b = a.clone();
        for n in 0..20 {
            let c = dancer(n as f32 / 60.0);
            step_single(&mut a, &c, Params::default());
            step_rayon(&mut b, &c, Params::default());
        }
        assert!(bits(&a, &b));
    }
    #[test]
    fn persist_stays_displaced() {
        let mut d = vec![Dot {
            rest: [1.0, 1.5, 1.0, 0.0],
            pos: [1.0, 1.5, 1.0, 0.0],
            vel: [0.0; 4],
        }];
        let p = Params {
            mode: 1,
            ..Default::default()
        };
        for _ in 0..30 {
            step_single(&mut d, &[sample()], p);
        }
        for _ in 0..300 {
            step_single(&mut d, &[], p);
        }
        assert!(d[0].pos[0] > 1.01);
        assert!(d[0].vel[0].abs() < 0.001);
    }
    #[test]
    fn bounce_returns_to_rest() {
        let mut d = vec![Dot {
            rest: [1.0, 1.5, 1.0, 0.0],
            pos: [1.5, 1.5, 1.0, 0.0],
            vel: [0.0; 4],
        }];
        for _ in 0..300 {
            step_single(&mut d, &[], Params::default());
        }
        assert!((d[0].pos[0] - 1.0).abs() < 0.001);
    }
    #[test]
    fn outside_reach_untouched() {
        let mut d = vec![Dot {
            rest: [5.0, 5.0, 5.0, 0.0],
            pos: [5.0, 5.0, 5.0, 0.0],
            vel: [0.0; 4],
        }];
        let before = d.clone();
        step_single(&mut d, &[sample()], Params::default());
        assert!(bits(&d, &before));
    }
    #[test]
    fn no_influencers_rest_unchanged() {
        let mut d = lattice(0.2);
        let before = d.clone();
        step_single(&mut d, &[], Params::default());
        assert!(bits(&d, &before));
    }
}
