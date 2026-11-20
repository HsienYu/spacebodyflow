use egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, RawInput, TouchPhase,
    ViewportId, pos2, vec2,
};
use sbf_app::{ViewCamera, draw_view_controls};

fn frame(ctx: &egui::Context, camera: &mut ViewCamera, events: Vec<Event>) -> egui::Rect {
    let mut view = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(
        RawInput {
            viewport_id: ViewportId::ROOT,
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            egui::Panel::bottom("transport")
                .min_size(150.0)
                .show(ui, |ui| {
                    ui.label("Transport");
                });
            egui::Panel::left("side")
                .default_size(280.0)
                .show(ui, |ui| {
                    ui.set_min_width(280.0);
                    ui.label("Volume");
                });
            egui::CentralPanel::no_frame().show(ui, |ui| {
                view = draw_view_controls(ui, camera);
            });
        },
    );
    output.textures_delta.clear();
    view
}
fn button(x: f32, y: f32, pressed: bool, mouse: PointerButton, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos: pos2(x, y),
        button: mouse,
        pressed,
        modifiers,
    }
}
fn wheel(
    x: f32,
    y: f32,
    delta: egui::Vec2,
    unit: MouseWheelUnit,
    modifiers: Modifiers,
) -> Vec<Event> {
    vec![
        Event::ModifiersChanged(modifiers),
        Event::PointerMoved(pos2(x, y)),
        Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source: if unit == MouseWheelUnit::Line {
                MouseWheelSource::Wheel
            } else {
                MouseWheelSource::Trackpad
            },
            modifiers,
        },
    ]
}
fn drag(
    ctx: &egui::Context,
    camera: &mut ViewCamera,
    x: f32,
    y: f32,
    mouse: PointerButton,
    modifiers: Modifiers,
) {
    frame(
        ctx,
        camera,
        vec![
            Event::ModifiersChanged(modifiers),
            Event::PointerMoved(pos2(x, y)),
            button(x, y, true, mouse, modifiers),
        ],
    );
    frame(
        ctx,
        camera,
        vec![Event::PointerMoved(pos2(x + 50.0, y + 30.0))],
    );
    frame(
        ctx,
        camera,
        vec![button(x + 50.0, y + 30.0, false, mouse, modifiers)],
    );
}

