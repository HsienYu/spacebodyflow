//! Influence mask with more than 32 capsules (several dancers).
//!
//! Before this change the per-cell mask was one u32: with more than 32 capsules every dot
//! fell back to a u32::MAX mask, so only capsules 0..31 were ever evaluated (dancers 3 and 4
//! of a 4-dancer group pushed almost nothing) and every dot tested 32 capsules (slow).
use sbf_core::lattice::{Capsule, Lattice};
use sbf_core::settings::{Settings, SimMode};

fn settings(mode: SimMode) -> Settings {
    let mut s = Settings::default();
    s.volume_size_m = [6.0, 3.0, 6.0];
    s.spacing_m = 0.2;
    s.initial_xz_m = [3.0, 3.0];
    s.mode = mode;
    s
}

/// `n` capsules spread over the floor of a 6 x 6 m volume, deterministic.
fn capsules(n: usize) -> Vec<Capsule> {
    (0..n)
        .map(|i| {
            let fx = ((i * 37) % 97) as f32 / 97.0;
            let fz = ((i * 61) % 89) as f32 / 89.0;
            let x = 0.3 + fx * 5.4;
            let z = 0.3 + fz * 5.4;
            let s = 1.0 + (i % 5) as f32 * 0.3;
            Capsule {
                a: [x, 0.2 + (i % 3) as f32 * 0.4, z],
                b: [x + 0.2, 0.9 + (i % 4) as f32 * 0.3, z - 0.1],
                va: [s, 0.3 * (i % 2) as f32, -0.5 * s],
                vb: [-0.4 * s, 0.6, 0.8 * s],
                radius: 0.12 + (i % 4) as f32 * 0.03,
            }
        })
        .collect()
}

fn run(n: usize, mode: SimMode, steps: usize, parallel: bool) -> Lattice {
    let s = settings(mode);
    let caps = capsules(n);
    let mut l = Lattice::new(&s).unwrap();
    for _ in 0..steps {
        l.step(&caps, &s, parallel);
    }
    l
}

/// FNV-1a over the bit patterns of positions and velocities.
fn digest(l: &Lattice) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in l.positions().iter().chain(l.velocities()) {
        for x in v {
            for b in x.to_bits().to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

/// Golden digests recorded from the pre-change code (u32 mask) at commit b32cb65,
/// so the new mask is proven bit-identical for 1 to 32 capsules.
#[test]
fn up_to_32_capsules_bit_identical_to_previous_mask() {
    let golden: [(usize, SimMode, u64); 6] = [
        (1, SimMode::Bounce, GOLDEN[0]),
        (15, SimMode::Bounce, GOLDEN[1]),
        (32, SimMode::Bounce, GOLDEN[2]),
        (1, SimMode::Persist, GOLDEN[3]),
        (15, SimMode::Persist, GOLDEN[4]),
        (32, SimMode::Persist, GOLDEN[5]),
    ];
    for (n, mode, want) in golden {
        for parallel in [false, true] {
            assert_eq!(
                digest(&run(n, mode, 40, parallel)),
                want,
                "{n} capsules {mode:?} parallel={parallel} changed"
            );
        }
    }
}
const GOLDEN: [u64; 6] = [
    0xf1cb0c18b9487008,
    0x22bf5ad19ec8cefe,
    0x5ae600007fe72665,
    0x415b24d749e86a69,
    0x637a990df916e804,
    0x01d17bdd05a8c959,
];

/// Prints the digests for recording GOLDEN (run with --ignored --nocapture on the old code).
#[test]
#[ignore = "records golden digests"]
fn print_golden_digests() {
    for mode in [SimMode::Bounce, SimMode::Persist] {
        for n in [1, 15, 32] {
            println!("{n} {mode:?} {:#x}", digest(&run(n, mode, 40, false)));
        }
    }
}

/// Every capsule must push the dots it touches, including indices 32 and above.
#[test]
fn capsules_beyond_32_push_dots() {
    for n in [60, 120] {
        let s = settings(SimMode::Persist);
        let caps = capsules(n);
        for probe in [33, n - 1] {
            // Only the probe capsule moves; all others are static, so any displacement near
            // the probe comes from it.
            let mut quiet = caps.clone();
            for (i, c) in quiet.iter_mut().enumerate() {
                if i != probe {
                    c.va = [0.0; 3];
                    c.vb = [0.0; 3];
                }
            }
            let mut l = Lattice::new(&s).unwrap();
            for _ in 0..10 {
                l.step(&quiet, &s, true);
            }
            let moved = l
                .rest()
                .iter()
                .zip(l.positions())
                .filter(|(r, p)| (0..3).any(|k| r[k] != p[k]))
                .count();
            assert!(moved > 0, "capsule {probe} of {n} pushed no dot");
        }
    }
}

/// Rayon and single-thread stay bit-identical with many capsules.
#[test]
fn many_capsules_parallel_matches_single_thread() {
    for n in [60, 120] {
        for mode in [SimMode::Bounce, SimMode::Persist] {
            assert_eq!(
                digest(&run(n, mode, 30, true)),
                digest(&run(n, mode, 30, false)),
                "{n} capsules {mode:?}"
            );
        }
    }
}

/// With many capsules each dot must only evaluate the capsules near it: the result must equal
/// a brute-force evaluation of every capsule (far capsules add exactly zero force).
#[test]
fn many_capsules_match_brute_force_reference() {
    let s = settings(SimMode::Bounce);
    let caps = capsules(60);
    let mut fast = Lattice::new(&s).unwrap();
    let mut slow = Lattice::new(&s).unwrap();
    for _ in 0..20 {
        fast.step(&caps, &s, true);
        slow.step_all_capsules_for_test(&caps, &s);
    }
    assert_eq!(digest(&fast), digest(&slow));
}
