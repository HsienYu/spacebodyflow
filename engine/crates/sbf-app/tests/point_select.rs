//! 2026-11-22 user: "有可能選擇單點去微調嗎？" (select one point to fine-tune it).
//! Zoom used to scale around the image centre only, so points near the edge left the view.
use sbf_app::calibration::{nudge, pick_point, preview_transform};

const SRC: [u32; 2] = [1920, 1080];

#[test]
fn zoom_without_focus_fits_and_centres_the_image() {
    let (scale, offset) = preview_transform([960.0, 540.0], SRC, 1.0, None);
    assert!((scale - 0.5).abs() < 1e-6);
    assert!(offset[0].abs() < 1e-3 && offset[1].abs() < 1e-3);
}

#[test]
fn zoom_with_focus_keeps_the_selected_point_in_view() {
    // Mark 2 of the user's camera B sat at the bottom edge (y 1068).
    let focus = [1522.0, 1068.0];
    for zoom in [2.0, 4.0, 8.0] {
        let (scale, offset) = preview_transform([960.0, 540.0], SRC, zoom, Some(focus));
        let screen = [offset[0] + focus[0] * scale, offset[1] + focus[1] * scale];
        assert!(
            (0.0..=960.0).contains(&screen[0]),
            "zoom {zoom}: x {}",
            screen[0]
        );
        assert!(
            (0.0..=540.0).contains(&screen[1]),
            "zoom {zoom}: y {}",
            screen[1]
        );
        // The image still covers the whole view: no empty margin when zoomed in.
        assert!(offset[0] <= 1e-3 && offset[1] <= 1e-3);
        assert!(offset[0] + SRC[0] as f32 * scale >= 960.0 - 1e-3);
        assert!(offset[1] + SRC[1] as f32 * scale >= 540.0 - 1e-3);
    }
    // A centred point stays centred.
    let (scale, offset) = preview_transform([960.0, 540.0], SRC, 4.0, Some([960.0, 540.0]));
    assert!((offset[0] + 960.0 * scale - 480.0).abs() < 1e-3);
}

#[test]
fn nudge_moves_by_one_or_ten_pixels_and_stays_in_the_image() {
    assert_eq!(nudge([100.0, 100.0], [1, 0], false, SRC), [101.0, 100.0]);
    assert_eq!(nudge([100.0, 100.0], [0, -1], true, SRC), [100.0, 90.0]);
    assert_eq!(nudge([1919.5, 0.5], [1, -1], true, SRC), [1920.0, 0.0]);
}

#[test]
fn pick_point_finds_the_nearest_within_reach() {
    let points = [Some([10.0, 10.0]), None, Some([30.0, 10.0])];
    assert_eq!(pick_point(&points, [12.0, 11.0], 14.0), Some(0));
    assert_eq!(pick_point(&points, [26.0, 10.0], 14.0), Some(2));
    assert_eq!(pick_point(&points, [200.0, 200.0], 14.0), None);
    assert_eq!(pick_point(&[], [0.0, 0.0], 14.0), None);
}
