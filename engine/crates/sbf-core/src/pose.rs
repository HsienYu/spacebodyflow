use crate::lattice::Capsule;
use crate::settings::{PlacementMode, Settings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const EDGES: &[(&str, &str)] = &[
    ("pelvis", "neck"),
    ("neck", "head"),
    ("neck", "left_shoulder"),
    ("neck", "right_shoulder"),
    ("left_shoulder", "left_elbow"),
    ("left_elbow", "left_wrist"),
    ("right_shoulder", "right_elbow"),
    ("right_elbow", "right_wrist"),
    ("pelvis", "left_hip"),
    ("pelvis", "right_hip"),
    ("left_hip", "left_knee"),
    ("left_knee", "left_ankle"),
    ("right_hip", "right_knee"),
    ("right_knee", "right_ankle"),
    ("left_ankle", "left_heel"),
    ("right_ankle", "right_heel"),
];
const MAX_SPEED: f32 = 6.0;
const MAX_GAP_NS: u64 = 250_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    Room,
    Camera,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub conf: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Packet {
    pub v: u32,
    pub source: String,
    pub frame: u64,
    pub t_capture_ns: u64,
    pub t_send_ns: u64,
    pub space: Space,
    pub joints: Vec<Joint>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketError {
    Malformed,
    WrongVersion,
    NonFinite,
    UnknownSpace,
}

/// Parse and validate one pose stream v0 UDP datagram.
pub fn parse_packet(data: &[u8]) -> Result<Packet, PacketError> {
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|_| PacketError::Malformed)?;
    match value.get("v").and_then(|v| v.as_u64()) {
        Some(0) => {}
        Some(_) => return Err(PacketError::WrongVersion),
        None => return Err(PacketError::Malformed),
    }
    match value.get("space").and_then(|v| v.as_str()) {
        Some("room" | "camera") => {}
        Some(_) => return Err(PacketError::UnknownSpace),
        None => return Err(PacketError::Malformed),
    }
    if let Some(joints) = value.get("joints").and_then(|v| v.as_array()) {
        for j in joints {
            for key in ["x", "y", "z", "conf"] {
                if let Some(n) = j.get(key).and_then(|v| v.as_f64()) {
                    if !n.is_finite() || n.abs() > f32::MAX as f64 {
                        return Err(PacketError::NonFinite);
                    }
                }
            }
        }
    }
    let p: Packet = serde_json::from_value(value).map_err(|_| PacketError::Malformed)?;
    validate_packet(&p)?;
    Ok(p)
}
fn validate_packet(p: &Packet) -> Result<(), PacketError> {
    if p.v != 0 {
        return Err(PacketError::WrongVersion);
    }
    if p.joints
        .iter()
        .any(|j| ![j.x, j.y, j.z, j.conf].iter().all(|v| v.is_finite()))
    {
        return Err(PacketError::NonFinite);
    }
    if p.source.len() > 64
        || p.joints.len() > 64
        || p.joints
            .iter()
            .any(|j| j.name.len() > 64 || !(0.0..=1.0).contains(&j.conf))
    {
        return Err(PacketError::Malformed);
    }
    Ok(())
}
fn midpoint(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ]
}
fn derive(map: &mut HashMap<String, [f32; 3]>, name: &str, a: &str, b: &str) {
    if !map.contains_key(name) {
        if let (Some(a), Some(b)) = (map.get(a), map.get(b)) {
            map.insert(name.into(), midpoint(*a, *b));
        }
    }
}
fn joints(p: &Packet) -> HashMap<String, [f32; 3]> {
    let mut map: HashMap<_, _> = p
        .joints
        .iter()
        .filter(|j| j.conf >= 0.3)
        .map(|j| (j.name.clone(), [j.x, j.y, j.z]))
        .collect();
    derive(&mut map, "pelvis", "left_hip", "right_hip");
    derive(&mut map, "neck", "left_shoulder", "right_shoulder");
    if !map.contains_key("head") {
        if let Some(nose) = map.get("nose") {
            map.insert("head".into(), *nose);
        }
    }
    map
}
/// Converts input joints to placed volume-space capsules and endpoint velocities.
#[derive(Default)]
pub struct PoseTracker {
    previous: HashMap<String, [f32; 3]>,
    previous_capture_ns: Option<u64>,
    previous_frame: Option<u64>,
    source: String,
    room_offset: Option<[f32; 3]>,
    locked_offset: Option<[f32; 3]>,
    capsules: Vec<Capsule>,
    dancer_pos: Option<[f32; 3]>,
}
impl PoseTracker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn capsules(&self) -> &[Capsule] {
        &self.capsules
    }
    pub fn dancer_position(&self) -> Option<[f32; 3]> {
        self.dancer_pos
    }
    pub fn room_to_volume(&self) -> Option<[f32; 3]> {
        self.room_offset
    }
    pub fn align(&mut self, p: &Packet, s: &Settings) -> Result<(), String> {
        if p.space != Space::Room {
            return Err("Align needs room-space pose".into());
        }
        let pelvis = *joints(p)
            .get("pelvis")
            .ok_or("Align needs pelvis or both hips")?;
        self.room_offset = Some([
            s.initial_xz_m[0] - pelvis[0],
            0.0,
            s.initial_xz_m[1] - pelvis[2],
        ]);
        self.previous.clear();
        self.previous_capture_ns = None;
        self.previous_frame = None;
        self.dancer_pos = Some([s.initial_xz_m[0], pelvis[1], s.initial_xz_m[1]]);
        Ok(())
    }
    pub fn ingest(&mut self, p: Packet, s: &Settings) -> Result<(), String> {
        validate_packet(&p).map_err(|e| format!("invalid packet: {e:?}"))?;
        if p.space == Space::Camera && s.placement == PlacementMode::Free {
            return Err("camera space requires Locked placement".into());
        }
        if self.source != p.source {
            self.previous.clear();
            self.previous_capture_ns = None;
            self.previous_frame = None;
            self.room_offset = None;
            self.locked_offset = None;
            self.source = p.source.clone();
        }
        if let Some(last) = self.previous_capture_ns {
            if p.t_capture_ns <= last || self.previous_frame.is_some_and(|f| p.frame <= f) {
                return Err("repeated or out-of-order pose frame".into());
            }
        }
        let raw = joints(&p);
        let pelvis = raw.get("pelvis").copied();
        if self.room_offset.is_none() {
            self.room_offset = s.room_to_volume_m;
        }
        if p.space == Space::Room
            && s.placement == PlacementMode::Free
            && self.room_offset.is_none()
        {
            self.align(&p, s)?;
        }
        let offset = match s.placement {
            PlacementMode::Free => self.room_offset.unwrap_or([0.0; 3]),
            PlacementMode::Locked => {
                if let Some(pelvis) = pelvis {
                    let offset = [
                        s.initial_xz_m[0] - pelvis[0],
                        0.0,
                        s.initial_xz_m[1] - pelvis[2],
                    ];
                    self.locked_offset = Some(offset);
                    offset
                } else {
                    self.locked_offset
                        .ok_or("pose needs pelvis or both hips for initial Locked placement")?
                }
            }
        };
        let mut placed = HashMap::new();
        for (name, xyz) in raw {
            placed.insert(name, [xyz[0] + offset[0], xyz[1], xyz[2] + offset[2]]);
        }
        let dt = self
            .previous_capture_ns
            .and_then(|last| p.t_capture_ns.checked_sub(last))
            .filter(|ns| *ns > 0 && *ns <= MAX_GAP_NS)
            .map(|ns| ns as f32 * 1e-9);
        let velocity = |name: &str, now: [f32; 3]| -> [f32; 3] {
            let Some(old) = self.previous.get(name) else {
                return [0.0; 3];
            };
            let Some(dt) = dt else { return [0.0; 3] };
            let mut v = [
                (now[0] - old[0]) / dt,
                (now[1] - old[1]) / dt,
                (now[2] - old[2]) / dt,
            ];
            let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if speed > MAX_SPEED {
                for x in &mut v {
                    *x *= MAX_SPEED / speed;
                }
            }
            v
        };
        self.capsules = EDGES
            .iter()
            .filter_map(|&(a, b)| {
                let pa = *placed.get(a)?;
                let pb = *placed.get(b)?;
                Some(Capsule {
                    a: pa,
                    b: pb,
                    va: velocity(a, pa),
                    vb: velocity(b, pb),
                    radius: s.influence_radius_m,
                })
            })
            .collect();
        self.dancer_pos = placed.get("pelvis").copied().or(self.dancer_pos);
        self.previous = placed;
        self.previous_capture_ns = Some(p.t_capture_ns);
        self.previous_frame = Some(p.frame);
        Ok(())
    }
}

