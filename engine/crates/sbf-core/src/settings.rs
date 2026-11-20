use serde::{Deserialize, Serialize};

pub const FIXED_DT: f32 = 1.0 / 60.0;
pub const MAX_DOTS: usize = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlacementMode {
    Free,
    Locked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimMode {
    Bounce,
    Persist,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub volume_size_m: [f32; 3],
    pub spacing_m: f32,
    pub initial_xz_m: [f32; 2],
    #[serde(default)]
    pub room_to_volume_m: Option<[f32; 3]>,
    #[serde(default)]
    pub center_set_at_utc: Option<String>,
    pub placement: PlacementMode,
    pub mode: SimMode,
    pub sensitivity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub restitution: f32,
    pub influence_radius_m: f32,
    pub pose_listen_addr: String,
    pub keyframe_interval_steps: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            volume_size_m: [6.0; 3],
            spacing_m: 0.10,
            initial_xz_m: [3.0; 2],
            room_to_volume_m: None,
            center_set_at_utc: None,
            placement: PlacementMode::Free,
            mode: SimMode::Bounce,
            sensitivity: 18.0,
            stiffness: 12.0,
            damping: 5.0,
            restitution: 0.65,
            influence_radius_m: 0.16,
            pose_listen_addr: "127.0.0.1:9600".into(),
            keyframe_interval_steps: 60,
        }
    }
}
impl Settings {
    /// Validate all user settings and return the lattice dot count.
    pub fn validate(&self) -> Result<usize, String> {
        if self.version != 1 {
            return Err("unsupported settings version".into());
        }
        if self
            .volume_size_m
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.0)
        {
            return Err("volume dimensions must be finite and positive".into());
        }
        if !self.spacing_m.is_finite() || self.spacing_m <= 0.0 {
            return Err("spacing must be finite and positive".into());
        }
        if self.initial_xz_m.iter().any(|v| !v.is_finite())
            || !(0.0..=self.volume_size_m[0]).contains(&self.initial_xz_m[0])
            || !(0.0..=self.volume_size_m[2]).contains(&self.initial_xz_m[1])
        {
            return Err("initial position outside volume".into());
        }
        if self
            .room_to_volume_m
            .is_some_and(|offset| !offset.iter().all(|v| v.is_finite()) || offset[1].abs() > 1e-6)
        {
            return Err("room-to-volume offset must be finite with zero vertical component".into());
        }
        for (name, value) in [
            ("sensitivity", self.sensitivity),
            ("stiffness", self.stiffness),
            ("damping", self.damping),
            ("influence radius", self.influence_radius_m),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{name} must be finite and non-negative"));
            }
        }
        if !self.restitution.is_finite() || !(0.0..=1.0).contains(&self.restitution) {
            return Err("restitution must be finite and in [0,1]".into());
        }
        if self.keyframe_interval_steps == 0 {
            return Err("keyframe interval must be positive".into());
        }
        if self
            .pose_listen_addr
            .parse::<std::net::SocketAddr>()
            .is_err()
        {
            return Err("invalid pose listen address".into());
        }
        let mut count = 1usize;
        for &v in &self.volume_size_m {
            let n = ((f64::from(v) / f64::from(self.spacing_m)) + 1e-5).floor() + 1.0;
            if !n.is_finite() || n > MAX_DOTS as f64 {
                return Err(format!("dot count exceeds cap of {MAX_DOTS}"));
            }
            count = count.checked_mul(n as usize).ok_or("dot count overflow")?;
            if count > MAX_DOTS {
                return Err(format!("dot count exceeds cap of {MAX_DOTS}"));
            }
        }
        Ok(count)
    }
    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        s.validate()?;
        Ok(s)
    }
}
