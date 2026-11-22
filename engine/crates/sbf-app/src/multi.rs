use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackingMode {
    #[default]
    Single,
    Multi,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackingSettings {
    pub mode: TrackingMode,
    pub max_people: u8,
    pub synthetic_count: u8,
    pub show_area: bool,
    /// Accepted calibration error in px; 5 is normal, higher only for quick tests.
    pub tolerance_px: f32,
}
impl Default for TrackingSettings {
    fn default() -> Self {
        Self {
            mode: TrackingMode::Single,
            max_people: 4,
            synthetic_count: 1,
            show_area: true,
            tolerance_px: 5.0,
        }
    }
}
impl TrackingSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=4).contains(&self.max_people) {
            return Err("Max people must be 1 to 4".into());
        }
        if !(1..=4).contains(&self.synthetic_count) {
            return Err("Synthetic dancers must be 1 to 4".into());
        }
        if !(self.tolerance_px.is_finite() && (1.0..=100.0).contains(&self.tolerance_px)) {
            return Err("Calibration tolerance must be 1 to 100 px".into());
        }
        Ok(())
    }
    pub fn args(&self) -> Result<Vec<String>, String> {
        self.validate()?;
        Ok(vec![
            "--people".into(),
            match self.mode {
                TrackingMode::Single => "single",
                TrackingMode::Multi => "multi",
            }
            .into(),
            "--max-people".into(),
            self.max_people.to_string(),
        ]
        .into_iter()
        .chain(
            (self.tolerance_px > 5.0)
                .then(|| {
                    [
                        "--tolerance-px".to_string(),
                        format!("{}", self.tolerance_px),
                    ]
                })
                .into_iter()
                .flatten(),
        )
        .collect())
    }
    pub fn needs_restart(&self, old: &Self, running: bool) -> bool {
        running
            && (self.mode != old.mode
                || self.max_people != old.max_people
                || self.tolerance_px != old.tolerance_px)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let settings: Self = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid {}: {e}", path.display()))?;
        settings.validate()?;
        Ok(settings)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, bytes).map_err(|e| format!("Write {}: {e}", temp.display()))?;
        fs::rename(&temp, path).map_err(|e| format!("Save {}: {e}", path.display()))
    }
}

pub fn tracking_status(tracked: usize, outside: u32) -> String {
    format!("{tracked} tracked, {outside} outside")
}

/// Convex hull of y=0 calibration marks, translated into volume coordinates.
pub fn floor_hull(bytes: &[u8], offset: [f32; 3], margin: f32) -> Result<Vec<[f32; 3]>, String> {
    if bytes.len() > 1_000_000 {
        return Err("Marks file is too large".into());
    }
    if !offset.iter().all(|x| x.is_finite()) || !margin.is_finite() || margin < 0.0 || margin > 2.0
    {
        return Err("Invalid area offset or margin".into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid marks: {e}"))?;
    let marks = value
        .get("marks")
        .and_then(|v| v.as_array())
        .ok_or("Marks file has no marks")?;
    let mut points = Vec::new();
    for mark in marks {
        let xyz = ["x", "y", "z"].map(|k| mark.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN));
        if !xyz
            .iter()
            .all(|x| x.is_finite() && x.abs() <= f32::MAX as f64)
        {
            return Err("Invalid floor mark".into());
        }
        if xyz[1].abs() < 0.0001 {
            points.push([xyz[0] as f32, xyz[2] as f32]);
        }
    }
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return Err("Area needs at least three floor marks".into());
    }
    let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut lower = Vec::new();
    for &p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper = Vec::new();
    for &p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    let hull = lower;
    if hull.len() < 3 {
        return Err("Area needs at least three non-collinear floor marks".into());
    }
    let outward = |a: [f32; 2], b: [f32; 2]| {
        let edge = [b[0] - a[0], b[1] - a[1]];
        let len = (edge[0] * edge[0] + edge[1] * edge[1]).sqrt();
        [edge[1] / len, -edge[0] / len]
    };
    Ok((0..hull.len())
        .map(|i| {
            let p = hull[i];
            let before = outward(hull[(i + hull.len() - 1) % hull.len()], p);
            let after = outward(p, hull[(i + 1) % hull.len()]);
            let denominator = 1.0 + before[0] * after[0] + before[1] * after[1];
            let miter = if margin > 0.0 && denominator > 1e-6 {
                margin / denominator
            } else {
                0.0
            };
            [
                p[0] + offset[0] + (before[0] + after[0]) * miter,
                offset[1],
                p[1] + offset[2] + (before[1] + after[1]) * miter,
            ]
        })
        .collect())
}

pub fn person_color(id: u32) -> [f32; 4] {
    let hue = ((id.wrapping_mul(0x9e37_79b1) as f64) / (u32::MAX as f64 + 1.0)) as f32;
    let segment = hue * 6.0;
    let chroma = 0.70;
    let second = chroma * (1.0 - (segment % 2.0 - 1.0).abs());
    let (r, g, b) = match segment as u8 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    [r + 0.30, g + 0.30, b + 0.30, 1.0]
}

/// Where the taped area lands when it is put in the middle of the volume floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaFit {
    /// Room-to-volume offset (y always 0: the room floor stays the volume floor).
    pub offset: [f32; 3],
    /// Area width (x) and depth (z) in metres.
    pub size: [f32; 2],
    /// Whether the area fits inside the volume floor.
    pub fits: bool,
}
impl AreaFit {
    pub fn message(&self) -> String {
        let size = format!("{:.2} x {:.2} m", self.size[0], self.size[1]);
        if self.fits {
            format!("Volume centred on the taped area ({size})")
        } else {
            format!(
                "Volume centred on the taped area, but the area ({size}) is larger than the volume floor; enlarge the volume to cover it"
            )
        }
    }
}

/// The offset that centres the floor marks' area in the volume (x and z), from the marks file.
pub fn center_on_area(bytes: &[u8], volume_size_m: [f32; 3]) -> Result<AreaFit, String> {
    if !volume_size_m.iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err("Invalid volume size".into());
    }
    let hull = floor_hull(bytes, [0.0; 3], 0.0)?;
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in &hull {
        for (k, v) in [p[0], p[2]].into_iter().enumerate() {
            lo[k] = lo[k].min(v);
            hi[k] = hi[k].max(v);
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    let offset = [
        volume_size_m[0] / 2.0 - (lo[0] + hi[0]) / 2.0,
        0.0,
        volume_size_m[2] / 2.0 - (lo[1] + hi[1]) / 2.0,
    ];
    let fits = size[0] <= volume_size_m[0] + 1e-4 && size[1] <= volume_size_m[2] + 1e-4;
    Ok(AreaFit { offset, size, fits })
}
