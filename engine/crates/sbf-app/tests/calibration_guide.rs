//! The calibration screen says what to do next and why Calibrate is not available yet
//! (2026-11-22: the user clicked the four corner tapes in both views; marks 4 to 7 stayed
//! "next", Calibrate stayed grey without a reason, so nothing was saved or testable).
use sbf_app::calibration::{ClickSession, MarksTable};

fn nine_marks() -> MarksTable {
    MarksTable::new(vec![
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 2.0],
        [0.0, 0.0, 2.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 1.0],
        [1.0, 0.0, 2.0],
        [0.0, 0.0, 1.0],
        [1.0, 1.5, 1.0],
    ])
    .unwrap()
}

fn click_floor(s: &mut ClickSession, side: usize) {
    for i in 0..8 {
        s.click(side, [100.0 + 40.0 * i as f32, 300.0 + 7.0 * i as f32])
            .unwrap();
    }
}

#[test]
fn guidance_waits_for_live_previews_first() {
    let s = ClickSession::new(nine_marks());
    let g = s.next_step(false);
    assert!(g.contains("preview"), "{g}");
    assert!(!s.can_calibrate(false));
}

#[test]
fn guidance_names_the_camera_and_mark_to_click() {
    let mut s = ClickSession::new(nine_marks());
    let g = s.next_step(true);
    assert!(g.contains("Camera A") && g.contains("mark 0"), "{g}");
    click_floor(&mut s, 0);
    let g = s.next_step(true);
    assert!(g.contains("Camera B") && g.contains("mark 0"), "{g}");
    assert!(!s.can_calibrate(true));
}

/// The user's screen: the four corners clicked in both views, marks 4 to 7 still "next".
#[test]
fn four_corners_in_both_views_are_enough_and_the_rest_is_skipped() {
    let mut s = ClickSession::new(nine_marks());
    for side in 0..2 {
        for i in 0..4 {
            s.click(
                side,
                [100.0 + 90.0 * i as f32, 200.0 + 30.0 * (i % 2) as f32],
            )
            .unwrap();
        }
    }
    assert!(s.ready());
    assert!(s.can_calibrate(true));
    let g = s.next_step(true);
    assert!(g.contains("press Calibrate"), "{g}");
    assert!(g.contains("4, 5, 6, 7, 8"), "{g}");
    assert!(g.contains("better accuracy"), "{g}");
    // The raised mark needs an object at that height; otherwise it is simply skipped.
    assert!(g.contains("mark 8 is 1.50 m above the floor"), "{g}");
    // Skipped marks go to sensing as null clicks, like hidden ones.
    let json = s
        .json([("a", "A", [1920, 1080]), ("b", "B", [1920, 1080])])
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["cameras"][0]["clicks"][4], serde_json::Value::Null);
    assert!(v["cameras"][1]["clicks"][3].is_array());
}

#[test]
fn three_clicks_or_no_mark_0_is_not_enough() {
    let mut s = ClickSession::new(nine_marks());
    for side in 0..2 {
        for i in 0..3 {
            s.click(side, [10.0 * i as f32, 5.0]).unwrap();
        }
    }
    assert!(!s.ready());
    let g = s.next_step(true);
    assert!(g.contains("Camera A") && g.contains("mark 3"), "{g}");
}

#[test]
fn hiding_the_raised_mark_in_both_views_says_all_set() {
    let mut s = ClickSession::new(nine_marks());
    for side in 0..2 {
        click_floor(&mut s, side);
        s.mark_hidden(side, 8).unwrap();
    }
    assert!(s.can_calibrate(true));
    let g = s.next_step(true);
    assert!(
        g.contains("press Calibrate") && !g.contains("skipped"),
        "{g}"
    );
}

#[test]
fn invalid_marks_block_calibrate_with_the_reason() {
    let mut marks = nine_marks();
    marks.set(3, [2.0, 0.0, 0.0]).unwrap(); // duplicate of mark 1
    let s = ClickSession::new(marks);
    assert!(s.next_step(true).contains("duplicate marks"));
    assert!(!s.can_calibrate(true));
}

/// 2026-11-22 user: "possible to preset the marker x y z by the volume of the space?"
#[test]
fn marks_preset_from_volume_floor_corners_then_midpoints() {
    let m = MarksTable::from_volume([3.0, 2.5, 4.0]).unwrap();
    assert_eq!(
        m.marks(),
        &[
            [0.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [3.0, 0.0, 4.0],
            [0.0, 0.0, 4.0],
            [1.5, 0.0, 0.0],
            [3.0, 0.0, 2.0],
            [1.5, 0.0, 4.0],
            [0.0, 0.0, 2.0],
        ]
    );
    assert!(m.validate().is_ok());
    for bad in [
        [0.0, 2.0, 3.0],
        [3.0, 2.0, -1.0],
        [f32::NAN, 2.0, 3.0],
        [3.0, 2.0, f32::INFINITY],
        [2000.0, 2.0, 3.0],
    ] {
        assert!(MarksTable::from_volume(bad).is_err(), "{bad:?} accepted");
    }
}
