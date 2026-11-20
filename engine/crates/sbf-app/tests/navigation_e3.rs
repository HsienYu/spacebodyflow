use sbf_app::{ViewCamera, ViewGesture};

#[test]
fn navigation_gestures_and_clamps() {
    let mut c = ViewCamera::default();
    c.apply(ViewGesture::Orbit { dx: 20.0, dy: 20.0 });
    assert_ne!(c.yaw, 35.0);
    c.apply(ViewGesture::Pan {
        dx: 20.0,
        dy: -20.0,
    });
    assert_ne!(c.pan, [0.0; 3]);
    c.apply(ViewGesture::Pinch(100.0));
    assert!(c.distance <= 40.0);
    c.apply(ViewGesture::Zoom(-100.0));
    assert!(c.distance >= 0.08);
    c.apply(ViewGesture::Orbit {
        dx: 0.0,
        dy: 9999.0,
    });
    assert!((-85.0..=85.0).contains(&c.pitch));
}

#[test]
fn pixel_scroll_orbits_and_shift_scroll_pans() {
    let mut c = ViewCamera::default();
    let distance = c.distance;
    c.apply(ViewGesture::TrackpadScroll {
        dx: 0.0,
        dy: 30.0,
        shift: false,
    });
    assert_eq!(c.distance, distance);
    assert_ne!(c.pitch, 22.0);
    let pan = c.pan;
    c.apply(ViewGesture::TrackpadScroll {
        dx: 0.0,
        dy: 30.0,
        shift: true,
    });
    assert_ne!(c.pan, pan);
}
