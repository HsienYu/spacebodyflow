use crate::lattice::{Capsule, Lattice};
use crate::pose::{
    Joint, Packet, Person, PoseTracker, Space, UdpPoseReceiver, synthetic_people, validate_packet,
};
use crate::settings::{PlacementMode, Settings, SimMode};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

const MAGIC: [u8; 4] = *b"SBFT";
const VERSION: u32 = 3;
const MAX_BODY: u64 = 8_000_000_000;
/// Exact sparse keyframes omit only dots with position exactly at rest and zero velocity.
pub const KEYFRAME_EPSILON: f32 = 0.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepRecord {
    pub step_index: usize,
    pub pose: Option<Packet>,
    pub influencers: Vec<Capsule>,
    pub mode: SimMode,
    pub sensitivity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub restitution: f32,
    pub dancer_position: Option<[f32; 3]>,
    pub dancer_positions: Vec<(u32, [f32; 3])>,
    pub colored_influencers: Vec<(u32, Capsule)>,
}
impl StepRecord {
    fn settings_for_step(&self, base: &Settings) -> Settings {
        let mut s = base.clone();
        s.mode = self.mode;
        s.sensitivity = self.sensitivity;
        s.stiffness = self.stiffness;
        s.damping = self.damping;
        s.restitution = self.restitution;
        s
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DotState {
    pub index: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keyframe {
    pub step_index: usize,
    pub full: bool,
    pub dots: Vec<DotState>,
}
#[derive(Deserialize)]
struct LegacySettings {
    version: u32,
    volume_size_m: [f32; 3],
    spacing_m: f32,
    initial_xz_m: [f32; 2],
    placement: PlacementMode,
    mode: SimMode,
    sensitivity: f32,
    stiffness: f32,
    damping: f32,
    restitution: f32,
    influence_radius_m: f32,
    pose_listen_addr: String,
    keyframe_interval_steps: u32,
}
#[derive(Deserialize)]
struct LegacyTake {
    settings: LegacySettings,
    steps: Vec<LegacyStepRecord>,
    keyframes: Vec<Keyframe>,
}
#[derive(Deserialize)]
struct LegacyTakeV2 {
    settings: Settings,
    steps: Vec<LegacyStepRecord>,
    keyframes: Vec<Keyframe>,
}
#[derive(Deserialize)]
struct LegacyPacket {
    v: u32,
    source: String,
    frame: u64,
    t_capture_ns: u64,
    t_send_ns: u64,
    space: Space,
    joints: Vec<Joint>,
}
#[derive(Deserialize)]
struct LegacyStepRecord {
    step_index: usize,
    pose: Option<LegacyPacket>,
    influencers: Vec<Capsule>,
    mode: SimMode,
    sensitivity: f32,
    stiffness: f32,
    damping: f32,
    restitution: f32,
    dancer_position: Option<[f32; 3]>,
}
impl From<LegacyStepRecord> for StepRecord {
    fn from(old: LegacyStepRecord) -> Self {
        let pose = old.pose.map(|p| Packet {
            v: p.v,
            source: p.source,
            frame: p.frame,
            t_capture_ns: p.t_capture_ns,
            t_send_ns: p.t_send_ns,
            space: p.space,
            joints: p.joints.clone(),
            mode: None,
            detected: 1,
            outside: 0,
            people: vec![Person {
                id: 0,
                joints: p.joints,
            }],
        });
        let dancer_positions = old
            .dancer_position
            .map(|p| vec![(0, p)])
            .unwrap_or_default();
        let colored_influencers = old.influencers.iter().cloned().map(|c| (0, c)).collect();
        Self {
            step_index: old.step_index,
            pose,
            influencers: old.influencers,
            mode: old.mode,
            sensitivity: old.sensitivity,
            stiffness: old.stiffness,
            damping: old.damping,
            restitution: old.restitution,
            dancer_position: old.dancer_position,
            dancer_positions,
            colored_influencers,
        }
    }
}
impl From<LegacyTake> for Take {
    fn from(old: LegacyTake) -> Self {
        let s = old.settings;
        Self {
            settings: Settings {
                version: s.version,
                volume_size_m: s.volume_size_m,
                spacing_m: s.spacing_m,
                initial_xz_m: s.initial_xz_m,
                room_to_volume_m: None,
                center_set_at_utc: None,
                placement: s.placement,
                mode: s.mode,
                sensitivity: s.sensitivity,
                stiffness: s.stiffness,
                damping: s.damping,
                restitution: s.restitution,
                influence_radius_m: s.influence_radius_m,
                pose_listen_addr: s.pose_listen_addr,
                keyframe_interval_steps: s.keyframe_interval_steps,
            },
            steps: old.steps.into_iter().map(Into::into).collect(),
            keyframes: old.keyframes,
        }
    }
}
impl Keyframe {
    fn capture(step_index: usize, full: bool, l: &Lattice) -> Self {
        let dots = l
            .rest()
            .iter()
            .zip(l.positions())
            .zip(l.velocities())
            .enumerate()
            .filter_map(|(i, ((r, p), v))| {
                if full || *p != *r || *v != [0.0; 3] {
                    Some(DotState {
                        index: i as u32,
                        position: *p,
                        velocity: *v,
                    })
                } else {
                    None
                }
            })
            .collect();
        Self {
            step_index,
            full,
            dots,
        }
    }
    fn restore(&self, l: &mut Lattice) -> Result<(), String> {
        let mut prior = None;
        for d in &self.dots {
            let i = d.index as usize;
            if i >= l.rest().len() || prior.is_some_and(|p| i <= p) {
                return Err("invalid keyframe dot index".into());
            }
            if !d
                .position
                .iter()
                .chain(d.velocity.iter())
                .all(|x| x.is_finite())
            {
                return Err("non-finite keyframe".into());
            }
            l.restore(i, d.position, d.velocity);
            prior = Some(i);
        }
        if self.full && self.dots.len() != l.rest().len() {
            return Err("full keyframe dot count mismatch".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Take {
    pub settings: Settings,
    pub steps: Vec<StepRecord>,
    pub keyframes: Vec<Keyframe>,
}
impl Take {
    pub fn duration_seconds(&self) -> f64 {
        self.steps.len() as f64 / 60.0
    }
    /// Write a versioned, CRC checked compressed binary Take.
    pub fn save(&self, mut writer: impl Write) -> Result<(), String> {
        self.validate()?;
        let body = bincode::serialize(self).map_err(|e| e.to_string())?;
        if body.len() as u64 > MAX_BODY {
            return Err("take too large".into());
        }
        let crc = crc32fast::hash(&body);
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&body).map_err(|e| e.to_string())?;
        let compressed = encoder.finish().map_err(|e| e.to_string())?;
        writer.write_all(&MAGIC).map_err(|e| e.to_string())?;
        for x in [
            VERSION as u64,
            self.settings.validate()? as u64,
            self.steps.len() as u64,
            self.keyframes.len() as u64,
            body.len() as u64,
            compressed.len() as u64,
        ] {
            writer
                .write_all(&x.to_le_bytes())
                .map_err(|e| e.to_string())?;
        }
        writer
            .write_all(&crc.to_le_bytes())
            .map_err(|e| e.to_string())?;
        writer.write_all(&compressed).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn load(mut reader: impl Read) -> Result<Self, String> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() < 56 {
            return Err("truncated take header".into());
        }
        if bytes[..4] != MAGIC {
            return Err("wrong take magic".into());
        }
        let number = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let version = number(4);
        if version != 1 && version != 2 && version != VERSION as u64 {
            return Err("unsupported take version".into());
        }
        let dots = number(12);
        let steps = number(20);
        let keyframes = number(28);
        let body_len = number(36);
        let zipped_len = number(44);
        let crc = u32::from_le_bytes(bytes[52..56].try_into().unwrap());
        if body_len > MAX_BODY
            || zipped_len > MAX_BODY
            || steps > 36_000_000
            || keyframes > 36_000_001
        {
            return Err("inconsistent take counts".into());
        }
        if zipped_len as usize != bytes.len() - 56 {
            return Err("truncated or trailing take data".into());
        }
        let mut body = Vec::new();
        GzDecoder::new(&bytes[56..])
            .take(MAX_BODY + 1)
            .read_to_end(&mut body)
            .map_err(|e| format!("corrupt take body: {e}"))?;
        if body.len() as u64 != body_len {
            return Err("take body length mismatch".into());
        }
        if crc32fast::hash(&body) != crc {
            return Err("take checksum mismatch".into());
        }
        use bincode::Options;
        let take: Self = if version == 1 {
            let old: LegacyTake = bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(MAX_BODY)
                .reject_trailing_bytes()
                .deserialize(&body)
                .map_err(|e| format!("invalid take body: {e}"))?;
            old.into()
        } else if version == 2 {
            let old: LegacyTakeV2 = bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(MAX_BODY)
                .reject_trailing_bytes()
                .deserialize(&body)
                .map_err(|e| format!("invalid take body: {e}"))?;
            Take {
                settings: old.settings,
                steps: old.steps.into_iter().map(Into::into).collect(),
                keyframes: old.keyframes,
            }
        } else {
            bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(MAX_BODY)
                .reject_trailing_bytes()
                .deserialize(&body)
                .map_err(|e| format!("invalid take body: {e}"))?
        };
        if take.settings.validate()? as u64 != dots
            || take.steps.len() as u64 != steps
            || take.keyframes.len() as u64 != keyframes
        {
            return Err("inconsistent take counts".into());
        }
        take.validate()?;
        Ok(take)
    }
    fn validate(&self) -> Result<(), String> {
        let dots = self.settings.validate()?;
        if self
            .keyframes
            .first()
            .is_none_or(|k| k.step_index != 0 || !k.full || k.dots.len() != dots)
        {
            return Err("missing full initial keyframe".into());
        }
        let mut last = None;
        for k in &self.keyframes {
            if k.step_index > self.steps.len() || last.is_some_and(|p| k.step_index <= p) {
                return Err("invalid keyframe step index".into());
            }
            if k.dots.len() > dots {
                return Err("inconsistent keyframe dot count".into());
            }
            let mut prev = None;
            for d in &k.dots {
                if d.index as usize >= dots || prev.is_some_and(|p| d.index <= p) {
                    return Err("invalid keyframe dot index".into());
                }
                prev = Some(d.index);
            }
            last = Some(k.step_index);
        }
        for (i, step) in self.steps.iter().enumerate() {
            if step.step_index != i {
                return Err("inconsistent pose step index".into());
            }
            if let Some(pose) = &step.pose {
                validate_packet(pose).map_err(|e| format!("invalid recorded pose: {e:?}"))?;
            }
            if step.influencers.len() > 128
                || step.influencers.iter().any(|c| {
                    !c.a.iter()
                        .chain(c.b.iter())
                        .chain(c.va.iter())
                        .chain(c.vb.iter())
                        .chain([&c.radius])
                        .all(|v| v.is_finite())
                        || c.radius < 0.0
                })
            {
                return Err("invalid influencer".into());
            }
            if step.colored_influencers.len() > 128
                || step.colored_influencers.iter().any(|(_, c)| {
                    !c.a.iter()
                        .chain(c.b.iter())
                        .chain(c.va.iter())
                        .chain(c.vb.iter())
                        .chain([&c.radius])
                        .all(|v| v.is_finite())
                        || c.radius < 0.0
                })
                || step.dancer_positions.len() > 8
                || step
                    .dancer_positions
                    .iter()
                    .any(|(_, p)| !p.iter().all(|v| v.is_finite()))
            {
                return Err("invalid per-person state".into());
            }
        }
        Ok(())
    }
}

/// Live engine with optional recording. `step_*` always advances one fixed step.
pub struct Engine {
    settings: Settings,
    lattice: Lattice,
    tracker: PoseTracker,
    influencers: Vec<Capsule>,
    step_index: usize,
    recording: Option<Take>,
    dancer_position: Option<[f32; 3]>,
    dancer_positions: Vec<(u32, [f32; 3])>,
    colored_influencers: Vec<(u32, Capsule)>,
    last_pose_step: Option<usize>,
    last_space: Option<Space>,
    last_people_count: usize,
}
impl Engine {
    pub fn new(settings: Settings) -> Result<Self, String> {
        let lattice = Lattice::new(&settings)?;
        Ok(Self {
            settings,
            lattice,
            tracker: PoseTracker::new(),
            influencers: Vec::new(),
            step_index: 0,
            recording: None,
            dancer_position: None,
            dancer_positions: Vec::new(),
            colored_influencers: Vec::new(),
            last_pose_step: None,
            last_space: None,
            last_people_count: 0,
        })
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn lattice(&self) -> &Lattice {
        &self.lattice
    }
    pub fn influencers(&self) -> &[Capsule] {
        &self.influencers
    }
    pub fn dancer_position(&self) -> Option<[f32; 3]> {
        self.dancer_position
    }
    pub fn dancer_positions(&self) -> &[(u32, [f32; 3])] {
        &self.dancer_positions
    }
    pub fn colored_influencers(&self) -> &[(u32, Capsule)] {
        &self.colored_influencers
    }
    pub fn room_to_volume(&self) -> Option<[f32; 3]> {
        self.tracker.room_to_volume()
    }
    pub fn step_index(&self) -> usize {
        self.step_index
    }
    pub fn align(&mut self, p: &Packet) -> Result<(), String> {
        self.tracker.align(p, &self.settings)
    }
    pub fn set_settings(&mut self, s: Settings) -> Result<(), String> {
        s.validate()?;
        if self.last_space == Some(Space::Camera) && s.placement == PlacementMode::Free {
            return Err("camera space requires Locked placement".into());
        }
        if self.last_people_count > 1 && s.placement == PlacementMode::Locked {
            return Err("Locked placement requires exactly one person".into());
        }
        let grid = s.volume_size_m != self.settings.volume_size_m
            || s.spacing_m != self.settings.spacing_m;
        if grid && self.recording.is_some() {
            return Err("volume or spacing cannot change while recording".into());
        }
        let placement_changed = s.initial_xz_m != self.settings.initial_xz_m
            || s.placement != self.settings.placement
            || s.room_to_volume_m != self.settings.room_to_volume_m;
        if grid {
            self.lattice = Lattice::new(&s)?;
            self.step_index = 0;
            self.tracker = PoseTracker::new();
            self.influencers.clear();
            self.dancer_position = None;
            self.dancer_positions.clear();
            self.colored_influencers.clear();
            self.last_space = None;
            self.last_people_count = 0;
            self.last_pose_step = None;
        } else if placement_changed {
            self.tracker = PoseTracker::new();
            self.influencers.clear();
            self.dancer_position = None;
            self.dancer_positions.clear();
            self.colored_influencers.clear();
            self.last_pose_step = None;
        }
        self.settings = s;
        Ok(())
    }
    pub fn start_recording(&mut self) -> Result<(), String> {
        if self.recording.is_some() {
            return Err("already recording".into());
        }
        self.reset_dots()?;
        self.recording = Some(Take {
            settings: self.settings.clone(),
            steps: Vec::new(),
            keyframes: vec![Keyframe::capture(0, true, &self.lattice)],
        });
        Ok(())
    }
    /// Clear dot motion without changing settings, placement, or the pose tracker.
    pub fn reset_dots(&mut self) -> Result<(), String> {
        if self.recording.is_some() {
            return Err("Stop recording before resetting dots".into());
        }
        self.lattice = Lattice::new(&self.settings)?;
        self.influencers.clear();
        self.colored_influencers.clear();
        self.last_pose_step = None;
        Ok(())
    }
    pub fn stop_recording(&mut self) -> Result<Take, String> {
        self.recording.take().ok_or("not recording".into())
    }
    pub fn step_with_pose(&mut self, pose: Option<Packet>) -> Result<(), String> {
        if let Some(p) = pose.as_ref() {
            self.tracker.ingest(p.clone(), &self.settings)?;
            self.last_space = Some(p.space);
            self.influencers = self.tracker.capsules().to_vec();
            self.dancer_position = self.tracker.dancer_position();
            self.dancer_positions = self.tracker.dancer_positions().to_vec();
            self.colored_influencers = self.tracker.colored_capsules().to_vec();
            self.last_people_count = p.effective_people().len();
            self.last_pose_step = Some(self.step_index);
        } else if self
            .last_pose_step
            .is_some_and(|n| self.step_index.saturating_sub(n) > 15)
        {
            self.influencers.clear();
            self.colored_influencers.clear();
            self.dancer_positions.clear();
            self.dancer_position = None;
            self.last_people_count = 0;
        }
        self.advance(pose);
        Ok(())
    }
    pub fn step_from_receiver(&mut self, receiver: &UdpPoseReceiver) -> Result<(), String> {
        self.step_with_pose(receiver.take_latest())
    }
    pub fn step_synthetic(&mut self, t: f32) {
        self.step_synthetic_count(t, 1)
            .expect("one synthetic dancer is valid");
    }
    pub fn step_synthetic_count(&mut self, t: f32, count: u8) -> Result<(), String> {
        let (colored, positions) = synthetic_people(t, &self.settings, count)?;
        self.influencers = colored.iter().map(|(_, c)| c.clone()).collect();
        self.colored_influencers = colored;
        self.dancer_position = positions.first().map(|(_, p)| *p);
        self.dancer_positions = positions;
        self.last_people_count = count as usize;
        self.last_space = None;
        self.advance(None);
        Ok(())
    }
    fn advance(&mut self, pose: Option<Packet>) {
        self.lattice.step(&self.influencers, &self.settings, true);
        self.step_index += 1;
        if let Some(t) = &mut self.recording {
            t.steps.push(StepRecord {
                step_index: t.steps.len(),
                pose,
                influencers: self.influencers.clone(),
                mode: self.settings.mode,
                sensitivity: self.settings.sensitivity,
                stiffness: self.settings.stiffness,
                damping: self.settings.damping,
                restitution: self.settings.restitution,
                dancer_position: self.dancer_position,
                dancer_positions: self.dancer_positions.clone(),
                colored_influencers: self.colored_influencers.clone(),
            });
            if t.steps.len() % self.settings.keyframe_interval_steps as usize == 0 {
                t.keyframes
                    .push(Keyframe::capture(t.steps.len(), false, &self.lattice));
            }
        }
    }
}

/// Frame-accurate transport over a recorded Take.
pub struct Timeline {
    take: Take,
    lattice: Lattice,
    step_index: usize,
    speed: f64,
    playing: bool,
    phase: f64,
}
impl Timeline {
    pub fn new(take: Take) -> Result<Self, String> {
        take.validate()?;
        let mut lattice = Lattice::new(&take.settings)?;
        take.keyframes[0].restore(&mut lattice)?;
        Ok(Self {
            take,
            lattice,
            step_index: 0,
            speed: 1.0,
            playing: false,
            phase: 0.0,
        })
    }
    pub fn take(&self) -> &Take {
        &self.take
    }
    pub fn lattice(&self) -> &Lattice {
        &self.lattice
    }
    pub fn step_index(&self) -> usize {
        self.step_index
    }
    pub fn duration_seconds(&self) -> f64 {
        self.take.duration_seconds()
    }
    pub fn influencers(&self) -> &[Capsule] {
        if self.step_index == 0 {
            &[]
        } else {
            &self.take.steps[self.step_index - 1].influencers
        }
    }
    pub fn dancer_position(&self) -> Option<[f32; 3]> {
        if self.step_index == 0 {
            None
        } else {
            self.take.steps[self.step_index - 1].dancer_position
        }
    }
    pub fn dancer_positions(&self) -> &[(u32, [f32; 3])] {
        if self.step_index == 0 {
            &[]
        } else {
            &self.take.steps[self.step_index - 1].dancer_positions
        }
    }
    pub fn colored_influencers(&self) -> &[(u32, Capsule)] {
        if self.step_index == 0 {
            &[]
        } else {
            &self.take.steps[self.step_index - 1].colored_influencers
        }
    }
    pub fn seek_step(&mut self, index: usize) -> Result<(), String> {
        if index > self.take.steps.len() {
            return Err("seek beyond take".into());
        }
        let k = self
            .take
            .keyframes
            .iter()
            .rev()
            .find(|k| k.step_index <= index)
            .ok_or("missing keyframe")?;
        let mut lattice = Lattice::new(&self.take.settings)?;
        k.restore(&mut lattice)?;
        for step in &self.take.steps[k.step_index..index] {
            lattice.step(
                &step.influencers,
                &step.settings_for_step(&self.take.settings),
                true,
            );
        }
        self.lattice = lattice;
        self.step_index = index;
        self.phase = 0.0;
        Ok(())
    }
    pub fn seek_seconds(&mut self, seconds: f64) -> Result<(), String> {
        if !seconds.is_finite() {
            return Err("non-finite seek time".into());
        }
        let index = (seconds.clamp(0.0, self.duration_seconds()) * 60.0).round() as usize;
        self.seek_step(index.min(self.take.steps.len()))
    }
    pub fn jog(&mut self, steps: i64) -> Result<(), String> {
        let target = (self.step_index as i64)
            .saturating_add(steps)
            .clamp(0, self.take.steps.len() as i64);
        self.seek_step(target as usize)
    }
    pub fn set_speed(&mut self, speed: f64) -> Result<(), String> {
        if !speed.is_finite() || !(-8.0..=8.0).contains(&speed) {
            return Err("shuttle speed must be in [-8,8]".into());
        }
        self.speed = speed;
        Ok(())
    }
    pub fn play(&mut self) {
        self.playing = true
    }
    pub fn pause(&mut self) {
        self.playing = false
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn advance(&mut self, real_seconds: f64) -> Result<(), String> {
        if !real_seconds.is_finite() || real_seconds < 0.0 {
            return Err("invalid elapsed time".into());
        }
        if !self.playing {
            return Ok(());
        }
        let delta = self.phase + real_seconds * self.speed * 60.0;
        let whole = delta.trunc() as i64;
        let phase = delta.fract();
        if whole != 0 {
            let target = (self.step_index as i64)
                .saturating_add(whole)
                .clamp(0, self.take.steps.len() as i64) as usize;
            if target > self.step_index {
                for step in &self.take.steps[self.step_index..target] {
                    self.lattice.step(
                        &step.influencers,
                        &step.settings_for_step(&self.take.settings),
                        true,
                    );
                }
                self.step_index = target;
            } else if target < self.step_index {
                self.seek_step(target)?;
            }
        }
        self.phase = phase;
        if (self.step_index == 0 && self.speed < 0.0)
            || (self.step_index == self.take.steps.len() && self.speed > 0.0)
        {
            self.playing = false;
            self.phase = 0.0;
        }
        Ok(())
    }
}
