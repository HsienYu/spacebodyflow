use sbf_core::lattice::{Capsule, Lattice};
use sbf_core::pose::{
    Joint, Packet, PacketError, PoseTracker, Space, UdpPoseReceiver, dancer, parse_packet,
};
use sbf_core::settings::{PlacementMode, Settings};
use sbf_core::{Engine, Take, Timeline};
use serde::Serialize;
use std::io::Write;

#[test]
fn contract_defaults() {
    let s = Settings::default();
    assert_eq!(s.volume_size_m, [6.0; 3]);
    assert_eq!(s.spacing_m, 0.10);
    assert_eq!(s.initial_xz_m, [3.0, 3.0]);
    assert_eq!(s.placement, PlacementMode::Free);
    assert_eq!(s.pose_listen_addr, "127.0.0.1:9600");
}

#[test]
fn saved_center_loads_old_json_and_rejects_invalid_offsets() {
    let mut old: serde_json::Value =
        serde_json::from_str(&Settings::default().to_json().unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("room_to_volume_m");
    assert_eq!(
        Settings::from_json(&old.to_string())
            .unwrap()
            .room_to_volume_m,
        None
    );
    assert_eq!(
        Settings::from_json(&old.to_string())
            .unwrap()
            .center_set_at_utc,
        None
    );
    let mut settings = Settings::default();
    settings.room_to_volume_m = Some([1.0, 0.0, -2.0]);
    settings.center_set_at_utc = Some("2026-11-20 22:40 UTC".into());
    assert_eq!(
        Settings::from_json(&settings.to_json().unwrap())
            .unwrap()
            .room_to_volume_m,
        settings.room_to_volume_m
    );
    settings.room_to_volume_m = Some([f32::NAN, 0.0, 0.0]);
    assert!(settings.validate().is_err());
}

#[test]
fn saved_center_survives_new_tracker_and_clearing_restores_auto_align() {
    let mut settings = Settings::default();
    settings.room_to_volume_m = Some([1.0, 0.0, -1.0]);
    let mut tracker = PoseTracker::new();
    tracker
        .ingest(pose(1.0, Space::Room, 1), &settings)
        .unwrap();
    assert_eq!(tracker.room_to_volume(), Some([1.0, 0.0, -1.0]));
    assert_eq!(tracker.dancer_position().unwrap()[0], 2.0);
    let mut new_source = pose(1.5, Space::Room, 2);
    new_source.source = "other-source".into();
    tracker.ingest(new_source, &settings).unwrap();
    assert_eq!(tracker.room_to_volume(), Some([1.0, 0.0, -1.0]));
    settings.room_to_volume_m = None;
    let mut engine = Engine::new(Settings {
        room_to_volume_m: Some([1.0, 0.0, -1.0]),
        ..Settings::default()
    })
    .unwrap();
    engine
        .step_with_pose(Some(pose(1.0, Space::Room, 1)))
        .unwrap();
    engine.set_settings(settings).unwrap();
    engine
        .step_with_pose(Some(pose(1.0, Space::Room, 2)))
        .unwrap();
    assert_eq!(engine.dancer_position().unwrap()[0], 3.0);
}

#[test]
fn explicit_align_still_overrides_a_saved_center_until_source_restart() {
    let mut settings = Settings::default();
    settings.room_to_volume_m = Some([1.0, 0.0, -1.0]);
    let mut tracker = PoseTracker::new();
    tracker
        .ingest(pose(1.0, Space::Room, 1), &settings)
        .unwrap();
    tracker
        .align(&pose(1.5, Space::Room, 2), &settings)
        .unwrap();
    tracker
        .ingest(pose(1.5, Space::Room, 3), &settings)
        .unwrap();
    assert_eq!(tracker.dancer_position().unwrap()[0], 3.0);
}

#[test]
fn take_round_trip_carries_saved_center() {
    let mut settings = small_settings(sbf_core::settings::SimMode::Bounce);
    settings.room_to_volume_m = Some([0.25, 0.0, -0.5]);
    let mut engine = Engine::new(settings).unwrap();
    engine.start_recording().unwrap();
    engine
        .step_with_pose(Some(pose(0.1, Space::Room, 1)))
        .unwrap();
    let take = engine.stop_recording().unwrap();
    let mut bytes = Vec::new();
    take.save(&mut bytes).unwrap();
    assert_eq!(
        Take::load(bytes.as_slice())
            .unwrap()
            .settings
            .room_to_volume_m,
        Some([0.25, 0.0, -0.5])
    );
}

#[test]
fn version_one_take_still_loads_without_a_saved_center() {
    #[derive(Serialize)]
    struct OldSettings<'a> {
        version: u32,
        volume_size_m: [f32; 3],
        spacing_m: f32,
        initial_xz_m: [f32; 2],
        placement: PlacementMode,
        mode: sbf_core::settings::SimMode,
        sensitivity: f32,
        stiffness: f32,
        damping: f32,
        restitution: f32,
        influence_radius_m: f32,
        pose_listen_addr: &'a str,
        keyframe_interval_steps: u32,
    }
    #[derive(Serialize)]
    struct OldTake<'a> {
        settings: OldSettings<'a>,
        steps: Vec<OldStep<'a>>,
        keyframes: &'a [sbf_core::take::Keyframe],
    }
    #[derive(Serialize)]
    struct OldStep<'a> {
        step_index: usize,
        pose: Option<&'a Packet>,
        influencers: &'a [Capsule],
        mode: sbf_core::settings::SimMode,
        sensitivity: f32,
        stiffness: f32,
        damping: f32,
        restitution: f32,
        dancer_position: Option<[f32; 3]>,
    }
    let settings = small_settings(sbf_core::settings::SimMode::Bounce);
    let mut engine = Engine::new(settings).unwrap();
    engine.start_recording().unwrap();
    engine.step_synthetic(0.0);
    let take = engine.stop_recording().unwrap();
    let s = &take.settings;
    let legacy = OldTake {
        settings: OldSettings {
            version: s.version,
            volume_size_m: s.volume_size_m,
            spacing_m: s.spacing_m,
            initial_xz_m: s.initial_xz_m,
            placement: s.placement,
            mode: s.mode,
            sensitivity: s.sensitivity,
            stiffness: s.stiffness,
            damping: s.damping,
            restitution: s.restitution,
            influence_radius_m: s.influence_radius_m,
            pose_listen_addr: &s.pose_listen_addr,
            keyframe_interval_steps: s.keyframe_interval_steps,
        },
        steps: take
            .steps
            .iter()
            .map(|s| OldStep {
                step_index: s.step_index,
                pose: None,
                influencers: &s.influencers,
                mode: s.mode,
                sensitivity: s.sensitivity,
                stiffness: s.stiffness,
                damping: s.damping,
                restitution: s.restitution,
                dancer_position: s.dancer_position,
            })
            .collect(),
        keyframes: &take.keyframes,
    };
    let body = bincode::serialize(&legacy).unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&body).unwrap();
    let zipped = encoder.finish().unwrap();
    let mut bytes = b"SBFT".to_vec();
    for number in [
        1u64,
        s.validate().unwrap() as u64,
        take.steps.len() as u64,
        take.keyframes.len() as u64,
        body.len() as u64,
        zipped.len() as u64,
    ] {
        bytes.extend_from_slice(&number.to_le_bytes());
    }
    bytes.extend_from_slice(&crc32fast::hash(&body).to_le_bytes());
    bytes.extend_from_slice(&zipped);
    let loaded = Take::load(bytes.as_slice()).unwrap();
    assert_eq!(loaded.settings.room_to_volume_m, None);
    assert_eq!(loaded.steps.len(), 1);
    let mut timeline = Timeline::new(loaded).unwrap();
    let opened = timeline.lattice().positions().to_vec();
    timeline.seek_step(0).unwrap();
    assert_eq!(opened, timeline.lattice().positions());
}

