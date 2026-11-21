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
impl Lattice {
    /// Test oracle: one step evaluating every capsule for every dot, in index order,
    /// single-threaded. Far capsules add exactly zero force, so `step` must match it bit for bit.
    #[doc(hidden)]
    pub fn step_all_capsules_for_test(&mut self, capsules: &[Capsule], settings: &Settings) {
        let all: Vec<usize> = (0..capsules.len()).collect();
        for ((p, v), r) in self
            .position
            .iter_mut()
            .zip(&mut self.velocity)
            .zip(&self.rest)
        {
            integrate(p, v, r, capsules, all.iter().copied(), settings);
        }
    }
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Per-cell capsule bitsets over a CELL grid: `words` u64 words per cell, capsule `i` is bit
/// `i % 64` of word `i / 64`. Indices are visited in ascending order, so the force sum has the
/// same order as a full scan. Dots outside the volume, or a grid too large to allocate,
/// evaluate every capsule.
struct Masks {
    bits: Vec<u64>,
    words: usize,
    dims: [usize; 3],
    volume: [f32; 3],
    count: usize,
    all: bool,
}
const MAX_MASK_WORDS: usize = 4_000_000;
impl Masks {
    fn new(caps: &[Capsule], volume: [f32; 3]) -> Self {
        let dims = volume.map(|v| (v / CELL).ceil() as usize);
        let words = caps.len().div_ceil(64).max(1);
        let total = dims
            .iter()
            .try_fold(1usize, |n, &d| n.checked_mul(d))
            .and_then(|cells| cells.checked_mul(words));
        let all = total.is_none_or(|n| n > MAX_MASK_WORDS);
        let mut bits = if all {
            Vec::new()
        } else {
            vec![0u64; total.unwrap()]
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
                let (word, bit) = (i / 64, 1u64 << (i % 64));
                for z in lo[2]..=hi[2] {
                    for y in lo[1]..=hi[1] {
                        for x in lo[0]..=hi[0] {
                            bits[(x + dims[0] * (y + dims[1] * z)) * words + word] |= bit;
                        }
                    }
                }
            }
        }
        Self {
            bits,
            words,
            dims,
            volume,
            count: caps.len(),
            all,
        }
    }
    /// The cell's words, or None when every capsule must be evaluated.
    fn at(&self, p: [f32; 3]) -> Option<&[u64]> {
        if self.all || (0..3).any(|k| p[k] < 0.0 || p[k] >= self.volume[k]) {
            return None;
        }
        let xyz = p.map(|x| (x / CELL) as usize);
        let cell = xyz[0] + self.dims[0] * (xyz[1] + self.dims[1] * xyz[2]);
        Some(&self.bits[cell * self.words..(cell + 1) * self.words])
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
    match masks.at(*pos) {
        None => integrate(pos, vel, rest, caps, 0..masks.count, s),
        Some(words) => {
            let indices = words.iter().enumerate().flat_map(|(w, &word)| {
                let mut bits = word;
                std::iter::from_fn(move || {
                    if bits == 0 {
                        return None;
                    }
                    let i = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    Some(w * 64 + i)
                })
            });
            integrate(pos, vel, rest, caps, indices, s);
        }
    }
}
/// Sum the forces of the given capsules (ascending index order) and integrate one step.
fn integrate(
    pos: &mut [f32; 3],
    vel: &mut [f32; 3],
    rest: &[f32; 3],
    caps: &[Capsule],
    indices: impl Iterator<Item = usize>,
    s: &Settings,
) {
    let mut force = [0.0f32; 3];
    for i in indices {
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
