//! Local-only E7 oracle: read the user's synthetic take from an environment path.
use sbf_app::{AppState, TrailOptions, TrailRange, TrailStyle, trail_mesh};
use sbf_core::settings::Settings;
use sbf_export::{
    Selection,
    fluid::{
        FluidMesh, FluidOptions, fluid_mesh, write_fluid_glb, write_fluid_ply, write_fluid_stl,
    },
};
use std::{collections::HashMap, fs, path::Path, sync::atomic::AtomicUsize, time::Instant};

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn triangles_from_bytes(bytes: &[u8], format: &str, count: usize) -> Vec<[[f32; 3]; 3]> {
    let vertex_count = count * 3;
    let (start, stride) = match format {
        "stl" => {
            assert_eq!(bytes.len(), 84 + count * 50);
            return bytes[84..]
                .chunks_exact(50)
                .map(|record| {
                    std::array::from_fn(|i| {
                        std::array::from_fn(|a| f32_at(record, 12 + i * 12 + a * 4))
                    })
                })
                .collect();
        }
        "ply" => {
            let end = bytes
                .windows(11)
                .position(|w| w == b"end_header\n")
                .unwrap()
                + 11;
            let faces = &bytes[end + vertex_count * 24..];
            assert_eq!(faces.len(), count * 13);
            for (i, face) in faces.chunks_exact(13).enumerate() {
                assert_eq!(face[0], 3);
                for j in 0..3 {
                    assert_eq!(
                        u32::from_le_bytes(face[1 + j * 4..5 + j * 4].try_into().unwrap()),
                        (i * 3 + j) as u32
                    );
                }
            }
            (end, 24)
        }
        "glb" => {
            assert_eq!(&bytes[..4], b"glTF");
            assert_eq!(
                u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
                bytes.len()
            );
            let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            assert_eq!(&bytes[16..20], b"JSON");
            assert_eq!(&bytes[24 + json_len..28 + json_len], b"BIN\0");
            (28 + json_len, 12)
        }
        _ => unreachable!(),
    };
    (0..count)
        .map(|i| {
            std::array::from_fn(|j| {
                std::array::from_fn(|a| f32_at(bytes, start + (i * 3 + j) * stride + a * 4))
            })
        })
        .collect()
}
fn closed(tris: &[[[f32; 3]; 3]]) -> Result<(), String> {
    let mut edges = HashMap::<([u32; 3], [u32; 3]), u8>::new();
    let mut volume = 0.0f64;
    for (index, t) in tris.iter().enumerate() {
        let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if cross.iter().all(|x| *x == 0.0) {
            return Err(format!("zero-area triangle {index}"));
        }
        let p = t.map(|p| p.map(f32::to_bits));
        for edge in 0..3 {
            *edges.entry((p[edge], p[(edge + 1) % 3])).or_default() += 1;
        }
        let [a, b, c] = t.map(|p| p.map(f64::from));
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]))
            / 6.0;
    }
    if !volume.is_finite() || volume <= 0.0 {
        return Err(format!("non-positive signed volume {volume}"));
    }
    for ((a, b), n) in &edges {
        if *n != 1 || edges.get(&(*b, *a)) != Some(&1) {
            return Err("unmatched directed edge".into());
        }
    }
    Ok(())
}
fn write_check(mesh: &FluidMesh, format: &str, path: &Path) -> Result<(usize, usize), String> {
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let counts = match format {
        "stl" => write_fluid_stl(mesh, &mut file),
        "ply" => write_fluid_ply(mesh, &mut file),
        "glb" => write_fluid_glb(mesh, &mut file),
        _ => unreachable!(),
    }
    .map_err(|e| e.to_string())?;
    drop(file);
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let triangles = triangles_from_bytes(&bytes, format, counts.triangles);
    closed(&triangles)?;
    assert_eq!(counts.triangles, mesh.triangles.len());
    fs::remove_file(path).map_err(|e| e.to_string())?;
    Ok((counts.triangles, bytes.len()))
}
#[test]
#[ignore = "requires SBF_ORACLE_TAKE pointing to an untracked local take"]
fn local_oracle_e7_table() {
    let path = std::env::var("SBF_ORACLE_TAKE").unwrap();
    let bytes = fs::read(path).unwrap();
    let mut state = AppState::new(Settings::default()).unwrap();
    state.open_take_bytes(&bytes).unwrap();
    let take = state.timeline.as_ref().unwrap().take().clone();
    let dir = std::env::temp_dir().join(format!("sbf-e7-oracle-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    println!("kind|smoothness/style|format|triangles|bytes|seconds|components|closed");
    state.timeline.as_mut().unwrap().seek_seconds(2.0).unwrap();
    for smoothness in [0.0, 0.65, 1.0] {
        let options = FluidOptions {
            smoothness,
            ..Default::default()
        };
        let start = Instant::now();
        let mesh = fluid_mesh(&state.snapshot(), Selection::default(), options).unwrap();
        let build_seconds = start.elapsed().as_secs_f64();
        for format in ["stl", "ply", "glb"] {
            let start = Instant::now();
            let path = dir.join(format!("still-{smoothness}-{format}.{format}"));
            let (triangles, size) = write_check(&mesh, format, &path).unwrap();
            println!(
                "A|{smoothness:.2}|{format}|{triangles}|{size}|{:.3}|{}|ok",
                build_seconds + start.elapsed().as_secs_f64(),
                mesh.components
            );
        }
    }
    let range = TrailRange::new(30, 210, take.steps.len()).unwrap();
    for style in [TrailStyle::SweptVolume, TrailStyle::FlowLines] {
        let options = TrailOptions {
            style,
            ..Default::default()
        };
        let progress = AtomicUsize::new(0);
        let start = Instant::now();
        let built = trail_mesh(
            &take,
            range,
            Selection::default(),
            FluidOptions::default(),
            options,
            None,
            &progress,
        )
        .unwrap();
        let build_seconds = start.elapsed().as_secs_f64();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for point in built
            .mesh
            .triangles
            .iter()
            .flat_map(|triangle| triangle.iter())
        {
            for axis in 0..3 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        println!(
            "BBOX|{}|x={:.1}..{:.1}|y={:.1}..{:.1}|z={:.1}..{:.1}|millimetres",
            style.label(),
            min[0] * 1000.0,
            max[0] * 1000.0,
            min[1] * 1000.0,
            max[1] * 1000.0,
            min[2] * 1000.0,
            max[2] * 1000.0
        );
        for format in ["stl", "ply", "glb"] {
            let start = Instant::now();
            let path = dir.join(format!("trail-{}-{format}.{format}", style.label()));
            let (triangles, size) = write_check(&built.mesh, format, &path).unwrap();
            println!(
                "B|{}|{format}|{triangles}|{size}|{:.3}|{}|ok",
                style.label(),
                build_seconds + start.elapsed().as_secs_f64(),
                built.mesh.components
            );
        }
    }
    fs::remove_dir(dir).unwrap();
}