#[test]
fn primary_drag_orbits_secondary_and_modifier_drag_pan() {
    let ctx = egui::Context::default();
    let mut camera = ViewCamera::default();
    let view = frame(&ctx, &mut camera, vec![]);
    assert!(!view.contains(pos2(100.0, 250.0)));
    drag(
        &ctx,
        &mut camera,
        500.0,
        250.0,
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert_ne!(camera.yaw, ViewCamera::default().yaw);
    let yaw = camera.yaw;
    drag(
        &ctx,
        &mut camera,
        500.0,
        250.0,
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert_eq!(camera.yaw, yaw);
    assert_ne!(camera.pan, [0.0; 3]);
    let pan = camera.pan;
    drag(
        &ctx,
        &mut camera,
        500.0,
        250.0,
        PointerButton::Primary,
        Modifiers {
            alt: true,
            ..Default::default()
        },
    );
    assert_ne!(camera.pan, pan);
    let pan = camera.pan;
    drag(
        &ctx,
        &mut camera,
        500.0,
        250.0,
        PointerButton::Middle,
        Modifiers::NONE,
    );
    assert_ne!(camera.pan, pan);
    let pan = camera.pan;
    drag(
        &ctx,
        &mut camera,
        500.0,
        250.0,
        PointerButton::Primary,
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    );
    assert_ne!(camera.pan, pan);
}

#[test]
fn trackpad_needs_shift_and_option_changes_orbit_to_pan() {
    let ctx = egui::Context::default();
    let mut camera = ViewCamera::default();
    frame(&ctx, &mut camera, vec![]);
    frame(
        &ctx,
        &mut camera,
        wheel(
            500.0,
            250.0,
            vec2(0.0, 36.0),
            MouseWheelUnit::Point,
            Modifiers::NONE,
        ),
    );
    assert_eq!(camera.pitch, ViewCamera::default().pitch);
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    frame(
        &ctx,
        &mut camera,
        wheel(500.0, 250.0, vec2(0.0, 36.0), MouseWheelUnit::Point, shift),
    );
    assert_ne!(camera.pitch, ViewCamera::default().pitch);
    let pitch = camera.pitch;
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Default::default()
    };
    frame(
        &ctx,
        &mut camera,
        wheel(
            500.0,
            250.0,
            vec2(0.0, 36.0),
            MouseWheelUnit::Point,
            shift_alt,
        ),
    );
    assert_eq!(camera.pitch, pitch);
    assert_ne!(camera.pan, [0.0; 3]);
    let distance = camera.distance;
    frame(
        &ctx,
        &mut camera,
        wheel(
            500.0,
            250.0,
            vec2(0.0, 2.0),
            MouseWheelUnit::Line,
            Modifiers::NONE,
        ),
    );
    assert_ne!(camera.distance, distance);
}

#[test]
fn pinch_needs_shift_and_panels_and_buttons_do_not_navigate() {
    let ctx = egui::Context::default();
    let mut camera = ViewCamera::default();
    let view = frame(&ctx, &mut camera, vec![]);
    frame(
        &ctx,
        &mut camera,
        vec![Event::PointerMoved(pos2(500.0, 250.0)), Event::Zoom(1.3)],
    );
    assert_eq!(camera.distance, ViewCamera::default().distance);
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    frame(
        &ctx,
        &mut camera,
        vec![
            Event::ModifiersChanged(shift),
            Event::PointerMoved(pos2(500.0, 250.0)),
            Event::Zoom(1.3),
        ],
    );
    assert!(camera.distance < ViewCamera::default().distance);
    let before = camera.yaw;
    drag(
        &ctx,
        &mut camera,
        100.0,
        250.0,
        PointerButton::Primary,
        Modifiers::NONE,
    );
    drag(
        &ctx,
        &mut camera,
        500.0,
        700.0,
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert_eq!(camera.yaw, before);
    let distance = camera.distance;
    frame(
        &ctx,
        &mut camera,
        wheel(
            100.0,
            250.0,
            vec2(0.0, 2.0),
            MouseWheelUnit::Line,
            Modifiers::NONE,
        ),
    );
    frame(
        &ctx,
        &mut camera,
        wheel(
            500.0,
            700.0,
            vec2(0.0, 2.0),
            MouseWheelUnit::Line,
            Modifiers::NONE,
        ),
    );
    assert_eq!(camera.distance, distance);
    frame(
        &ctx,
        &mut camera,
        vec![
            Event::ModifiersChanged(shift),
            Event::PointerMoved(pos2(100.0, 250.0)),
            Event::Zoom(1.3),
        ],
    );
    frame(
        &ctx,
        &mut camera,
        vec![Event::PointerMoved(pos2(500.0, 700.0)), Event::Zoom(1.3)],
    );
    assert_eq!(camera.distance, distance);
    let button_x = view.min.x + 12.0;
    frame(
        &ctx,
        &mut camera,
        vec![
            Event::PointerMoved(pos2(button_x, 10.0)),
            button(
                button_x,
                10.0,
                true,
                PointerButton::Primary,
                Modifiers::NONE,
            ),
        ],
    );
    frame(
        &ctx,
        &mut camera,
        vec![button(
            button_x,
            10.0,
            false,
            PointerButton::Primary,
            Modifiers::NONE,
        )],
    );
    assert_eq!(camera.yaw, before);
    assert!(
        camera.distance < distance,
        "zoom-in view button should receive its click"
    );
}

#[test]
fn clicking_view_leaves_keyboard_shortcuts_available() {
    let ctx = egui::Context::default();
    let mut camera = ViewCamera::default();
    frame(&ctx, &mut camera, vec![]);
    frame(
        &ctx,
        &mut camera,
        vec![
            Event::PointerMoved(pos2(500.0, 250.0)),
            button(500.0, 250.0, true, PointerButton::Primary, Modifiers::NONE),
        ],
    );
    frame(
        &ctx,
        &mut camera,
        vec![button(
            500.0,
            250.0,
            false,
            PointerButton::Primary,
            Modifiers::NONE,
        )],
    );
    assert!(
        !ctx.egui_wants_keyboard_input(),
        "a view click must not suppress keyboard navigation"
    );
}
