//! "無法儲存更正過的參數，所以調整 volume 跟實際 mark 的區域大小對不起來" (user, 2026-11-22).
//! Shrinking the default 6 m volume to the taped area left the dancer start at (3, 3), outside
//! the new floor, so Apply volume failed and nothing was saved; Marks from volume then still
//! used 6 x 6 m. The start position now follows the volume when it falls outside.
use sbf_app::{AppState, keep_start_inside};
use sbf_core::settings::Settings;

#[test]
fn shrinking_the_volume_moves_an_outside_start_to_the_new_centre() {
    let mut s = Settings::default();
    s.volume_size_m = [2.4, 4.0, 1.7];
    let moved = keep_start_inside(&mut s);
    assert_eq!(moved, Some([1.2, 0.85]));
    assert_eq!(s.initial_xz_m, [1.2, 0.85]);
    let mut state = AppState::new(Settings::default()).unwrap();
    assert!(state.apply_settings(s.clone()).is_ok());
    assert_eq!(state.engine.settings().volume_size_m, [2.4, 4.0, 1.7]);
}

#[test]
fn a_start_already_inside_stays_where_it_is() {
    let mut s = Settings::default();
    s.volume_size_m = [4.0, 3.0, 4.0];
    s.initial_xz_m = [1.0, 2.5];
    assert_eq!(keep_start_inside(&mut s), None);
    assert_eq!(s.initial_xz_m, [1.0, 2.5]);
    // The far edge is still inside.
    s.initial_xz_m = [4.0, 4.0];
    assert_eq!(keep_start_inside(&mut s), None);
}

#[test]
fn an_invalid_volume_is_left_for_validation_to_refuse() {
    let mut s = Settings::default();
    s.volume_size_m = [f32::NAN, 3.0, 2.0];
    assert_eq!(keep_start_inside(&mut s), None);
    assert_eq!(s.initial_xz_m, [3.0, 3.0]);
    let mut state = AppState::new(Settings::default()).unwrap();
    assert!(state.apply_settings(s).is_err());
    s = Settings::default();
    s.volume_size_m = [0.0, 3.0, 2.0];
    assert_eq!(keep_start_inside(&mut s), None);
}
