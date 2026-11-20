use crate::settings::{FIXED_DT, Settings, SimMode};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

const CELL: f32 = 0.5;

/// A moving bone capsule in volume coordinates, metres and metres/second.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capsule {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub va: [f32; 3],
    pub vb: [f32; 3],
    pub radius: f32,
}

/// Authoritative dot state. Each slice has the same stable x-fastest order.
#[derive(Clone, Debug)]
pub struct Lattice {
    rest: Vec<[f32; 3]>,
    position: Vec<[f32; 3]>,
    velocity: Vec<[f32; 3]>,
}
impl Lattice {
    pub fn new(settings: &Settings) -> Result<Self, String> {
        let count = settings.validate()?;
        let dims: Vec<usize> = settings
            .volume_size_m
            .iter()
            .map(|&v| ((f64::from(v) / f64::from(settings.spacing_m)) + 1e-5).floor() as usize + 1)
            .collect();
        let mut rest = Vec::with_capacity(count);
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    rest.push([
                        x as f32 * settings.spacing_m,
                        y as f32 * settings.spacing_m,
                        z as f32 * settings.spacing_m,
                    ]);
                }
            }
        }
        Ok(Self {
            position: rest.clone(),
            velocity: vec![[0.0; 3]; count],
            rest,
        })
    }
    pub fn rest(&self) -> &[[f32; 3]] {
        &self.rest
    }
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.position
    }
    pub fn velocities(&self) -> &[[f32; 3]] {
        &self.velocity
    }
    pub(crate) fn restore(&mut self, index: usize, pos: [f32; 3], vel: [f32; 3]) {
        self.position[index] = pos;
        self.velocity[index] = vel;
    }
    /// Advance exactly one 60 Hz step; per-dot updates have no shared reductions.
    pub fn step(&mut self, capsules: &[Capsule], settings: &Settings, parallel: bool) {
        let masks = Masks::new(capsules, settings.volume_size_m);
        if parallel && self.rest.len() > 10_000 {
            self.position
                .par_iter_mut()
                .zip(self.velocity.par_iter_mut())
                .zip(self.rest.par_iter())
                .for_each(|((p, v), r)| update(p, v, r, capsules, &masks, settings));
        } else {
            for ((p, v), r) in self
                .position
                .iter_mut()
                .zip(&mut self.velocity)
                .zip(&self.rest)
            {
                update(p, v, r, capsules, &masks, settings);
            }
        }
    }
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

struct Masks {
    bits: Vec<u32>,
    dims: [usize; 3],
    volume: [f32; 3],
    all: bool,
}
impl Masks {
    fn new(caps: &[Capsule], volume: [f32; 3]) -> Self {
        let dims = volume.map(|v| (v / CELL).ceil() as usize);
        let cells = dims.iter().try_fold(1usize, |n, &d| n.checked_mul(d));
        let all = caps.len() > 32 || cells.is_none_or(|n| n > 1_000_000);
        let mut bits = if all {
            Vec::new()
        } else {
            vec![0u32; cells.unwrap()]
        };
        if !all {
            for (i, c) in caps.iter().enumerate() {
                if !c.radius.is_finite() || c.radius <= 0.0 {
                    continue;
                }
                let lo = std::array::from_fn::<_, 3, _>(|k| {
                    ((c.a[k].min(c.b[k]) - c.radius) / CELL).floor().max(0.0) as usize
                });
                let hi = std::array::from_fn::<_, 3, _>(|k| {
                    ((c.a[k].max(c.b[k]) + c.radius) / CELL)
                        .floor()
                        .max(0.0)
                        .min((dims[k] - 1) as f32) as usize
                });
                if (0..3).any(|k| lo[k] >= dims[k] || hi[k] < lo[k]) {
                    continue;
                }
                for z in lo[2]..=hi[2] {
                    for y in lo[1]..=hi[1] {
                        for x in lo[0]..=hi[0] {
                            bits[x + dims[0] * (y + dims[1] * z)] |= 1u32 << i;
                        }
                    }
                }
            }
        }
        Self {
            bits,
            dims,
            volume,
            all,
        }
    }
    fn at(&self, p: [f32; 3]) -> u32 {
        if self.all || (0..3).any(|k| p[k] < 0.0 || p[k] >= self.volume[k]) {
            return u32::MAX;
        }
        let xyz = p.map(|x| (x / CELL) as usize);
        self.bits[xyz[0] + self.dims[0] * (xyz[1] + self.dims[1] * xyz[2])]
    }
}
fn update(
    pos: &mut [f32; 3],
    vel: &mut [f32; 3],
    rest: &[f32; 3],
    caps: &[Capsule],
    masks: &Masks,
    s: &Settings,
) {
    let mut force = [0.0f32; 3];
    let mut bits = masks.at(*pos);
    while bits != 0 {
        let i = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        let Some(c) = caps.get(i) else { continue };
        if c.radius <= 0.0 {
            continue;
        }
        let ab = sub(c.b, c.a);
        let ap = sub(*pos, c.a);
        let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0.0, 1.0);
        let nearest = [c.a[0] + ab[0] * t, c.a[1] + ab[1] * t, c.a[2] + ab[2] * t];
        let delta = sub(*pos, nearest);
        let q = (dot(delta, delta).sqrt() / c.radius).clamp(0.0, 1.0);
        let falloff = 1.0 - q * q * (3.0 - 2.0 * q);
        for k in 0..3 {
            force[k] += (c.va[k] + (c.vb[k] - c.va[k]) * t) * falloff * s.sensitivity;
        }
    }
    for k in 0..3 {
        let spring = if s.mode == SimMode::Bounce {
            s.stiffness * (rest[k] - pos[k])
        } else {
            0.0
        };
        let drag = if s.mode == SimMode::Bounce {
            s.damping * (1.0 - s.restitution * 0.5)
        } else {
            s.damping
        };
        vel[k] += (force[k] + spring - drag * vel[k]) * FIXED_DT;
        pos[k] += vel[k] * FIXED_DT;
    }
}
