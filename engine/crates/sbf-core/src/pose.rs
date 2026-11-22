use crate::lattice::Capsule;
use crate::settings::{PlacementMode, Settings};
use serde::{
    Deserialize, Serialize,
    de::{Error as DeError, IgnoredAny, SeqAccess, Visitor},
};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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
pub struct Person {
    pub id: u32,
    pub joints: Vec<Joint>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackMode {
    Single,
    Multi,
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
    pub mode: Option<TrackMode>,
    pub detected: u32,
    pub outside: u32,
    pub people: Vec<Person>,
}
impl Packet {
    pub fn effective_people(&self) -> Vec<Person> {
        if self.v == 0 && self.people.is_empty() {
            vec![Person {
                id: 0,
                joints: self.joints.clone(),
            }]
        } else {
            self.people.clone()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketError {
    Malformed,
    WrongVersion,
    NonFinite,
    UnknownSpace,
    DuplicateId,
    TooManyPeople,
    TooLarge,
}
struct LimitedPeople;
impl<'de> Deserialize<'de> for LimitedPeople {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LimitedVisitor;
        impl<'de> Visitor<'de> for LimitedVisitor {
            type Value = LimitedPeople;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an array of at most eight people")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<LimitedPeople, A::Error> {
                let mut count = 0;
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    count += 1;
                    if count > 8 {
                        return Err(A::Error::custom("too many people"));
                    }
                }
                Ok(LimitedPeople)
            }
        }
        deserializer.deserialize_seq(LimitedVisitor)
    }
}
#[derive(Deserialize)]
struct Preflight {
    v: Option<u64>,
    space: Option<String>,
    #[serde(rename = "people")]
    _people: Option<LimitedPeople>,
}

/// Parse and validate one pose stream v0 or v1 UDP datagram.
pub fn parse_packet(data: &[u8]) -> Result<Packet, PacketError> {
    if data.len() > 65_507 {
        return Err(PacketError::TooLarge);
    }
    // IgnoredAny walks nested JSON without building a Value tree. The ninth person stops parsing.
    let pre: Preflight = serde_json::from_slice(data).map_err(|e| {
        if e.to_string().contains("too many people") {
            PacketError::TooManyPeople
        } else {
            PacketError::Malformed
        }
    })?;
    match pre.v {
        Some(0 | 1) => {}
        Some(_) => return Err(PacketError::WrongVersion),
        None => return Err(PacketError::Malformed),
    }
    match pre.space.as_deref() {
        Some("room" | "camera") => {}
        Some(_) => return Err(PacketError::UnknownSpace),
        None => return Err(PacketError::Malformed),
    }
    let version = pre.v.unwrap();
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|_| PacketError::Malformed)?;
    let lists: Vec<&Vec<serde_json::Value>> = if version == 0 {
        value
            .get("joints")
            .and_then(|v| v.as_array())
            .into_iter()
            .collect()
    } else {
        value
            .get("people")
            .and_then(|v| v.as_array())
            .into_iter()
            .flat_map(|people| {
                people
                    .iter()
                    .filter_map(|p| p.get("joints").and_then(|v| v.as_array()))
            })
            .collect()
    };
    for joints in lists {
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
    let p: Packet = if version == 0 {
        let old: WireV0 = serde_json::from_value(value).map_err(|_| PacketError::Malformed)?;
        Packet {
            v: 0,
            source: old.source,
            frame: old.frame,
            t_capture_ns: old.t_capture_ns,
            t_send_ns: old.t_send_ns,
            space: old.space,
            joints: old.joints.clone(),
            mode: None,
            detected: 1,
            outside: 0,
            people: vec![Person {
                id: 0,
                joints: old.joints,
            }],
        }
    } else {
        let new: WireV1 = serde_json::from_value(value).map_err(|_| PacketError::Malformed)?;
        Packet {
            v: 1,
            source: new.source,
            frame: new.frame,
            t_capture_ns: new.t_capture_ns,
            t_send_ns: new.t_send_ns,
            space: new.space,
            joints: Vec::new(),
            mode: Some(new.mode),
            detected: new.detected,
            outside: new.outside,
            people: new.people,
        }
    };
    validate_packet(&p)?;
    Ok(p)
}
pub(crate) fn validate_packet(p: &Packet) -> Result<(), PacketError> {
    if p.v > 1 {
        return Err(PacketError::WrongVersion);
    }
    if p.people.len() > 8 {
        return Err(PacketError::TooManyPeople);
    }
    if p.v == 0 && p.joints.len() > 64 {
        return Err(PacketError::Malformed);
    }
    let mut ids = HashSet::new();
    let people = p.effective_people();
    for person in &people {
        if !ids.insert(person.id) {
            return Err(PacketError::DuplicateId);
        }
        for j in &person.joints {
            if ![j.x, j.y, j.z, j.conf].iter().all(|v| v.is_finite()) {
                return Err(PacketError::NonFinite);
            }
            if j.name.len() > 64 || !(0.0..=1.0).contains(&j.conf) {
                return Err(PacketError::Malformed);
            }
        }
        if person.joints.len() > 64 {
            return Err(PacketError::Malformed);
        }
    }
    if p.source.len() > 64
        || (p.v == 0 && people.len() != 1)
        || (p.v == 1
            && (p.mode.is_none()
                || p.outside > p.detected
                || people.len() as u32 > p.detected
                || (p.mode == Some(TrackMode::Single) && people.len() > 1)))
    {
        return Err(PacketError::Malformed);
    }
    Ok(())
}
#[derive(Deserialize)]
struct WireV0 {
    source: String,
    frame: u64,
    t_capture_ns: u64,
    t_send_ns: u64,
    space: Space,
    joints: Vec<Joint>,
}
#[derive(Deserialize)]
struct WireV1 {
    source: String,
    frame: u64,
    t_capture_ns: u64,
    t_send_ns: u64,
    space: Space,
    mode: TrackMode,
    detected: u32,
    outside: u32,
    people: Vec<Person>,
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
fn joints(joints: &[Joint]) -> HashMap<String, [f32; 3]> {
    let mut map: HashMap<_, _> = joints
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
    previous: HashMap<u32, HashMap<String, [f32; 3]>>,
    previous_capture_ns: Option<u64>,
    previous_frame: Option<u64>,
    source: String,
    room_offset: Option<[f32; 3]>,
    locked_offset: Option<[f32; 3]>,
    capsules: Vec<Capsule>,
    colored_capsules: Vec<(u32, Capsule)>,
    dancer_pos: Option<[f32; 3]>,
    dancer_positions: Vec<(u32, [f32; 3])>,
}
impl PoseTracker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn capsules(&self) -> &[Capsule] {
        &self.capsules
    }
    pub fn colored_capsules(&self) -> &[(u32, Capsule)] {
        &self.colored_capsules
    }
    pub fn dancer_position(&self) -> Option<[f32; 3]> {
        self.dancer_pos
    }
    pub fn dancer_positions(&self) -> &[(u32, [f32; 3])] {
        &self.dancer_positions
    }
    pub fn tracked_state_count(&self) -> usize {
        self.previous.len()
    }
    pub fn room_to_volume(&self) -> Option<[f32; 3]> {
        self.room_offset
    }
    pub fn align(&mut self, p: &Packet, s: &Settings) -> Result<(), String> {
        let people = p.effective_people();
        if p.space != Space::Room {
            return Err("Align needs room-space pose".into());
        }
        if people.len() != 1 {
            return Err("Align needs exactly one person".into());
        }
        let pelvis = *joints(&people[0].joints)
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
        self.dancer_positions = vec![(people[0].id, self.dancer_pos.unwrap())];
        Ok(())
    }
    pub fn ingest(&mut self, p: Packet, s: &Settings) -> Result<(), String> {
        validate_packet(&p).map_err(|e| format!("invalid packet: {e:?}"))?;
        let people = p.effective_people();
        if p.space == Space::Camera && s.placement == PlacementMode::Free {
            return Err("camera space requires Locked placement".into());
        }
        if people.len() > 1 && s.placement == PlacementMode::Locked {
            return Err("Locked placement requires exactly one person".into());
        }
        // A sender that restarts (sensing Stop then Start) counts frames from 0 again while
        // its monotonic capture clock keeps going: that is a new stream, not a stale packet.
        let restarted = self
            .previous_frame
            .zip(self.previous_capture_ns)
            .is_some_and(|(f, t)| p.frame < f && p.t_capture_ns > t);
        if self.source != p.source || restarted {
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
        if self.room_offset.is_none() {
            self.room_offset = s.room_to_volume_m;
        }
        if p.space == Space::Room
            && s.placement == PlacementMode::Free
            && self.room_offset.is_none()
            && people.len() == 1
        {
            self.align(&p, s)?;
        }
        self.capsules.clear();
        self.colored_capsules.clear();
        self.dancer_positions.clear();
        let dt = self
            .previous_capture_ns
            .and_then(|last| p.t_capture_ns.checked_sub(last))
            .filter(|ns| *ns > 0 && *ns <= MAX_GAP_NS)
            .map(|ns| ns as f32 * 1e-9);
        let mut next = HashMap::new();
        for person in &people {
            let raw = joints(&person.joints);
            let pelvis = raw.get("pelvis").copied();
            let offset = match s.placement {
                PlacementMode::Free => {
                    let Some(offset) = self.room_offset else {
                        continue;
                    };
                    offset
                }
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
            let placed: HashMap<_, _> = raw
                .into_iter()
                .map(|(name, xyz)| {
                    (
                        name,
                        [xyz[0] + offset[0], xyz[1] + offset[1], xyz[2] + offset[2]],
                    )
                })
                .collect();
            let prev = self.previous.get(&person.id);
            let velocity = |name: &str, now: [f32; 3]| -> [f32; 3] {
                let Some(old) = prev.and_then(|m| m.get(name)) else {
                    return [0.0; 3];
                };
                let Some(dt) = dt else {
                    return [0.0; 3];
                };
                let mut v = std::array::from_fn(|k| (now[k] - old[k]) / dt);
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if speed > MAX_SPEED {
                    for x in &mut v {
                        *x *= MAX_SPEED / speed;
                    }
                }
                v
            };
            for &(a, b) in EDGES {
                if let (Some(&pa), Some(&pb)) = (placed.get(a), placed.get(b)) {
                    let c = Capsule {
                        a: pa,
                        b: pb,
                        va: velocity(a, pa),
                        vb: velocity(b, pb),
                        radius: s.influence_radius_m,
                    };
                    self.capsules.push(c.clone());
                    self.colored_capsules.push((person.id, c));
                }
            }
            if let Some(&pos) = placed.get("pelvis") {
                self.dancer_positions.push((person.id, pos));
            }
            next.insert(person.id, placed);
        }
        self.dancer_pos = self.dancer_positions.first().map(|(_, pos)| *pos);
        self.previous = next;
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
    rejected: [Arc<AtomicU64>; 7],
    addr: SocketAddr,
    /// When each source address last sent a valid packet.
    senders: Arc<Mutex<HashMap<SocketAddr, Instant>>>,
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
        let rejected = std::array::from_fn::<_, 7, _>(|_| Arc::new(AtomicU64::new(0)));
        let senders = Arc::new(Mutex::new(HashMap::new()));
        let (l, z, r, seen) = (
            latest.clone(),
            stop.clone(),
            rejected.clone(),
            senders.clone(),
        );
        let thread = thread::spawn(move || {
            let mut data = [0u8; 65536];
            while !z.load(Ordering::Relaxed) {
                match socket.recv_from(&mut data) {
                    Ok((n, from)) => match parse_packet(&data[..n]) {
                        Ok(p) => {
                            if let Ok(mut map) = seen.lock() {
                                let now = Instant::now();
                                map.retain(|_, t: &mut Instant| {
                                    now.duration_since(*t) < Duration::from_secs(60)
                                });
                                map.insert(from, now);
                            }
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
                                PacketError::DuplicateId => 4,
                                PacketError::TooManyPeople => 5,
                                PacketError::TooLarge => 6,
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
            senders,
        })
    }
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
    pub fn take_latest(&self) -> Option<Packet> {
        self.latest.try_lock().ok()?.take()
    }
    /// How many source addresses sent a valid packet within `within`: more than one means
    /// more than one sensing process is running (for example one left over after a crash).
    pub fn active_senders(&self, within: Duration) -> usize {
        self.senders
            .lock()
            .map(|m| m.values().filter(|t| t.elapsed() <= within).count())
            .unwrap_or(0)
    }
    pub fn rejection_counts(&self) -> [u64; 7] {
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

/// Deterministic camera-free tracks. Track 2 passes through and beyond the floor edge.
pub fn synthetic_people(
    t: f32,
    s: &Settings,
    count: u8,
) -> Result<(Vec<(u32, Capsule)>, Vec<(u32, [f32; 3])>), String> {
    if !(1..=4).contains(&count) {
        return Err("synthetic count must be 1 to 4".into());
    }
    let mut colored = Vec::with_capacity(count as usize * 15);
    let mut positions = Vec::with_capacity(count as usize);
    for id in 0..count {
        let base_t = t + id as f32 * 0.7;
        let (dx, dz, vx, vz) = match id {
            0 => (0.0, 0.0, 0.0, 0.0),
            1 => (1.2 * (t * 0.45).cos(), -0.5, -0.54 * (t * 0.45).sin(), 0.0),
            2 => (
                -1.2 * (t * 0.45).cos(),
                0.5 + s.volume_size_m[2] * 0.6 * (t * 0.32).sin(),
                0.54 * (t * 0.45).sin(),
                s.volume_size_m[2] * 0.192 * (t * 0.32).cos(),
            ),
            _ => (
                0.8 * (t * 0.36).sin(),
                1.2 * (t * 0.36).cos(),
                0.288 * (t * 0.36).cos(),
                -0.432 * (t * 0.36).sin(),
            ),
        };
        for mut c in dancer(base_t, s) {
            for p in [&mut c.a, &mut c.b] {
                p[0] += dx;
                p[2] += dz;
            }
            for v in [&mut c.va, &mut c.vb] {
                v[0] += vx;
                v[2] += vz;
            }
            colored.push((id as u32, c));
        }
        positions.push((
            id as u32,
            [
                s.initial_xz_m[0] + 0.5 * (base_t * 0.4).sin() + dx,
                1.0,
                s.initial_xz_m[1] + 0.45 * (base_t * 0.37).cos() + dz,
            ],
        ));
    }
    Ok((colored, positions))
}
