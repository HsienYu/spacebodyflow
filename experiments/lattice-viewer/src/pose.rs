use lattice_bench::Capsule;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const EDGES: &[(&str, &str)] = &[
    ("left_shoulder", "right_shoulder"),
    ("left_shoulder", "left_elbow"),
    ("left_elbow", "left_wrist"),
    ("right_shoulder", "right_elbow"),
    ("right_elbow", "right_wrist"),
    ("left_hip", "right_hip"),
    ("left_hip", "left_knee"),
    ("left_knee", "left_ankle"),
    ("right_hip", "right_knee"),
    ("right_knee", "right_ankle"),
    ("pelvis", "neck"),
    ("neck", "head"),
    ("neck", "left_shoulder"),
    ("neck", "right_shoulder"),
    ("pelvis", "left_hip"),
    ("pelvis", "right_hip"),
];
const MAX_SPEED: f32 = 6.0;
const GAP: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Deserialize)]
pub struct Joint {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub conf: f32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Packet {
    pub v: u32,
    pub source: String,
    #[allow(dead_code)] // part of pose stream v0; the viewer does not use it yet
    pub frame: u64,
    pub t_capture_ns: u64,
    #[allow(dead_code)] // part of pose stream v0; the viewer does not use it yet
    pub t_send_ns: u64,
    pub space: String,
    pub joints: Vec<Joint>,
}
#[derive(Debug, PartialEq)]
pub enum PacketError {
    Malformed,
    WrongVersion,
}

pub fn parse_packet(data: &[u8]) -> Result<Packet, PacketError> {
    let p: Packet = serde_json::from_slice(data).map_err(|_| PacketError::Malformed)?;
    if p.v != 0 {
        return Err(PacketError::WrongVersion);
    }
    if p.space != "room" && p.space != "camera" {
        return Err(PacketError::Malformed);
    }
    if p.joints.len() > 64
        || p.source.len() > 64
        || p.joints.iter().any(|j| {
            j.name.len() > 64
                || ![j.x, j.y, j.z, j.conf].iter().all(|x| x.is_finite())
                || !(0.0..=1.0).contains(&j.conf)
        })
    {
        return Err(PacketError::Malformed);
    }
    Ok(p)
}

#[derive(Clone, Copy)]
pub struct Placement {
    pub anchor: [f32; 3],
    pub room_offset: [f32; 3],
    pub mirror: bool,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            anchor: [3.0, 1.0, 3.0],
            room_offset: [0.0; 3],
            mirror: false,
        }
    }
}
pub fn map_joint(j: &Joint, space: &str, p: Placement) -> [f32; 3] {
    if space == "room" {
        [
            j.x + p.room_offset[0],
            j.y + p.room_offset[1],
            j.z + p.room_offset[2],
        ]
    } else {
        [
            p.anchor[0] + if p.mirror { -j.x } else { j.x },
            p.anchor[1] - j.y,
            p.anchor[2] + j.z,
        ]
    }
}

