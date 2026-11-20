use sbf_app::calibration::{
    CalibrationResult, ClickSession, Frame, MarksTable, apply_preview_zoom, parse_results,
    read_frame,
};
use std::io::Cursor;

fn marks() -> MarksTable {
    MarksTable::new(vec![
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 2.0],
        [0.0, 0.0, 2.0],
        [1.0, 0.0, 1.0],
    ])
    .unwrap()
}

#[test]
fn raw_bgra_frame_checks_bounds_and_converts_to_rgba() {
    let mut bytes = vec![];
    for n in [2u32, 1, 12] {
        bytes.extend_from_slice(&n.to_le_bytes());
    }
    bytes.extend_from_slice(&[10, 20, 30, 255, 40, 50, 60, 255, 0, 0, 0, 0]);
    let frame = read_frame(&mut Cursor::new(&bytes)).unwrap();
    assert_eq!(
        frame,
        Frame {
            width: 2,
            height: 1,
            rgba: vec![30, 20, 10, 255, 60, 50, 40, 255]
        }
    );
    assert!(
        read_frame(&mut Cursor::new(&bytes[..8]))
            .unwrap_err()
            .contains("header")
    );
    assert!(
        read_frame(&mut Cursor::new(&bytes[..18]))
            .unwrap_err()
            .contains("body")
    );
    let mut huge = bytes.clone();
    huge[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(
        read_frame(&mut Cursor::new(huge))
            .unwrap_err()
            .contains("size")
    );
}

#[test]
fn marks_edit_validate_and_reject_hostile_coordinates() {
    let mut table = marks();
    table.move_mark(4, 1).unwrap();
    assert_eq!(table.marks()[1], [1.0, 0.0, 1.0]);
    table.delete(1).unwrap();
    table.add([1.0, 1.0, 1.0]);
    assert!(table.validate().is_ok());
    table.set(0, [1.0, 0.0, 0.0]).unwrap();
    assert!(table.validate().unwrap_err().contains("origin"));
    table.set(0, [0.0, 0.0, 0.0]).unwrap();
    table.set(1, [f32::NAN, 0.0, 0.0]).unwrap();
    assert!(table.validate().unwrap_err().contains("finite"));
    table.set(1, [1e9, 0.0, 0.0]).unwrap();
    assert!(table.validate().unwrap_err().contains("1000"));
    let collinear = MarksTable::new(vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
    ]);
    assert!(collinear.unwrap_err().contains("collinear"));
}

#[test]
fn clicks_follow_order_and_support_hidden_undo_clear_and_drag() {
    let table = marks();
    let mut clicks = ClickSession::new(table.clone());
    assert_eq!(clicks.next_index(0), Some(0));
    clicks.click(0, [20.0, 30.0]).unwrap();
    assert_eq!(clicks.next_index(0), Some(1));
    clicks.adjust(0, 0, [21.0, 31.0]).unwrap();
    assert_eq!(clicks.point(0, 0), Some([21.0, 31.0]));
    clicks.mark_hidden(0, 4).unwrap();
    assert!(clicks.mark_hidden(0, 0).is_err());
    clicks.undo(0);
    assert_eq!(clicks.next_index(0), Some(1));
    clicks.clear(0);
    assert_eq!(clicks.next_index(0), Some(0));
    for side in 0..2 {
        for i in 0..table.marks().len() {
            clicks.click(side, [i as f32 * 10.0, 40.0]).unwrap();
        }
    }
    assert!(clicks.ready());
}

#[test]
fn result_lines_require_two_cameras_and_report_errors() {
    let line = |id: &str| {
        format!(
            r#"{{"camera_id":"{id}","camera_name":"Cam","rms_px":2.5,"worst_mark":1,"reprojection_errors_px":[1.0,2.0],"reprojected_points_px":[[1.0,2.0],[3.0,4.0]],"mark_indices":[0,1],"fov_used_degrees":60.0}}"#
        )
    };
    let results: Vec<CalibrationResult> = parse_results(
        0,
        &format!("{}\n{}\n", line("a"), line("b")),
        "",
        ["a", "b"],
    )
    .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].rms_color(), egui::Color32::GREEN);
    assert!(
        parse_results(0, "bad json\n", "", ["a", "b"])
            .unwrap_err()
            .contains("JSON")
    );
    assert!(
        parse_results(2, "", "camera failed", ["a", "b"])
            .unwrap_err()
            .contains("camera failed")
    );
    assert!(
        parse_results(0, &line("unselected"), "", ["a", "b"])
            .unwrap_err()
            .contains("selected")
    );
}

#[test]
fn preview_trackpad_zoom_requires_shift_and_hover() {
    let ctx = egui::Context::default();
    let mut zoom = 1.0;
    fn frame(ctx: &egui::Context, zoom: f32, events: Vec<egui::Event>, hovered: bool) -> f32 {
        let mut next = zoom;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500.0, 400.0),
                )),
                ..Default::default()
            },
            |ui| {
                next = apply_preview_zoom(ui.ctx(), hovered, zoom);
            },
        );
        output.textures_delta.clear();
        next
    }
    zoom = frame(&ctx, zoom, vec![egui::Event::Zoom(1.4)], true);
    assert_eq!(zoom, 1.0);
    zoom = frame(
        &ctx,
        zoom,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                shift: true,
                ..Default::default()
            }),
            egui::Event::Zoom(1.4),
        ],
        false,
    );
    assert_eq!(zoom, 1.0);
    zoom = frame(
        &ctx,
        zoom,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                shift: true,
                ..Default::default()
            }),
            egui::Event::Zoom(1.4),
        ],
        true,
    );
    assert!(zoom > 1.3);
    let before = zoom;
    zoom = frame(
        &ctx,
        zoom,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 40.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        true,
    );
    assert_eq!(zoom, before);
    zoom = frame(
        &ctx,
        zoom,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                shift: true,
                ..Default::default()
            }),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 40.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
            },
        ],
        true,
    );
    assert!(zoom > before);
}
