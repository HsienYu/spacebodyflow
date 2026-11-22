//! "可以多做一個把空間移動到範圍內的功能嗎" (user, 2026-11-22): one button puts the taped
//! tracking area in the middle of the volume floor, instead of standing at the center first.
use sbf_app::multi::{center_on_area, floor_hull};

fn marks(points: &[[f32; 3]]) -> Vec<u8> {
    let list: Vec<_> = points
        .iter()
        .map(|p| serde_json::json!({"x": p[0], "y": p[1], "z": p[2]}))
        .collect();
    serde_json::json!({ "marks": list })
        .to_string()
        .into_bytes()
}

const TAPE: [[f32; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [2.4, 0.0, 0.0],
    [2.4, 0.0, 1.7],
    [0.0, 0.0, 1.7],
    [1.2, 1.5, 0.8], // a raised mark is not part of the floor area
];

#[test]
fn the_area_lands_in_the_middle_of_the_volume_floor() {
    let bytes = marks(&TAPE);
    let fit = center_on_area(&bytes, [2.4, 4.0, 1.7]).unwrap();
    assert_eq!(fit.offset, [0.0, 0.0, 0.0]);
    assert!(fit.fits);
    let fit = center_on_area(&bytes, [6.0, 3.0, 6.0]).unwrap();
    assert_eq!(fit.offset, [1.8, 0.0, 2.15]);
    let hull = floor_hull(&bytes, fit.offset, 0.0).unwrap();
    for p in hull {
        assert!(p[0] >= 0.0 && p[0] <= 6.0 && p[2] >= 0.0 && p[2] <= 6.0);
        assert_eq!(p[1], 0.0);
    }
    // Marks taped around a negative origin move the same way.
    let shifted: Vec<_> = TAPE
        .iter()
        .map(|p| [p[0] - 5.0, p[1], p[2] + 3.0])
        .collect();
    let fit = center_on_area(&marks(&shifted), [6.0, 3.0, 6.0]).unwrap();
    assert!((fit.offset[0] - 6.8).abs() < 1e-5 && (fit.offset[2] + 0.85).abs() < 1e-5);
}

#[test]
fn an_area_larger_than_the_volume_is_centred_and_reported() {
    let fit = center_on_area(&marks(&TAPE), [2.0, 3.0, 2.0]).unwrap();
    assert!(!fit.fits);
    assert!((fit.offset[0] + 0.2).abs() < 1e-5 && (fit.offset[2] - 0.15).abs() < 1e-5);
    assert!(fit.message().contains("larger than the volume"));
    assert!(
        center_on_area(&marks(&TAPE), [6.0, 3.0, 6.0])
            .unwrap()
            .message()
            .contains("2.40 x 1.70")
    );
}

#[test]
fn bad_marks_or_volume_are_refused() {
    assert!(center_on_area(b"not json", [6.0; 3]).is_err());
    assert!(center_on_area(&marks(&TAPE[..2]), [6.0; 3]).is_err());
    assert!(center_on_area(&marks(&TAPE), [f32::NAN, 3.0, 6.0]).is_err());
    assert!(center_on_area(&marks(&TAPE), [0.0, 3.0, 6.0]).is_err());
}