pub struct PoseTracker {
    previous: HashMap<String, ([f32; 3], [f32; 3])>,
    previous_at: Option<Instant>,
    previous_capture_ns: Option<u64>,
    pub capsules: Vec<Capsule>,
    pub last_at: Option<Instant>,
    pub packet_count: u64,
    pub invalid_count: u64,
    pub wrong_version_count: u64,
}
impl PoseTracker {
    pub fn new() -> Self {
        Self {
            previous: HashMap::new(),
            previous_at: None,
            previous_capture_ns: None,
            capsules: vec![],
            last_at: None,
            packet_count: 0,
            invalid_count: 0,
            wrong_version_count: 0,
        }
    }
    pub fn ingest_bytes(&mut self, data: &[u8], now: Instant, placement: Placement, radius: f32) {
        match parse_packet(data) {
            Ok(p) => self.ingest(p, now, placement, radius),
            Err(PacketError::Malformed) => self.invalid_count += 1,
            Err(PacketError::WrongVersion) => self.wrong_version_count += 1,
        }
    }
    pub fn ingest(&mut self, p: Packet, now: Instant, placement: Placement, radius: f32) {
        let dt = self
            .previous_capture_ns
            .and_then(|last| p.t_capture_ns.checked_sub(last))
            .map(|ns| ns as f32 * 1e-9)
            .filter(|dt| *dt > 0.001 && *dt <= GAP.as_secs_f32());
        let valid_dt = self
            .previous_at
            .is_some_and(|at| now.duration_since(at) <= GAP)
            && dt.is_some();
        let mut next = HashMap::new();
        for j in &p.joints {
            if j.conf < 0.3 {
                continue;
            }
            let pos = map_joint(j, &p.space, placement);
            let vel = if valid_dt {
                self.previous
                    .get(&j.name)
                    .map(|(old, smooth)| {
                        let dt = dt.unwrap();
                        let raw = [
                            (pos[0] - old[0]) / dt,
                            (pos[1] - old[1]) / dt,
                            (pos[2] - old[2]) / dt,
                        ];
                        let blend = [
                            raw[0] * 0.55 + smooth[0] * 0.45,
                            raw[1] * 0.55 + smooth[1] * 0.45,
                            raw[2] * 0.55 + smooth[2] * 0.45,
                        ];
                        clamp_speed(blend)
                    })
                    .unwrap_or([0.0; 3])
            } else {
                [0.0; 3]
            };
            next.insert(j.name.clone(), (pos, vel));
        }
        self.capsules = EDGES
            .iter()
            .filter_map(|&(a, b)| {
                let (pa, va) = next.get(a)?;
                let (pb, vb) = next.get(b)?;
                Some(Capsule {
                    a: [pa[0], pa[1], pa[2], radius],
                    b: [pb[0], pb[1], pb[2], radius],
                    va: [va[0], va[1], va[2], 0.0],
                    vb: [vb[0], vb[1], vb[2], 0.0],
                })
            })
            .collect();
        self.previous = next;
        self.previous_at = Some(now);
        self.previous_capture_ns = Some(p.t_capture_ns);
        self.last_at = Some(now);
        self.packet_count += 1;
    }
    pub fn expire(&mut self, now: Instant) {
        if self.last_at.is_some_and(|t| now.duration_since(t) > GAP) {
            self.capsules.clear();
            self.previous.clear();
            self.previous_at = None;
            self.previous_capture_ns = None;
        }
    }
}
fn clamp_speed(mut v: [f32; 3]) -> [f32; 3] {
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if speed > MAX_SPEED {
        for x in &mut v {
            *x *= MAX_SPEED / speed;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(joints: Vec<Joint>, ns: u64) -> Packet {
        Packet {
            v: 0,
            source: "test".into(),
            frame: 0,
            t_capture_ns: ns,
            t_send_ns: ns,
            space: "camera".into(),
            joints,
        }
    }
    fn joint(name: &str, x: f32, y: f32, z: f32) -> Joint {
        Joint {
            name: name.into(),
            x,
            y,
            z,
            conf: 1.0,
        }
    }
    #[test]
    fn parsing() {
        let good = br#"{"v":0,"source":"test","frame":1,"t_capture_ns":1,"t_send_ns":2,"space":"room","joints":[]}"#;
        assert!(parse_packet(good).is_ok());
        assert_eq!(
            parse_packet(b"garbage").unwrap_err(),
            PacketError::Malformed
        );
        assert_eq!(parse_packet(br#"{"v":1,"source":"test","frame":1,"t_capture_ns":1,"t_send_ns":2,"space":"room","joints":[]}"#).unwrap_err(),PacketError::WrongVersion);
        assert_eq!(parse_packet(br#"{"v":0,"source":"test","frame":1,"t_capture_ns":1,"t_send_ns":2,"space":"evil","joints":[]}"#).unwrap_err(),PacketError::Malformed);
    }
    #[test]
    fn mapping() {
        let j = joint("left_wrist", 0.4, 0.3, -0.2);
        let p = Placement {
            anchor: [2.0, 1.5, 4.0],
            room_offset: [1.0, 2.0, 3.0],
            mirror: false,
        };
        assert_eq!(map_joint(&j, "camera", p), [2.4, 1.2, 3.8]);
        assert_eq!(
            map_joint(&j, "camera", Placement { mirror: true, ..p }),
            [1.6, 1.2, 3.8]
        );
        assert_eq!(map_joint(&j, "room", p), [1.4, 2.3, 2.8]);
    }
    #[test]
    fn edges_missing_and_velocity() {
        let t = Instant::now();
        let mut tr = PoseTracker::new();
        let p = Placement::default();
        tr.ingest(
            packet(
                vec![
                    joint("left_elbow", 0.0, 0.0, 0.0),
                    joint("left_wrist", 0.2, 0.0, 0.0),
                ],
                1_000_000_000,
            ),
            t,
            p,
            0.4,
        );
        assert_eq!(tr.capsules.len(), 1);
        assert_eq!(tr.capsules[0].va[0], 0.0);
        tr.ingest(
            packet(
                vec![
                    joint("left_elbow", 0.1, 0.0, 0.0),
                    joint("left_wrist", 0.3, 0.0, 0.0),
                ],
                1_100_000_000,
            ),
            t + Duration::from_millis(100),
            p,
            0.4,
        );
        assert_eq!(tr.capsules.len(), 1);
        assert!((tr.capsules[0].va[0] - 0.55).abs() < 0.01);
        tr.ingest(
            packet(vec![joint("left_wrist", 0.4, 0.0, 0.0)], 1_200_000_000),
            t + Duration::from_millis(200),
            p,
            0.4,
        );
        assert_eq!(tr.capsules.len(), 0);
    }
    #[test]
    fn gap_and_clamp() {
        let t = Instant::now();
        let mut tr = PoseTracker::new();
        let p = Placement::default();
        let joints = || {
            vec![
                joint("left_elbow", 0.0, 0.0, 0.0),
                joint("left_wrist", 0.2, 0.0, 0.0),
            ]
        };
        tr.ingest(packet(joints(), 1_000_000_000), t, p, 0.4);
        tr.ingest(
            packet(
                vec![
                    joint("left_elbow", 10.0, 0.0, 0.0),
                    joint("left_wrist", 10.2, 0.0, 0.0),
                ],
                1_100_000_000,
            ),
            t + Duration::from_millis(100),
            p,
            0.4,
        );
        assert!(tr.capsules[0].va[0] <= MAX_SPEED);
        tr.ingest(
            packet(joints(), 2_000_000_000),
            t + Duration::from_secs(1),
            p,
            0.4,
        );
        assert_eq!(tr.capsules[0].va[0], 0.0);
        tr.expire(t + Duration::from_secs(2));
        assert!(tr.capsules.is_empty());
    }
}
