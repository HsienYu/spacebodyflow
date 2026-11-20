use sbf_export::{
    CubeOptions, Selection, Snapshot, SurfaceOptions, export_glb, export_ply, export_stl_cubes,
    export_stl_surface,
};
use std::fs::{self, File};
use std::io::BufWriter;
use std::time::Instant;

fn snapshot(spacing: f32) -> Snapshot {
    let steps = (6.0 / spacing).round() as usize;
    let n = (steps + 1).pow(3);
    let mut rest = Vec::with_capacity(n);
    let mut position = Vec::with_capacity(n);
    for x in 0..=steps {
        for y in 0..=steps {
            for z in 0..=steps {
                let p = [x as f32 * spacing, y as f32 * spacing, z as f32 * spacing];
                let d = (0..3).map(|a| (p[a] - 3.0).powi(2)).sum::<f32>();
                rest.push(p);
                position.push(if d < 0.8f32.powi(2) {
                    [p[0] + spacing * 0.5, p[1], p[2]]
                } else {
                    p
                });
            }
        }
    }
    Snapshot {
        volume_size_m: [6.0; 3],
        spacing_m: spacing,
        rest,
        position,
        velocity: vec![[0.0; 3]; n],
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp = std::env::temp_dir().join(format!("sbf-export-bench-{}", std::process::id()));
    fs::create_dir(&temp)?;
    println!("spacing_cm,selection,format,dots,vertices,triangles,time_ms,file_bytes");
    for spacing in [0.1f32, 0.05] {
        let s = snapshot(spacing);
        for (selection_name, selection) in [
            ("all", Selection::All),
            ("displaced_region", Selection::default()),
        ] {
            for format in ["ply", "glb", "stl_cubes", "stl_surface"] {
                let path = temp.join(format!("{selection_name}-{format}.bin"));
                let mut writer = BufWriter::new(File::create(&path)?);
                let start = Instant::now();
                let result = match format {
                    "ply" => export_ply(&s, selection, &mut writer),
                    "glb" => export_glb(&s, selection, &mut writer),
                    "stl_cubes" => {
                        export_stl_cubes(&s, selection, CubeOptions::default(), &mut writer)
                    }
                    _ => export_stl_surface(&s, selection, SurfaceOptions::default(), &mut writer),
                }?;
                use std::io::Write;
                writer.flush()?;
                drop(writer);
                let elapsed = start.elapsed().as_millis();
                let size = fs::metadata(&path)?.len();
                println!(
                    "{:.0},{selection_name},{format},{},{},{},{elapsed},{size}",
                    spacing * 100.0,
                    result.dots,
                    result.vertices,
                    result.triangles
                );
                if spacing == 0.1 && selection_name == "displaced_region" && format == "stl_surface"
                {
                    fs::copy(&path, "crates/sbf-export/results/sample-surface.stl")?;
                }
                fs::remove_file(path)?;
            }
        }
    }
    fs::remove_dir(temp)?;
    Ok(())
}