/// Nonblocking latest-pose mailbox fed by a UDP receiver thread.
pub struct UdpPoseReceiver {
    latest: Arc<Mutex<Option<Packet>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    rejected: [Arc<AtomicU64>; 4],
    addr: SocketAddr,
}
impl UdpPoseReceiver {
    pub fn bind(addr: &str) -> Result<Self, String> {
        let socket = UdpSocket::bind(addr).map_err(|e| e.to_string())?;
        let addr = socket.local_addr().map_err(|e| e.to_string())?;
        socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|e| e.to_string())?;
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let rejected = std::array::from_fn::<_, 4, _>(|_| Arc::new(AtomicU64::new(0)));
        let (l, z, r) = (latest.clone(), stop.clone(), rejected.clone());
        let thread = thread::spawn(move || {
            let mut data = [0u8; 65536];
            while !z.load(Ordering::Relaxed) {
                match socket.recv_from(&mut data) {
                    Ok((n, _)) => match parse_packet(&data[..n]) {
                        Ok(p) => {
                            if let Ok(mut slot) = l.lock() {
                                *slot = Some(p);
                            }
                        }
                        Err(e) => {
                            let i = match e {
                                PacketError::Malformed => 0,
                                PacketError::WrongVersion => 1,
                                PacketError::NonFinite => 2,
                                PacketError::UnknownSpace => 3,
                            };
                            let count = r[i].fetch_add(1, Ordering::Relaxed) + 1;
                            eprintln!("pose datagram rejected: {e:?} (count {count})");
                        }
                    },
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(e) => eprintln!("pose receiver error: {e}"),
                }
            }
        });
        Ok(Self {
            latest,
            stop,
            thread: Some(thread),
            rejected,
            addr,
        })
    }
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
    pub fn take_latest(&self) -> Option<Packet> {
        self.latest.try_lock().ok()?.take()
    }
    pub fn rejection_counts(&self) -> [u64; 4] {
        self.rejected.each_ref().map(|x| x.load(Ordering::Relaxed))
    }
}
impl Drop for UdpPoseReceiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Deterministic 15-capsule dancer for camera-free operation.
pub fn dancer(t: f32, s: &Settings) -> Vec<Capsule> {
    let swing = (t * 3.0).sin();
    let fast = (t * 7.0).sin();
    let pts = [
        [0.0, 1.0, 0.0],
        [0.0, 1.5, 0.0],
        [0.0, 1.85, 0.0],
        [0.0, 2.05, 0.0],
        [-0.3, 1.52, 0.0],
        [-0.58, 1.28 + 0.28 * swing, 0.0],
        [-0.8, 1.05 + 0.65 * fast, 0.1],
        [0.3, 1.52, 0.0],
        [0.58, 1.28 - 0.28 * swing, 0.0],
        [0.8, 1.05 - 0.65 * fast, -0.1],
        [-0.2, 1.0, 0.0],
        [-0.25, 0.55 + 0.2 * swing, 0.1],
        [-0.28, 0.08, 0.1 + 0.25 * swing],
        [0.2, 1.0, 0.0],
        [0.25, 0.55 - 0.2 * swing, -0.1],
        [0.28, 0.08, -0.1 - 0.25 * swing],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (2, 4),
        (4, 5),
        (5, 6),
        (2, 7),
        (7, 8),
        (8, 9),
        (0, 10),
        (10, 11),
        (11, 12),
        (0, 13),
        (13, 14),
        (14, 15),
    ];
    let point = |time: f32, idx: usize| {
        let turn = 0.65 * (time * 0.55).sin();
        let (sn, cs) = turn.sin_cos();
        let crouch = 0.45 * (time * 1.2).sin().max(0.0);
        let jump = 0.35 * (time * 1.8).sin().max(0.0);
        let center = [
            s.initial_xz_m[0] + 0.5 * (time * 0.4).sin(),
            0.0,
            s.initial_xz_m[1] + 0.45 * (time * 0.37).cos(),
        ];
        let swing = (time * 3.0).sin();
        let fast = (time * 7.0).sin();
        let mut p = pts[idx];
        match idx {
            5 => p[1] = 1.28 + 0.28 * swing,
            6 => p[1] = 1.05 + 0.65 * fast,
            8 => p[1] = 1.28 - 0.28 * swing,
            9 => p[1] = 1.05 - 0.65 * fast,
            11 => p[1] = 0.55 + 0.2 * swing,
            12 => {
                p[2] = 0.1 + 0.25 * swing;
            }
            14 => p[1] = 0.55 - 0.2 * swing,
            15 => p[2] = -0.1 - 0.25 * swing,
            _ => {}
        }
        [
            center[0] + p[0] * cs - p[2] * sn,
            p[1] - crouch + jump,
            center[2] + p[0] * sn + p[2] * cs,
        ]
    };
    edges
        .iter()
        .map(|&(a, b)| {
            let pa = point(t, a);
            let pb = point(t, b);
            let fa = point(t + 1.0 / 600.0, a);
            let fb = point(t + 1.0 / 600.0, b);
            Capsule {
                a: pa,
                b: pb,
                va: std::array::from_fn(|k| (fa[k] - pa[k]) * 600.0),
                vb: std::array::from_fn(|k| (fb[k] - pb[k]) * 600.0),
                radius: if a == 3 || b == 3 {
                    0.2
                } else {
                    s.influence_radius_m
                },
            }
        })
        .collect()
}
