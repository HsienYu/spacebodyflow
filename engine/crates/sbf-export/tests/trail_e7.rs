use sbf_export::fluid::{
    flow_line_mesh, flow_line_mesh_with_cancel, write_fluid_glb, write_fluid_ply, write_fluid_stl,
};
use std::collections::HashMap;

fn closed(tris: &[[[f32; 3]; 3]]) {
    let mut edges = HashMap::<([u32; 3], [u32; 3]), usize>::new();
    let mut volume = 0.0f64;
    for t in tris {
        let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        assert!(cross.iter().any(|x| *x != 0.0), "zero-area triangle");
        let p = t.map(|p| p.map(f32::to_bits));
        for i in 0..3 {
            *edges.entry((p[i], p[(i + 1) % 3])).or_default() += 1;
        }
        let [a, b, c] = t.map(|p| p.map(f64::from));
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]))
            / 6.0;
    }
    assert!(!tris.is_empty());
    assert!(
        edges
            .iter()
            .all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1)),
        "unmatched directed edge"
    );
    assert!(volume > 0.0, "non-positive volume: {volume}");
}
#[test]
fn flow_tubes_are_closed_capped_and_capped_in_count() {
    let paths = vec![
        vec![[0.0, 0.0, 0.0], [0.2, 0.0, 0.0], [0.4, 0.0, 0.0]],
        vec![[0.0, 0.2, 0.0], [0.1, 0.2, 0.0], [0.2, 0.2, 0.0]],
        vec![[0.0, 0.4, 0.0], [0.01, 0.4, 0.0], [0.02, 0.4, 0.0]],
    ];
    let result = flow_line_mesh(&paths, 0.02, 0.05, 1).unwrap();
    assert_eq!(result.mesh.components, 1);
    assert_eq!(result.dropped, 1);
    assert_eq!(result.mesh.source_dots, 1);
    closed(&result.mesh.triangles);
    let mut stl = Vec::new();
    let mut ply = Vec::new();
    let mut glb = Vec::new();
    write_fluid_stl(&result.mesh, &mut stl).unwrap();
    write_fluid_ply(&result.mesh, &mut ply).unwrap();
    write_fluid_glb(&result.mesh, &mut glb).unwrap();
    assert_eq!(stl.len(), 84 + result.mesh.triangles.len() * 50);
    let written: Vec<[[f32; 3]; 3]> = stl[84..]
        .chunks_exact(50)
        .map(|record| {
            std::array::from_fn(|i| {
                std::array::from_fn(|a| {
                    f32::from_le_bytes(
                        record[12 + i * 12 + a * 4..16 + i * 12 + a * 4]
                            .try_into()
                            .unwrap(),
                    )
                })
            })
        })
        .collect();
    closed(&written);
    assert!(String::from_utf8_lossy(&ply[..250]).contains("element face"));
    assert_eq!(&glb[..4], b"glTF");
    let ply_start = ply.windows(11).position(|w| w == b"end_header\n").unwrap() + 11;
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let glb_start = 28 + json_len;
    for axis in 0..3 {
        let stl_value = f32::from_le_bytes(stl[96 + axis * 4..100 + axis * 4].try_into().unwrap());
        let ply_value = f32::from_le_bytes(
            ply[ply_start + axis * 4..ply_start + axis * 4 + 4]
                .try_into()
                .unwrap(),
        );
        let glb_value = f32::from_le_bytes(
            glb[glb_start + axis * 4..glb_start + axis * 4 + 4]
                .try_into()
                .unwrap(),
        );
        assert!((stl_value - ply_value * 1000.0).abs() < 0.01);
        assert_eq!(ply_value, glb_value);
    }
}
#[test]
fn flow_tubes_reject_hostile_options() {
    let paths = vec![vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]];
    for bad in [f32::NAN, -1.0, f32::INFINITY, 1e30] {
        assert!(flow_line_mesh(&paths, bad, 0.1, 1).is_err());
        assert!(flow_line_mesh(&paths, 0.02, bad, 1).is_err());
    }
    assert!(flow_line_mesh(&paths, 0.02, 0.1, 0).is_err());
}
#[test]
fn flow_tubes_skip_stationary_sample_segments_without_degenerate_output() {
    let paths = vec![vec![
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.1, 1.0, 1.0],
        [1.1, 1.0, 1.0],
        [1.1, 1.0, 1.0],
    ]];
    let built = flow_line_mesh(&paths, 0.025, 0.05, 1).unwrap();
    let mut bytes = Vec::new();
    write_fluid_stl(&built.mesh, &mut bytes).unwrap();
    closed(&built.mesh.triangles);
}
#[test]
fn flow_tubes_observe_cancel_during_build() {
    use std::sync::atomic::AtomicBool;
    let paths = vec![vec![[0.0, 0.0, 0.0], [0.2, 0.0, 0.0]]];
    let cancel = AtomicBool::new(true);
    assert!(flow_line_mesh_with_cancel(&paths, 0.02, 0.0, 1, Some(&cancel)).is_err());
}
