use sbf_core::pose::{PacketError, PoseTracker, parse_packet};
use sbf_core::settings::{PlacementMode, Settings};
use sbf_core::{Engine, Take, Timeline};

fn wire(ids: &[u32], frame: u64) -> Vec<u8> {
    let people: Vec<_> = ids
        .iter()
        .map(|id| {
            serde_json::json!({"id": id, "joints": [
                {"name":"pelvis","x":*id as f32 * 0.5,"y":1.0,"z":0.0,"conf":1.0},
                {"name":"neck","x":*id as f32 * 0.5,"y":1.5,"z":0.0,"conf":1.0}
            ]})
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({"v":1,"source":"test","frame":frame,
        "t_capture_ns":frame*16_666_667,"t_send_ns":frame*16_666_667,"space":"room",
        "mode":"multi","detected":ids.len(),"outside":0,"people":people}))
    .unwrap()
}

#[test]
fn v1_validation_and_bounds() {
    let v0 = serde_json::json!({"v":0,"source":"old","frame":1,"t_capture_ns":1,"t_send_ns":1,
        "space":"room","joints":[{"name":"pelvis","x":0.0,"y":1.0,"z":0.0,"conf":1.0}]});
    let old = parse_packet(&serde_json::to_vec(&v0).unwrap()).unwrap();
    assert_eq!(old.people[0].id, 0);
    assert_eq!(parse_packet(&wire(&[1, 2, 3], 1)).unwrap().people.len(), 3);
    assert!(parse_packet(&wire(&[], 2)).unwrap().people.is_empty());
    assert_eq!(
        parse_packet(&wire(&[1, 1], 3)),
        Err(PacketError::DuplicateId)
    );
    assert_eq!(
        parse_packet(&wire(&(0..9).collect::<Vec<_>>(), 4)),
        Err(PacketError::TooManyPeople)
    );
    assert!(matches!(
        parse_packet(&wire(&(0..1000).collect::<Vec<_>>(), 5)),
        Err(PacketError::TooManyPeople | PacketError::TooLarge)
    ));
    let compact = serde_json::json!({"v":1,"source":"test","frame":1,"t_capture_ns":1,
        "t_send_ns":1,"space":"room","mode":"multi","detected":1000,"outside":0,
        "people":(0..1000).map(|id|serde_json::json!({"id":id,"joints":[]})).collect::<Vec<_>>()});
    let compact = serde_json::to_vec(&compact).unwrap();
    assert!(compact.len() < 65_507);
    assert_eq!(parse_packet(&compact), Err(PacketError::TooManyPeople));
    assert_eq!(
        parse_packet(&vec![b' '; 1_000_000]),
        Err(PacketError::TooLarge)
    );
    let mut v: serde_json::Value = serde_json::from_slice(&wire(&[1], 6)).unwrap();
    v["people"][0]["joints"][0]["x"] = serde_json::json!(1e99);
    assert_eq!(
        parse_packet(&serde_json::to_vec(&v).unwrap()),
        Err(PacketError::NonFinite)
    );
    v["v"] = serde_json::json!(2);
    assert_eq!(
        parse_packet(&serde_json::to_vec(&v).unwrap()),
        Err(PacketError::WrongVersion)
    );
}

#[test]
fn every_person_influences_and_ids_are_bounded() {
    let settings = Settings {
        room_to_volume_m: Some([2.0, 0.0, 3.0]),
        ..Settings::default()
    };
    let mut tracker = PoseTracker::new();
    for (frame, ids) in [(1, vec![]), (2, vec![1]), (3, vec![1, 2, 3])] {
        tracker
            .ingest(parse_packet(&wire(&ids, frame)).unwrap(), &settings)
            .unwrap();
        assert_eq!(tracker.capsules().len(), ids.len());
        assert_eq!(tracker.dancer_positions().len(), ids.len());
    }
    assert_eq!(tracker.dancer_positions()[0].1, [2.5, 1.0, 3.0]);
    for frame in 4..1000 {
        tracker
            .ingest(
                parse_packet(&wire(&[frame as u32], frame)).unwrap(),
                &settings,
            )
            .unwrap();
        assert!(tracker.tracked_state_count() <= 8);
    }
}

#[test]
fn locked_and_alignment_need_one_person() {
    let mut settings = Settings::default();
    let mut tracker = PoseTracker::new();
    let several = parse_packet(&wire(&[1, 2], 1)).unwrap();
    assert!(
        tracker
            .align(&several, &settings)
            .unwrap_err()
            .contains("one person")
    );
    tracker.ingest(several.clone(), &settings).unwrap();
    assert_eq!(tracker.room_to_volume(), None);
    tracker
        .ingest(parse_packet(&wire(&[1], 2)).unwrap(), &settings)
        .unwrap();
    assert!(tracker.room_to_volume().is_some());
    settings.placement = PlacementMode::Locked;
    assert!(
        tracker
            .ingest(several, &settings)
            .unwrap_err()
            .contains("Locked")
    );
    assert!(
        tracker
            .ingest(parse_packet(&wire(&[], 3)).unwrap(), &settings)
            .is_ok()
    );
    let mut engine = Engine::new(Settings {
        room_to_volume_m: Some([0.0; 3]),
        ..Settings::default()
    })
    .unwrap();
    engine
        .step_with_pose(Some(parse_packet(&wire(&[1, 2], 1)).unwrap()))
        .unwrap();
    let mut locked = engine.settings().clone();
    locked.placement = PlacementMode::Locked;
    assert!(engine.set_settings(locked).unwrap_err().contains("Locked"));
}

#[test]
fn take_v3_roundtrip_and_v2_fixture_play_identically() {
    let mut settings = Settings::default();
    settings.volume_size_m = [0.2; 3];
    settings.spacing_m = 0.1;
    settings.initial_xz_m = [0.1, 0.1];
    settings.room_to_volume_m = Some([0.1, 0.0, 0.1]);
    let mut engine = Engine::new(settings).unwrap();
    engine.start_recording().unwrap();
    engine
        .step_with_pose(Some(parse_packet(&wire(&[1, 2, 3], 1)).unwrap()))
        .unwrap();
    let mut bytes = Vec::new();
    engine.stop_recording().unwrap().save(&mut bytes).unwrap();
    assert_eq!(u64::from_le_bytes(bytes[4..12].try_into().unwrap()), 3);
    let take = Take::load(bytes.as_slice()).unwrap();
    assert_eq!(take.steps[0].pose.as_ref().unwrap().people.len(), 3);
    let old = Take::load(include_bytes!("fixtures/main-v2-one-person.sbf").as_slice()).unwrap();
    assert_eq!(old.steps[0].pose.as_ref().unwrap().people[0].id, 0);
    let mut timeline = Timeline::new(old.clone()).unwrap();
    timeline.seek_step(3).unwrap();
    let from_seek = timeline.lattice().positions().to_vec();
    let mut timeline = Timeline::new(old).unwrap();
    timeline.play();
    timeline.advance(3.0 / 60.0).unwrap();
    assert_eq!(timeline.lattice().positions(), from_seek);
}
