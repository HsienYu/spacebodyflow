use sbf_export::{
    CubeOptions, Selection, Snapshot, SurfaceOptions, SurfaceStyle, export_glb, export_ply,
    export_stl_cubes, export_stl_surface,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file_round_trip(bytes: Vec<u8>) -> Vec<u8> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "sbf-export-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, &bytes).unwrap();
    let read = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    read
}

fn snapshot(rest: Vec<[f32; 3]>, position: Vec<[f32; 3]>) -> Snapshot {
    let n = rest.len();
    Snapshot {
        volume_size_m: [6.0; 3],
        spacing_m: 0.1,
        rest,
        position,
        velocity: vec![[0.0, 1.0, 2.0]; n],
    }
}
fn small() -> Snapshot {
    snapshot(
        vec![[0.0, 0.0, 0.0], [1.0, 0.5, 2.0]],
        vec![[0.0, 0.0, 0.0], [1.2, 0.5, 2.0]],
    )
}
fn displaced() -> Selection {
    Selection::Displaced { threshold_m: None }
}
fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
fn validation_and_empty_selection() {
    let mut s = small();
    s.velocity.pop();
    assert!(s.validate().unwrap_err().to_string().contains("length"));
    let mut s = small();
    s.position[1][0] = f32::NAN;
    assert!(s.validate().unwrap_err().to_string().contains("finite"));
    s.position[1][0] = f32::INFINITY;
    assert!(s.validate().is_err());
    let mut s = small();
    s.spacing_m = 0.0;
    assert!(s.validate().is_err());
    s.spacing_m = -0.1;
    assert!(s.validate().is_err());
    let mut out = Vec::new();
    let err = export_ply(
        &small(),
        Selection::Displaced {
            threshold_m: Some(1.0),
        },
        &mut out,
    )
    .unwrap_err();
    assert!(err.to_string().contains("no dots"));
    assert!(out.is_empty());
}

#[test]
fn ply_binary_round_trip() {
    let mut bytes = Vec::new();
    let counts = export_ply(&small(), displaced(), &mut bytes).unwrap();
    let bytes = file_round_trip(bytes);
    assert_eq!((counts.dots, counts.vertices, counts.triangles), (1, 1, 0));
    let end = bytes
        .windows(11)
        .position(|w| w == b"end_header\n")
        .unwrap()
        + 11;
    let header = std::str::from_utf8(&bytes[..end]).unwrap();
    assert!(header.contains("format binary_little_endian 1.0"));
    assert!(header.contains("element vertex 1\n"));
    for name in ["x", "y", "z", "vx", "vy", "vz", "displacement"] {
        assert!(header.contains(&format!("property float {name}\n")));
    }
    assert_eq!(bytes.len(), end + 28);
    for (i, value) in [1.2, 0.5, 2.0, 0.0, 1.0, 2.0, 0.2].iter().enumerate() {
        assert!((f32_at(&bytes, end + i * 4) - value).abs() < 1e-5);
    }
    assert_eq!(&bytes[end..end + 4], &1.2f32.to_le_bytes());
}

#[test]
fn glb_header_chunks_and_accessors() {
    let mut bytes = Vec::new();
    let counts = export_glb(&small(), Selection::All, &mut bytes).unwrap();
    let bytes = file_round_trip(bytes);
    assert_eq!(counts.dots, 2);
    assert_eq!(&bytes[0..4], b"glTF");
    assert_eq!(u32_at(&bytes, 4), 2);
    assert_eq!(u32_at(&bytes, 8) as usize, bytes.len());
    let json_len = u32_at(&bytes, 12) as usize;
    assert_eq!(json_len % 4, 0);
    assert_eq!(&bytes[16..20], b"JSON");
    let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    let bin_at = 20 + json_len;
    let bin_len = u32_at(&bytes, bin_at) as usize;
    assert_eq!(bin_len % 4, 0);
    assert_eq!(&bytes[bin_at + 4..bin_at + 8], b"BIN\0");
    assert_eq!(bytes.len(), bin_at + 8 + bin_len);
    assert_eq!(doc["meshes"][0]["primitives"][0]["mode"], 0);
    assert_eq!(doc["accessors"][0]["count"], 2);
    for (axis, expected) in [0.0, 0.0, 0.0].iter().enumerate() {
        assert!((doc["accessors"][0]["min"][axis].as_f64().unwrap() - expected).abs() < 1e-5);
    }
    for (axis, expected) in [1.2, 0.5, 2.0].iter().enumerate() {
        assert!((doc["accessors"][0]["max"][axis].as_f64().unwrap() - expected).abs() < 1e-5);
    }
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"].is_number());
    assert_eq!(doc["buffers"][0]["byteLength"], bin_len);
    assert_eq!(doc["bufferViews"][0]["byteOffset"], 0);
    assert_eq!(doc["bufferViews"][1]["byteOffset"], 24);
    assert_eq!(f32_at(&bytes, bin_at + 8 + 12), 1.2);
}

