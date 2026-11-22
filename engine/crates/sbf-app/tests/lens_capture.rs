//! Lens (checkerboard) step in the app: frames are saved from the calibration previews,
//! sensing solves the lens per camera, the app shows the result or why it failed.
use sbf_app::calibration::{
    CaptureTicker, Frame, lens_file, lens_frames_dir, load_lens_info, parse_lens_output,
    save_frame_png,
};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn lens_paths_use_the_hex_of_the_camera_id_like_sensing() {
    let root = Path::new("/r");
    assert_eq!(
        lens_file(root, "0x2000000fd90066"),
        Path::new("/r/sensing/runs/lens/30783230303030303066643930303636.json")
    );
    let hostile = lens_file(root, "../../etc/passwd");
    assert_eq!(hostile.parent().unwrap(), Path::new("/r/sensing/runs/lens"));
    assert!(!hostile.file_name().unwrap().to_string_lossy().contains('/'));
    assert_ne!(lens_frames_dir(root, "a"), lens_frames_dir(root, "b"));
    assert!(lens_frames_dir(root, "a").starts_with("/r/sensing/runs/lens-frames"));
}

#[test]
fn ticker_saves_at_most_every_interval_and_stops_at_the_cap() {
    let t0 = Instant::now();
    let mut t = CaptureTicker::new(Duration::from_millis(500), 3);
    assert!(t.tick(t0));
    assert!(!t.tick(t0 + Duration::from_millis(100)));
    assert!(t.tick(t0 + Duration::from_millis(600)));
    assert!(t.tick(t0 + Duration::from_millis(1200)));
    assert!(!t.tick(t0 + Duration::from_millis(5000)));
    assert_eq!(t.count(), 3);
    assert!(t.full());
}

#[test]
fn frames_save_as_png_with_their_size() {
    let dir = std::env::temp_dir().join(format!("sbf-lens-png-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let frame = Frame {
        width: 4,
        height: 2,
        rgba: (0..32).map(|v| v as u8).collect(),
    };
    let path = dir.join("f.png");
    save_frame_png(&frame, &path).unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (4, 2));
    let bad = Frame {
        width: 4,
        height: 2,
        rgba: vec![0; 5],
    };
    assert!(save_frame_png(&bad, &dir.join("bad.png")).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lens_output_and_file_are_parsed_and_checked() {
    let line = r#"{"camera_id": "id-a", "camera_name": "Cam Link 4K", "rms_px": 0.41, "views": 23, "frames": 40, "coverage_pct": 72.9, "intrinsics": [[700,0,960],[0,700,540],[0,0,1]]}"#;
    let info = parse_lens_output(&format!("noise\n{line}\n")).unwrap();
    assert_eq!(info.views, 23);
    assert!((info.rms_px - 0.41).abs() < 1e-6);
    assert!(info.summary().contains("RMS 0.41 px") && info.summary().contains("23 of 40"));
    assert!(parse_lens_output("Error: no frames").is_err());
    let dir = std::env::temp_dir().join(format!("sbf-lens-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("l.json");
    assert!(load_lens_info(&path).unwrap().is_none());
    std::fs::write(&path, line).unwrap();
    assert_eq!(load_lens_info(&path).unwrap().unwrap().views, 23);
    std::fs::write(&path, r#"{"rms_px": "x"}"#).unwrap();
    assert!(load_lens_info(&path).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
