use sbf_app::{ExportOptions, Format, export_to_path};
use sbf_export::Snapshot;

fn small() -> Snapshot {
    Snapshot {
        volume_size_m: [1.0; 3],
        spacing_m: 0.1,
        rest: vec![[0.48, 0.5, 0.5]],
        position: vec![[0.5, 0.5, 0.5]],
        velocity: vec![[0.0; 3]],
    }
}
#[test]
fn fluid_export_formats_write_faces_and_keep_extensions() {
    for format in [Format::FluidStl, Format::FluidPly, Format::FluidGlb] {
        let mut options = ExportOptions::default();
        options.format = format;
        options.fluid.detail_m = Some(0.02);
        let path = std::env::temp_dir().join(format!(
            "sbf-e7-fluid-{}-{}",
            std::process::id(),
            format.label()
        ));
        let (counts, size) = export_to_path(&small(), &options, &path).unwrap();
        assert!(counts.triangles > 0);
        assert!(size > 100);
        let bytes = std::fs::read(&path).unwrap();
        match format {
            Format::FluidStl => assert_eq!(bytes.len(), 84 + counts.triangles * 50),
            Format::FluidPly => {
                assert!(String::from_utf8_lossy(&bytes[..250]).contains("element face"))
            }
            Format::FluidGlb => assert_eq!(&bytes[..4], b"glTF"),
            _ => unreachable!(),
        }
        std::fs::remove_file(path).unwrap();
    }
    assert_eq!(Format::FluidStl.extension(), "stl");
    assert_eq!(Format::FluidPly.extension(), "ply");
    assert_eq!(Format::FluidGlb.extension(), "glb");
}

#[test]
fn preview_queue_debounces_and_discards_cancelled_results() {
    use sbf_app::PreviewQueue;
    use sbf_export::fluid::FluidMesh;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let ran = Arc::new(AtomicBool::new(false));
    let mut q = PreviewQueue::default();
    let flag = ran.clone();
    q.request(1, 0, move |_| {
        flag.store(true, Ordering::Relaxed);
        Ok(FluidMesh {
            triangles: vec![],
            vertex_normals: vec![],
            source_dots: 0,
            components: 0,
            cell_size_m: 0.05,
        })
    });
    q.poll(149);
    assert!(!ran.load(Ordering::Relaxed));
    q.request(2, 100, |_| {
        Ok(FluidMesh {
            triangles: vec![],
            vertex_normals: vec![],
            source_dots: 0,
            components: 0,
            cell_size_m: 0.05,
        })
    });
    q.poll(249);
    assert!(!ran.load(Ordering::Relaxed));
    q.poll(250);
    for _ in 0..200 {
        q.poll(251);
        if q.mesh().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(q.mesh().is_some());
    assert_eq!(q.generation(), 2);
    q.clear();
    assert!(q.mesh().is_none());
}