fn stl_triangles(bytes: &[u8]) -> Vec<[[f32; 3]; 3]> {
    assert_eq!(bytes.len(), 84 + u32_at(bytes, 80) as usize * 50);
    (0..u32_at(bytes, 80) as usize)
        .map(|i| {
            let p = 84 + i * 50;
            std::array::from_fn(|v| std::array::from_fn(|a| f32_at(bytes, p + 12 + v * 12 + a * 4)))
        })
        .collect()
}

#[test]
fn stl_cubes_are_mm_and_twelve_triangles_each() {
    let mut bytes = Vec::new();
    let c = export_stl_cubes(
        &small(),
        Selection::All,
        CubeOptions { edge_m: Some(0.02) },
        &mut bytes,
    )
    .unwrap();
    let bytes = file_round_trip(bytes);
    assert_eq!((c.dots, c.vertices, c.triangles), (2, 72, 24));
    assert_eq!(bytes.len(), 84 + 50 * 24);
    let tris = stl_triangles(&bytes);
    let xs: Vec<f32> = tris.iter().flatten().map(|p| p[0]).collect();
    assert!(xs.iter().any(|v| (*v - 1190.0).abs() < 0.001));
    assert!(xs.iter().any(|v| (*v - 1210.0).abs() < 0.001));
    assert!(
        tris.iter()
            .flatten()
            .all(|p| p.iter().all(|x| x.is_finite()))
    );
}

fn key(p: [f32; 3]) -> [i32; 3] {
    p.map(|x| (x * 1000.0).round() as i32)
}
fn signed_volume(tris: &[[[f32; 3]; 3]]) -> f64 {
    tris.iter()
        .map(|t| {
            let a = t[0].map(|x| x as f64);
            let b = t[1].map(|x| x as f64);
            let c = t[2].map(|x| x as f64);
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}
fn assert_watertight(tris: &[[[f32; 3]; 3]]) {
    let mut edges: HashMap<([i32; 3], [i32; 3]), usize> = HashMap::new();
    for t in tris {
        for i in 0..3 {
            let mut a = key(t[i]);
            let mut b = key(t[(i + 1) % 3]);
            assert_ne!(a, b);
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            *edges.entry((a, b)).or_default() += 1;
        }
    }
    assert!(
        edges.values().all(|&n| n == 2),
        "non-manifold edges: {}",
        edges.values().filter(|&&n| n != 2).count()
    );
    assert!(signed_volume(tris) > 0.0);
}

#[test]
fn surface_single_dot_radius_and_boundary() {
    for radius in [0.2, 0.4] {
        let s = snapshot(vec![[0.0, 0.0, 0.0]], vec![[0.01, 0.0, 0.0]]);
        let mut bytes = Vec::new();
        let c = export_stl_surface(
            &s,
            Selection::All,
            SurfaceOptions {
                radius_m: Some(radius),
                iso_level: 0.0,
                style: SurfaceStyle::Smooth,
            },
            &mut bytes,
        )
        .unwrap();
        let bytes = file_round_trip(bytes);
        assert_eq!(c.dots, 1);
        let tris = stl_triangles(&bytes);
        assert_watertight(&tris);
        let min = tris
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        let max = tris
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max - min) > radius * 1000.0);
    }
}

#[test]
fn surface_sphere_volume_is_reasonable() {
    let mut rest = Vec::new();
    let mut pos = Vec::new();
    for x in -10..=10 {
        for y in -10..=10 {
            for z in -10..=10 {
                let p = [x as f32 * 0.05, y as f32 * 0.05, z as f32 * 0.05];
                if p.iter().map(|v| v * v).sum::<f32>() <= 0.4f32.powi(2) {
                    rest.push(p);
                    pos.push([p[0] + 0.02, p[1], p[2]]);
                }
            }
        }
    }
    let mut s = snapshot(rest, pos);
    s.spacing_m = 0.05;
    let mut bytes = Vec::new();
    export_stl_surface(
        &s,
        displaced(),
        SurfaceOptions {
            radius_m: Some(0.1),
            iso_level: 0.0,
            style: SurfaceStyle::Blocky,
        },
        &mut bytes,
    )
    .unwrap();
    let bytes = file_round_trip(bytes);
    let tris = stl_triangles(&bytes);
    assert_watertight(&tris);
    let expected = 4.0 / 3.0 * std::f64::consts::PI * 0.5f64.powi(3) * 1e9;
    let error = (signed_volume(&tris) - expected).abs() / expected;
    assert!(
        error < 0.3,
        "blocky dilated-region volume relative error {error}"
    );
}

