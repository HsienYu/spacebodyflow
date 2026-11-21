use sbf_export::fluid::{
    FluidOptions, fluid_mesh, write_fluid_glb, write_fluid_ply, write_fluid_stl,
};
use sbf_export::{ExportError, Selection, Snapshot};
use std::collections::HashMap;

fn snapshot(points: &[[f32; 3]]) -> Snapshot {
    Snapshot {
        volume_size_m: [2.0; 3],
        spacing_m: 0.1,
        rest: points.iter().map(|p| [p[0] - 0.02, p[1], p[2]]).collect(),
        position: points.to_vec(),
        velocity: vec![[0.0; 3]; points.len()],
    }
}
fn options(smoothness: f32) -> FluidOptions {
    FluidOptions {
        smoothness,
        detail_m: Some(0.01),
        radius_m: Some(0.2),
        remove_below_m3: 0.0,
    }
}
fn volume(tris: &[[[f32; 3]; 3]]) -> f64 {
    tris.iter()
        .map(|t| {
            let [a, b, c] = t.map(|p| p.map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}
fn exact_closed(tris: &[[[f32; 3]; 3]]) {
    let mut edges = HashMap::<([u32; 3], [u32; 3]), usize>::new();
    for t in tris {
        let p = t.map(|v| v.map(f32::to_bits));
        let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        assert!(cross.iter().any(|x| x.abs() > 1e-12), "zero-area triangle");
        for i in 0..3 {
            assert_ne!(p[i], p[(i + 1) % 3]);
            *edges.entry((p[i], p[(i + 1) % 3])).or_default() += 1;
        }
    }
    assert!(
        edges
            .iter()
            .all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1)),
        "unmatched directed edges"
    );
    assert!(volume(tris) > 0.0);
}
fn written_stl_triangles(bytes: &[u8]) -> Vec<[[f32; 3]; 3]> {
    bytes[84..]
        .chunks_exact(50)
        .map(|record| {
            std::array::from_fn(|vertex| {
                std::array::from_fn(|axis| {
                    let offset = 12 + vertex * 12 + axis * 4;
                    f32::from_le_bytes(record[offset..offset + 4].try_into().unwrap())
                })
            })
        })
        .collect()
}

#[test]
fn flow_tube_is_compact_closed_and_robust_to_stationary_stretches() {
    use sbf_export::fluid::flow_line_mesh;
    let path = vec![
        [0.0, 0.0, 0.0],
        [0.15, 0.0, 0.0],
        [0.15, 0.0, 0.0],
        [0.15, 0.0, 0.0],
        [0.3, 0.1, 0.0],
        [0.45, 0.15, 0.1],
    ];
    let built = flow_line_mesh(&[path.clone()], 0.025, 0.01, 1).unwrap();
    assert!(
        built.mesh.triangles.len() < 2000,
        "flow tube is too dense: {} triangles",
        built.mesh.triangles.len()
    );
    let mut stl = Vec::new();
    write_fluid_stl(&built.mesh, &mut stl).unwrap();
    exact_closed(&written_stl_triangles(&stl));
    let again = flow_line_mesh(&[path], 0.025, 0.01, 1).unwrap();
    let mut same = Vec::new();
    write_fluid_stl(&again.mesh, &mut same).unwrap();
    assert_eq!(stl, same);
}

#[test]
fn fluid_single_dot_is_closed_near_analytic_iso_sphere() {
    let mesh = fluid_mesh(&snapshot(&[[0.5, 0.5, 0.5]]), Selection::All, options(0.5)).unwrap();
    exact_closed(&mesh.triangles);
    assert_eq!(mesh.components, 1);
    let iso_radius = 0.2f64 / 2f64.sqrt();
    let analytic = 4.0 / 3.0 * std::f64::consts::PI * iso_radius.powi(3);
    assert!((volume(&mesh.triangles) - analytic).abs() / analytic < 0.05);
}

#[test]
fn fluid_smoothness_merges_close_dots_and_remove_small_pieces_drops_islands() {
    let pair = snapshot(&[[0.5, 0.5, 0.5], [0.72, 0.5, 0.5]]);
    let low = fluid_mesh(
        &pair,
        Selection::All,
        FluidOptions {
            radius_m: None,
            ..options(0.0)
        },
    )
    .unwrap();
    let high = fluid_mesh(
        &pair,
        Selection::All,
        FluidOptions {
            radius_m: None,
            ..options(1.0)
        },
    )
    .unwrap();
    assert_eq!(low.components, 2);
    assert_eq!(high.components, 1);
    exact_closed(&high.triangles);
    let islands = snapshot(&[
        [0.4, 0.5, 0.5],
        [0.5, 0.5, 0.5],
        [0.6, 0.5, 0.5],
        [1.5, 0.5, 0.5],
    ]);
    let full = fluid_mesh(&islands, Selection::All, options(0.5)).unwrap();
    let cleaned = fluid_mesh(
        &islands,
        Selection::All,
        FluidOptions {
            remove_below_m3: 0.015,
            ..options(0.5)
        },
    )
    .unwrap();
    assert_eq!(full.components, 2);
    assert_eq!(cleaned.components, 1);
    assert!(cleaned.triangles.len() < full.triangles.len());
    exact_closed(&cleaned.triangles);
}

#[test]
fn fluid_formats_share_the_mesh_and_keep_units() {
    let mesh = fluid_mesh(&snapshot(&[[0.5, 0.5, 0.5]]), Selection::All, options(0.5)).unwrap();
    let mut stl = Vec::new();
    let mut ply = Vec::new();
    let mut glb = Vec::new();
    let cs = write_fluid_stl(&mesh, &mut stl).unwrap();
    let cp = write_fluid_ply(&mesh, &mut ply).unwrap();
    let cg = write_fluid_glb(&mesh, &mut glb).unwrap();
    assert_eq!(cs.triangles, mesh.triangles.len());
    assert_eq!(cp.triangles, cs.triangles);
    assert_eq!(cg.triangles, cs.triangles);
    assert_eq!(stl.len(), 84 + cs.triangles * 50);
    exact_closed(&written_stl_triangles(&stl));
    assert_eq!(&glb[..4], b"glTF");
    assert!(String::from_utf8_lossy(&ply[..200]).contains("element face"));
    let stl_x = f32::from_le_bytes(stl[96..100].try_into().unwrap());
    let header_end = ply.windows(11).position(|w| w == b"end_header\n").unwrap() + 11;
    let ply_x = f32::from_le_bytes(ply[header_end..header_end + 4].try_into().unwrap());
    assert!((stl_x - ply_x * 1000.0).abs() < 0.01);
    let mut stl2 = Vec::new();
    write_fluid_stl(&mesh, &mut stl2).unwrap();
    assert_eq!(stl, stl2, "same mesh must give identical bytes");
}
#[test]
fn fluid_ply_shares_smooth_normals_at_shared_vertices() {
    let mesh = fluid_mesh(&snapshot(&[[0.5, 0.5, 0.5]]), Selection::All, options(0.5)).unwrap();
    let mut ply = Vec::new();
    write_fluid_ply(&mesh, &mut ply).unwrap();
    let start = ply.windows(11).position(|w| w == b"end_header\n").unwrap() + 11;
    let mut normals = HashMap::<[u32; 3], [u32; 3]>::new();
    for record in ply[start..start + mesh.triangles.len() * 3 * 24].chunks_exact(24) {
        let values: [f32; 6] = std::array::from_fn(|i| {
            f32::from_le_bytes(record[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let position: [f32; 3] = values[..3].try_into().unwrap();
        let normal: [f32; 3] = values[3..].try_into().unwrap();
        let position: [u32; 3] = position.map(f32::to_bits);
        let normal = normal.map(f32::to_bits);
        if let Some(previous) = normals.insert(position, normal) {
            assert_eq!(previous, normal, "shared vertex has a sharp normal seam");
        }
    }
}

#[test]
fn fluid_options_reject_hostile_values_before_allocation() {
    let s = snapshot(&[[0.5, 0.5, 0.5]]);
    for value in [f32::NAN, -1.0, f32::INFINITY, 1e30] {
        for o in [
            FluidOptions {
                smoothness: value,
                ..options(0.5)
            },
            FluidOptions {
                detail_m: Some(value),
                ..options(0.5)
            },
            FluidOptions {
                radius_m: Some(value),
                ..options(0.5)
            },
            FluidOptions {
                remove_below_m3: value,
                ..options(0.5)
            },
        ] {
            assert!(
                fluid_mesh(&s, Selection::All, o).is_err(),
                "accepted {value}"
            );
        }
    }
    let empty = snapshot(&[[0.5, 0.5, 0.5]]);
    assert!(matches!(
        fluid_mesh(
            &empty,
            Selection::Displaced {
                threshold_m: Some(1.0)
            },
            options(0.5)
        ),
        Err(ExportError::EmptySelection)
    ));
}