#[test]
fn settings_validation_and_json() {
    let s = Settings::default();
    assert_eq!(s.validate().unwrap(), 61usize.pow(3));
    assert_eq!(Settings::from_json(&s.to_json().unwrap()).unwrap(), s);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut x = s.clone();
        x.spacing_m = bad;
        assert!(x.validate().is_err());
        let mut x = s.clone();
        x.volume_size_m[0] = bad;
        assert!(x.validate().is_err());
    }
    let mut x = s.clone();
    x.initial_xz_m = [7.0, 3.0];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.spacing_m = 0.05;
    assert_eq!(x.validate().unwrap(), 121usize.pow(3));
    x.spacing_m = 0.001;
    assert!(x.validate().unwrap_err().contains("cap"));
    assert!(Settings::from_json(r#"{"version":2}"#).is_err());
}

fn sample_capsule() -> Capsule {
    Capsule {
        a: [1.0, 1.0, 1.0],
        b: [1.0, 2.0, 1.0],
        va: [2.0, 0.0, 0.0],
        vb: [2.0, 0.0, 0.0],
        radius: 0.5,
    }
}
#[test]
fn lattice_geometry_modes_and_parallel_identity() {
    let mut s = Settings::default();
    s.volume_size_m = [1.0, 2.0, 0.5];
    s.spacing_m = 0.5;
    s.initial_xz_m = [0.5, 0.25];
    let l = Lattice::new(&s).unwrap();
    assert_eq!(l.rest().len(), 30);
    assert_eq!(l.rest()[0], [0.0; 3]);
    assert_eq!(*l.rest().last().unwrap(), [1.0, 2.0, 0.5]);
    s.volume_size_m = [3.0; 3];
    s.spacing_m = 0.1;
    s.initial_xz_m = [1.5; 2];
    let mut a = Lattice::new(&s).unwrap();
    let mut b = Lattice::new(&s).unwrap();
    for _ in 0..20 {
        a.step(&[sample_capsule()], &s, false);
        b.step(&[sample_capsule()], &s, true);
    }
    assert_eq!(a.positions(), b.positions());
    assert_eq!(a.velocities(), b.velocities());
    for _ in 0..300 {
        a.step(&[], &s, false);
    }
    let displaced = a
        .positions()
        .iter()
        .zip(a.rest())
        .map(|(p, r)| (p[0] - r[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(displaced < 0.001);
    s.mode = sbf_core::settings::SimMode::Persist;
    let mut p = Lattice::new(&s).unwrap();
    for _ in 0..20 {
        p.step(&[sample_capsule()], &s, false);
    }
    for _ in 0..300 {
        p.step(&[], &s, false);
    }
    assert!(
        p.positions()
            .iter()
            .zip(p.rest())
            .any(|(p, r)| p[0] - r[0] > 0.01)
    );
}

fn pose(x: f32, space: Space, t: u64) -> Packet {
    Packet {
        v: 0,
        source: "test".into(),
        frame: t,
        t_capture_ns: t,
        t_send_ns: t,
        space,
        mode: None,
        detected: 1,
        outside: 0,
        people: Vec::new(),
        joints: vec![
            Joint {
                name: "left_hip".into(),
                x: x - 0.2,
                y: 1.0,
                z: 2.0,
                conf: 1.0,
            },
            Joint {
                name: "right_hip".into(),
                x: x + 0.2,
                y: 1.0,
                z: 2.0,
                conf: 1.0,
            },
            Joint {
                name: "left_shoulder".into(),
                x: x - 0.2,
                y: 1.5,
                z: 2.0,
                conf: 1.0,
            },
            Joint {
                name: "right_shoulder".into(),
                x: x + 0.2,
                y: 1.5,
                z: 2.0,
                conf: 1.0,
            },
            Joint {
                name: "nose".into(),
                x,
                y: 1.9,
                z: 2.0,
                conf: 1.0,
            },
        ],
    }
}
#[test]
fn pose_rejects_hostile_packets_and_tracks_velocity() {
    let good = serde_json::to_vec(&pose(1.0, Space::Room, 1_000_000_000)).unwrap();
    assert!(parse_packet(&good).is_ok());
    assert_eq!(parse_packet(b"not json"), Err(PacketError::Malformed));
    assert_eq!(
        parse_packet(br#"{"space":"room","joints":[]}"#),
        Err(PacketError::Malformed)
    );
    let mut v: serde_json::Value = serde_json::from_slice(&good).unwrap();
    v["v"] = serde_json::json!(2);
    assert_eq!(
        parse_packet(v.to_string().as_bytes()),
        Err(PacketError::WrongVersion)
    );
    v["v"] = serde_json::json!(0);
    v["space"] = serde_json::json!("elsewhere");
    assert_eq!(
        parse_packet(v.to_string().as_bytes()),
        Err(PacketError::UnknownSpace)
    );
    v["space"] = serde_json::json!("room");
    v["joints"][0]["x"] = serde_json::json!(1e100);
    assert_eq!(
        parse_packet(v.to_string().as_bytes()),
        Err(PacketError::NonFinite)
    );
    v["joints"][0]["x"] = serde_json::json!(1.0);
    v["joints"][0]["conf"] = serde_json::json!(2.0);
    assert_eq!(
        parse_packet(v.to_string().as_bytes()),
        Err(PacketError::Malformed)
    );
    let s = Settings::default();
    let mut tr = PoseTracker::new();
    tr.ingest(pose(1.0, Space::Room, 1_000_000_000), &s)
        .unwrap();
    assert_eq!(tr.dancer_position().unwrap(), [3.0, 1.0, 3.0]);
    assert!(tr.capsules().len() >= 6); // derived pelvis, neck, head
    tr.ingest(pose(1.1, Space::Room, 1_100_000_000), &s)
        .unwrap();
    assert!(tr.capsules().iter().any(|c| c.va[0] > 0.9));
    assert!(
        tr.ingest(pose(1.2, Space::Room, 1_100_000_000), &s)
            .is_err()
    );
    tr.ingest(pose(1.2, Space::Room, 2_000_000_000), &s)
        .unwrap();
    assert!(tr.capsules().iter().all(|c| c.va == [0.0; 3]));
    let partial = Packet {
        joints: vec![
            Joint {
                name: "left_elbow".into(),
                x: 1.0,
                y: 1.0,
                z: 2.0,
                conf: 1.0,
            },
            Joint {
                name: "left_wrist".into(),
                x: 1.2,
                y: 1.0,
                z: 2.0,
                conf: 1.0,
            },
        ],
        t_capture_ns: 2_100_000_000,
        frame: 2_100_000_000,
        ..pose(1.0, Space::Room, 2_100_000_000)
    };
    tr.ingest(partial, &s).unwrap();
    assert_eq!(tr.capsules().len(), 1);
}
#[test]
fn free_align_locked_camera_and_synthetic() {
    let mut s = Settings::default();
    let mut tr = PoseTracker::new();
    let p = pose(1.0, Space::Room, 1);
    tr.ingest(p.clone(), &s).unwrap();
    tr.ingest(pose(1.5, Space::Room, 2), &s).unwrap();
    assert_eq!(tr.dancer_position().unwrap()[0], 3.5);
    tr.align(&pose(1.5, Space::Room, 3), &s).unwrap();
    assert_eq!(tr.dancer_position().unwrap()[0], 3.0);
    let reason = tr.ingest(pose(1.0, Space::Camera, 4), &s).unwrap_err();
    assert!(reason.contains("Locked"));
    s.placement = PlacementMode::Locked;
    tr.ingest(pose(1.0, Space::Camera, 5), &s).unwrap();
    assert_eq!(tr.dancer_position().unwrap()[0], 3.0);
    let caps = dancer(0.0, &s);
    assert_eq!(caps.len(), 15);
    assert!(caps.iter().any(|c| c.va[0] > 0.1));
    let mut engine = Engine::new(s.clone()).unwrap();
    engine
        .step_with_pose(Some(pose(1.0, Space::Camera, 10)))
        .unwrap();
    s.placement = PlacementMode::Free;
    assert!(engine.set_settings(s).unwrap_err().contains("Locked"));
    let mut free = Engine::new(Settings::default()).unwrap();
    free.step_with_pose(Some(pose(1.0, Space::Room, 10)))
        .unwrap();
    let mut changed = free.settings().clone();
    changed.initial_xz_m[0] = 4.0;
    free.set_settings(changed).unwrap();
    free.step_with_pose(Some(pose(1.0, Space::Room, 11)))
        .unwrap();
    assert_eq!(free.dancer_position().unwrap()[0], 4.0);
}

fn small_settings(mode: sbf_core::settings::SimMode) -> Settings {
    let mut s = Settings::default();
    s.volume_size_m = [1.0, 2.0, 1.0];
    s.spacing_m = 0.2;
    s.initial_xz_m = [0.5, 0.5];
    s.mode = mode;
    s.keyframe_interval_steps = 7;
    s
}
#[test]
fn opening_take_restores_initial_frame_and_play_matches_seek() {
    let mut engine = Engine::new(small_settings(sbf_core::settings::SimMode::Persist)).unwrap();
    for n in 0..12 {
        engine.step_synthetic(n as f32 / 60.0);
    }
    engine.start_recording().unwrap();
    for n in 0..25 {
        engine.step_synthetic(n as f32 / 60.0);
    }
    let take = engine.stop_recording().unwrap();
    let mut opened = Timeline::new(take.clone()).unwrap();
    let mut sought = Timeline::new(take).unwrap();
    sought.seek_step(0).unwrap();
    assert_eq!(
        opened.lattice().positions(),
        sought.lattice().positions(),
        "open frame differs from seek(0)"
    );
    assert_eq!(opened.lattice().velocities(), sought.lattice().velocities());
    opened.play();
    for n in [1, 8, 15, 25] {
        opened
            .advance((n - opened.step_index()) as f64 / 60.0)
            .unwrap();
        sought.seek_step(n).unwrap();
        assert_eq!(
            opened.lattice().positions(),
            sought.lattice().positions(),
            "play differs at step {n}"
        );
        assert_eq!(opened.lattice().velocities(), sought.lattice().velocities());
    }
}

#[test]
fn recording_starts_at_rest_and_reset_preserves_settings() {
    let mut settings = small_settings(sbf_core::settings::SimMode::Persist);
    settings.room_to_volume_m = Some([0.1, 0.0, -0.1]);
    let mut engine = Engine::new(settings.clone()).unwrap();
    for n in 0..12 {
        engine.step_synthetic(n as f32 / 60.0);
    }
    assert_ne!(engine.lattice().positions(), engine.lattice().rest());
    engine.start_recording().unwrap();
    assert_eq!(
        engine.lattice().positions(),
        engine.lattice().rest(),
        "REC retained live displacement"
    );
    assert!(engine.lattice().velocities().iter().all(|v| *v == [0.0; 3]));
    engine.step_with_pose(None).unwrap();
    assert_eq!(engine.lattice().positions(), engine.lattice().rest());
    assert!(engine.reset_dots().is_err());
    let take = engine.stop_recording().unwrap();
    assert!(
        take.keyframes[0]
            .dots
            .iter()
            .all(|d| d.velocity == [0.0; 3])
    );
    for n in 0..4 {
        engine.step_synthetic(n as f32 / 60.0);
    }
    engine.reset_dots().unwrap();
    assert_eq!(engine.lattice().positions(), engine.lattice().rest());
    engine.step_with_pose(None).unwrap();
    assert_eq!(
        engine.lattice().positions(),
        engine.lattice().rest(),
        "stale live influencer moved reset dots"
    );
    assert_eq!(engine.settings(), &settings);
}
#[test]
fn record_seek_and_timeline_are_exact_in_both_modes() {
    for mode in [
        sbf_core::settings::SimMode::Bounce,
        sbf_core::settings::SimMode::Persist,
    ] {
        let mut engine = Engine::new(small_settings(mode)).unwrap();
        engine.start_recording().unwrap();
        let mut snapshots = vec![(
            engine.lattice().positions().to_vec(),
            engine.lattice().velocities().to_vec(),
        )];
        for n in 0..35 {
            engine.step_synthetic(n as f32 / 60.0);
            snapshots.push((
                engine.lattice().positions().to_vec(),
                engine.lattice().velocities().to_vec(),
            ));
        }
        let take = engine.stop_recording().unwrap();
        assert_eq!(take.steps.len(), 35);
        assert_eq!(take.steps[0].step_index, 0);
        assert_eq!(take.steps[34].step_index, 34);
        assert!(take.keyframes.len() > 2);
        assert!(take.keyframes[0].full);
        let mut timeline = Timeline::new(take).unwrap();
        for &n in &[0, 1, 6, 7, 13, 14, 23, 35] {
            timeline.seek_step(n).unwrap();
            assert_eq!(timeline.lattice().positions(), snapshots[n].0);
            assert_eq!(timeline.lattice().velocities(), snapshots[n].1);
            if n > 0 {
                assert_eq!(timeline.influencers().len(), 15);
            }
        }
        timeline.seek_step(10).unwrap();
        timeline.jog(-1).unwrap();
        assert_eq!(timeline.step_index(), 9);
        timeline.jog(1).unwrap();
        assert_eq!(timeline.step_index(), 10);
        timeline.set_speed(-8.0).unwrap();
        timeline.play();
        timeline.advance(0.1).unwrap();
        assert!(timeline.step_index() < 10);
        timeline.seek_step(35).unwrap();
        timeline.set_speed(8.0).unwrap();
        timeline.play();
        timeline.advance(1.0).unwrap();
        assert_eq!(timeline.step_index(), 35);
        assert!(!timeline.is_playing());
        timeline.seek_step(0).unwrap();
        timeline.set_speed(0.5).unwrap();
        timeline.play();
        timeline.advance(1.0 / 60.0).unwrap();
        assert_eq!(timeline.step_index(), 0);
        timeline.advance(1.0 / 60.0).unwrap();
        assert_eq!(timeline.step_index(), 1);
        timeline.set_speed(1.0).unwrap();
        timeline.advance(34.0 / 60.0).unwrap();
        assert_eq!(timeline.step_index(), 35);
        assert_eq!(timeline.lattice().positions(), snapshots[35].0);
    }
}
#[test]
fn recording_refuses_grid_change_and_take_rejects_corruption() {
    let mut engine = Engine::new(small_settings(sbf_core::settings::SimMode::Bounce)).unwrap();
    engine.start_recording().unwrap();
    let mut changed = engine.settings().clone();
    changed.spacing_m = 0.1;
    assert!(engine.set_settings(changed).is_err());
    engine
        .step_with_pose(Some(pose(0.3, Space::Room, 1_000_000_000)))
        .unwrap();
    let mut changed = engine.settings().clone();
    changed.sensitivity *= 2.0;
    engine.set_settings(changed).unwrap();
    engine.step_with_pose(None).unwrap();
    let final_positions = engine.lattice().positions().to_vec();
    let final_velocities = engine.lattice().velocities().to_vec();
    let take = engine.stop_recording().unwrap();
    assert_eq!(
        take.steps[0].pose.as_ref().unwrap().t_capture_ns,
        1_000_000_000
    );
    let mut bytes = Vec::new();
    take.save(&mut bytes).unwrap();
    let loaded = Take::load(bytes.as_slice()).unwrap();
    assert_eq!(loaded.steps.len(), 2);
    assert_eq!(loaded.settings, take.settings);
    let mut timeline = Timeline::new(loaded).unwrap();
    timeline.seek_step(2).unwrap();
    assert_eq!(timeline.lattice().positions(), final_positions);
    assert_eq!(timeline.lattice().velocities(), final_velocities);
    assert!(Take::load(&bytes[..bytes.len() - 3]).is_err());
    let mut bad = bytes.clone();
    bad[0] ^= 0xff;
    assert!(Take::load(bad.as_slice()).is_err());
    let mut bad = bytes.clone();
    bad[4] ^= 0xff;
    assert!(Take::load(bad.as_slice()).is_err());
    let mut bad = bytes.clone();
    bad[8..16].copy_from_slice(&999u64.to_le_bytes());
    assert!(Take::load(bad.as_slice()).is_err());
    let mut bad = bytes.clone();
    let end = bad.len() - 1;
    bad[end] ^= 0xff;
    assert!(Take::load(bad.as_slice()).is_err());
}

#[test]
fn udp_receiver_keeps_latest_and_counts_rejections() {
    let receiver = UdpPoseReceiver::bind("127.0.0.1:0").unwrap();
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    sender.send_to(b"garbage", receiver.local_addr()).unwrap();
    for n in 1..=3 {
        sender
            .send_to(
                &serde_json::to_vec(&pose(n as f32, Space::Room, n)).unwrap(),
                receiver.local_addr(),
            )
            .unwrap();
    }
    let started = std::time::Instant::now();
    let mut latest = None;
    while receiver.rejection_counts()[0] == 0
        || latest.as_ref().is_none_or(|p: &Packet| p.frame != 3)
    {
        latest = receiver.take_latest().or(latest);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(receiver.rejection_counts()[0], 1);
    assert_eq!(latest.unwrap().frame, 3);
}

fn framed(x: f32, frame: u64, t: u64) -> Packet {
    let mut p = pose(x, Space::Room, t);
    p.frame = frame;
    p
}

#[test]
fn restarted_sender_with_newer_capture_time_is_a_new_stream() {
    // Sensing restarted (Stop then Start): frames count from 0 again, the clock keeps going.
    let s = Settings::default();
    let mut tr = PoseTracker::new();
    tr.ingest(framed(1.0, 1458, 1_000_000_000), &s).unwrap();
    tr.ingest(framed(1.1, 1459, 1_040_000_000), &s).unwrap();
    tr.ingest(framed(1.5, 0, 9_000_000_000), &s).unwrap();
    // A new stream starts without velocity history from the old one.
    assert!(tr.capsules().iter().all(|c| c.va == [0.0; 3]));
    tr.ingest(framed(1.6, 1, 9_100_000_000), &s).unwrap();
    assert!(tr.capsules().iter().any(|c| c.va[0] > 0.9));
}

#[test]
fn stale_or_repeated_frames_are_still_refused() {
    let s = Settings::default();
    let mut tr = PoseTracker::new();
    tr.ingest(framed(1.0, 3000, 2_000_000_000), &s).unwrap();
    // Reordered datagram: older frame and older capture time.
    assert!(tr.ingest(framed(1.0, 2999, 1_990_000_000), &s).is_err());
    // Repeated frame number, even with a newer clock.
    assert!(tr.ingest(framed(1.0, 3000, 2_010_000_000), &s).is_err());
    // Newer frame but older capture time.
    assert!(tr.ingest(framed(1.0, 3001, 1_000_000_000), &s).is_err());
    tr.ingest(framed(1.0, 3001, 2_040_000_000), &s).unwrap();
}

#[test]
fn engine_keeps_moving_dots_after_sensing_restart() {
    let mut engine = Engine::new(Settings::default()).unwrap();
    engine
        .step_with_pose(Some(framed(1.0, 1458, 1_000_000_000)))
        .unwrap();
    let before = engine.dancer_position().unwrap();
    engine
        .step_with_pose(Some(framed(1.4, 0, 9_000_000_000)))
        .unwrap();
    engine
        .step_with_pose(Some(framed(1.6, 1, 9_040_000_000)))
        .unwrap();
    assert_ne!(engine.dancer_position().unwrap(), before);
}

#[test]
fn receiver_counts_each_process_sending_poses() {
    // An old sensing process left running after the app quit sends alongside the new one;
    // the app warns when it sees more than one sender (user, 2026-11-22: flicker, area size jumping).
    let receiver = UdpPoseReceiver::bind("127.0.0.1:0").unwrap();
    let window = std::time::Duration::from_secs(2);
    assert_eq!(receiver.active_senders(window), 0);
    let first = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let second = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let send = |s: &std::net::UdpSocket, n: u64| {
        s.send_to(
            &serde_json::to_vec(&pose(1.0, Space::Room, n)).unwrap(),
            receiver.local_addr(),
        )
        .unwrap();
    };
    send(&first, 1);
    send(&first, 2);
    let started = std::time::Instant::now();
    while receiver.active_senders(window) < 1 {
        assert!(started.elapsed() < window);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(receiver.active_senders(window), 1);
    send(&second, 3);
    while receiver.active_senders(window) < 2 {
        assert!(started.elapsed() < window);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Senders that have gone quiet stop counting.
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert_eq!(
        receiver.active_senders(std::time::Duration::from_millis(30)),
        0
    );
    // Rejected datagrams do not count as a sensing process.
    let junk = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    junk.send_to(b"garbage", receiver.local_addr()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(
        receiver.active_senders(std::time::Duration::from_millis(40)),
        0
    );
}