#[test]
fn no_surface_for_too_small_effective_radius() {
    let mut out = Vec::new();
    let err = export_stl_surface(
        &small(),
        displaced(),
        SurfaceOptions {
            radius_m: Some(0.00001),
            iso_level: 0.9,
            style: SurfaceStyle::Smooth,
        },
        &mut out,
    )
    .unwrap_err();
    assert!(err.to_string().contains("no triangles"));
    assert!(out.is_empty());
}

#[test]
fn smooth_default_sphere_has_analytic_volume_and_boundary_closure() {
    // One dot's field is 1 - distance/radius. At radius 0.5 m and iso 0.25,
    // its exact level set is a sphere of radius 0.375 m, even at the volume edge.
    let mut s = snapshot(vec![[0.0; 3]], vec![[0.0; 3]]);
    s.spacing_m = 0.05;
    let mut bytes = Vec::new();
    let counts = export_stl_surface(
        &s,
        Selection::All,
        SurfaceOptions {
            radius_m: Some(0.5),
            iso_level: 0.25,
            ..SurfaceOptions::default()
        },
        &mut bytes,
    )
    .unwrap();
    let tris = stl_triangles(&file_round_trip(bytes));
    assert_watertight(&tris);
    assert_eq!(counts.triangles, tris.len());
    assert_eq!(counts.grid_cell_size_m, Some(0.0125));
    let expected = 4.0 / 3.0 * std::f64::consts::PI * 0.375f64.powi(3) * 1e9;
    let error = (signed_volume(&tris) - expected).abs() / expected;
    assert!(error <= 0.05, "smooth sphere relative volume error {error}");
    let max_radial_error_mm = tris
        .iter()
        .flatten()
        .map(|p| (p.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt() - 375.0).abs())
        .fold(0.0f64, f64::max);
    assert!(
        max_radial_error_mm <= 1.5,
        "smooth sphere radial error {max_radial_error_mm} mm"
    );
}

#[test]
fn blocky_style_remains_available_and_cell_size_is_reported() {
    for (n, expected) in [(1, 0.025), (10_001, 0.05), (100_001, 0.1)] {
        let s = snapshot(vec![[0.0; 3]; n], vec![[0.0; 3]; n]);
        for style in [SurfaceStyle::Blocky, SurfaceStyle::Smooth] {
            let mut out = Vec::new();
            let counts = export_stl_surface(
                &s,
                Selection::All,
                SurfaceOptions {
                    style,
                    ..SurfaceOptions::default()
                },
                &mut out,
            )
            .unwrap();
            assert!((counts.grid_cell_size_m.unwrap() - expected).abs() < 1e-6);
            assert_watertight(&stl_triangles(&file_round_trip(out)));
        }
    }
}

#[test]
fn large_snapshot_streams_without_unbounded_geometry() {
    let n = 121usize.pow(3);
    let mut rest = Vec::with_capacity(n);
    for x in 0..121 {
        for y in 0..121 {
            for z in 0..121 {
                rest.push([x as f32 * 0.05, y as f32 * 0.05, z as f32 * 0.05]);
            }
        }
    }
    let s = Snapshot {
        volume_size_m: [6.0; 3],
        spacing_m: 0.05,
        position: rest.clone(),
        velocity: vec![[0.0; 3]; n],
        rest,
    };
    let mut sink = std::io::sink();
    assert_eq!(export_ply(&s, Selection::All, &mut sink).unwrap().dots, n);
    assert_eq!(export_glb(&s, Selection::All, &mut sink).unwrap().dots, n);
    assert_eq!(
        export_stl_cubes(&s, Selection::All, CubeOptions::default(), &mut sink)
            .unwrap()
            .triangles,
        12 * n
    );
    assert_eq!(
        export_stl_surface(&s, Selection::All, SurfaceOptions::default(), &mut sink)
            .unwrap()
            .dots,
        n
    );
}
