use sbf_core::{
    Engine, Take, Timeline,
    lattice::Lattice,
    pose::Space,
    settings::{PlacementMode, Settings},
};
use sbf_export::{CubeOptions, ExportCounts, Selection, Snapshot, SurfaceOptions, SurfaceStyle};
use std::{
    fs::{self, OpenOptions},
    io::Cursor,
    path::{Path, PathBuf},
};

pub struct AppState {
    pub engine: Engine,
    pub timeline: Option<Timeline>,
    pub recording: bool,
    pub message: String,
}
impl AppState {
    pub fn new(settings: Settings) -> Result<Self, String> {
        Ok(Self {
            engine: Engine::new(settings)?,
            timeline: None,
            recording: false,
            message: String::new(),
        })
    }
    pub fn apply_settings(&mut self, settings: Settings) -> Result<usize, String> {
        let count = settings.validate()?;
        self.engine.set_settings(settings)?;
        Ok(count)
    }
    pub fn free_allowed(&self, space: Option<Space>) -> Result<(), String> {
        if space == Some(Space::Camera) {
            Err("camera space requires Locked placement".into())
        } else {
            Ok(())
        }
    }
    pub fn set_placement(
        &mut self,
        placement: PlacementMode,
        space: Option<Space>,
    ) -> Result<(), String> {
        if placement == PlacementMode::Free {
            self.free_allowed(space)?;
        }
        let mut s = self.engine.settings().clone();
        s.placement = placement;
        self.apply_settings(s)?;
        Ok(())
    }
    pub fn open_take_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        let take = Take::load(Cursor::new(bytes))?;
        let timeline = Timeline::new(take)?;
        self.timeline = Some(timeline);
        Ok(())
    }
    pub fn snapshot(&self) -> Snapshot {
        if let Some(t) = &self.timeline {
            snapshot_from_lattice(t.lattice(), &t.take().settings)
        } else {
            snapshot_from_lattice(self.engine.lattice(), self.engine.settings())
        }
    }
}
pub fn snapshot_from_lattice(l: &Lattice, s: &Settings) -> Snapshot {
    Snapshot {
        volume_size_m: s.volume_size_m,
        spacing_m: s.spacing_m,
        rest: l.rest().to_vec(),
        position: l.positions().to_vec(),
        velocity: l.velocities().to_vec(),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Ply,
    Glb,
    StlCubes,
    StlSurface,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ply => "ply",
            Self::Glb => "glb",
            Self::StlCubes => "stl-cubes",
            Self::StlSurface => "stl-surface",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Ply => "ply",
            Self::Glb => "glb",
            _ => "stl",
        }
    }
}
#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub format: Format,
    pub displaced_only: bool,
    pub threshold_m: Option<f32>,
    pub cube_edge_m: Option<f32>,
    pub surface_radius_m: Option<f32>,
    pub iso_level: f32,
    pub blocky: bool,
}
impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: Format::Ply,
            displaced_only: true,
            threshold_m: None,
            cube_edge_m: None,
            surface_radius_m: None,
            iso_level: 0.0,
            blocky: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct UiExportValues {
    pub threshold_m: f32,
    pub cube_edge_m: f32,
    pub surface_radius_m: f32,
}
impl ExportOptions {
    pub fn ui_defaults(spacing_m: f32) -> (Self, UiExportValues) {
        let options = Self::default();
        let shown = options.ui_values(spacing_m);
        (options, shown)
    }
    pub fn ui_values(&self, spacing_m: f32) -> UiExportValues {
        UiExportValues {
            threshold_m: self.threshold_m.unwrap_or(spacing_m * 0.1),
            cube_edge_m: self.cube_edge_m.unwrap_or(spacing_m * 0.25),
            surface_radius_m: self.surface_radius_m.unwrap_or(spacing_m * 1.5),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.threshold_m.is_some_and(|v| !v.is_finite() || v < 0.0) {
            return Err("threshold must be finite and nonnegative".into());
        }
        if self.cube_edge_m.is_some_and(|v| !v.is_finite() || v <= 0.0) {
            return Err("cube edge must be finite and positive".into());
        }
        if self
            .surface_radius_m
            .is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return Err("surface radius must be finite and positive".into());
        }
        if !self.iso_level.is_finite() || !(0.0..1.0).contains(&self.iso_level) {
            return Err("iso level must be in [0,1)".into());
        }
        Ok(())
    }
    pub fn selection(&self) -> Selection {
        if self.displaced_only {
            Selection::Displaced {
                threshold_m: self.threshold_m,
            }
        } else {
            Selection::All
        }
    }
}
pub fn default_export_path(dir: &Path, name: &str, seconds: f64, format: Format) -> PathBuf {
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    dir.join(format!(
        "{}-{:.3}-{}.{}",
        if safe.is_empty() { "live" } else { &safe },
        seconds,
        format.label(),
        format.extension()
    ))
}
pub fn export_to_path(
    s: &Snapshot,
    o: &ExportOptions,
    p: &Path,
) -> Result<(ExportCounts, u64), String> {
    o.validate()?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| format!("export destination {}: {e}", p.display()))?;
    let result = match o.format {
        Format::Ply => sbf_export::export_ply(s, o.selection(), &mut f),
        Format::Glb => sbf_export::export_glb(s, o.selection(), &mut f),
        Format::StlCubes => sbf_export::export_stl_cubes(
            s,
            o.selection(),
            CubeOptions {
                edge_m: o.cube_edge_m,
            },
            &mut f,
        ),
        Format::StlSurface => sbf_export::export_stl_surface(
            s,
            o.selection(),
            SurfaceOptions {
                radius_m: o.surface_radius_m,
                iso_level: o.iso_level,
                style: if o.blocky {
                    SurfaceStyle::Blocky
                } else {
                    SurfaceStyle::Smooth
                },
            },
            &mut f,
        ),
    };
    match result {
        Ok(counts) => {
            let size = f.metadata().map_err(|e| e.to_string())?.len();
            Ok((counts, size))
        }
        Err(e) => {
            drop(f);
            let _ = fs::remove_file(p);
            Err(e.to_string())
        }
    }
}
pub fn save_settings(path: &Path, s: &Settings) -> Result<(), String> {
    fs::write(path, s.to_json()?).map_err(|e| e.to_string())
}
pub fn load_settings(path: &Path) -> (Settings, Option<String>) {
    if !path.exists() {
        return (Settings::default(), None);
    }
    match fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|v| Settings::from_json(&v))
    {
        Ok(s) => (s, None),
        Err(e) => (
            Settings::default(),
            Some(format!("Settings load failed: {e}; using defaults")),
        ),
    }
}
pub const SPEEDS: [f64; 9] = [0.125, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
#[derive(Default)]
pub struct Shuttle {
    speed: f64,
}
impl Shuttle {
    pub fn speed(&self) -> f64 {
        self.speed
    }
    pub fn set_speed(&mut self, v: f64) -> Result<(), String> {
        if !v.is_finite() || !(-8.0..=8.0).contains(&v) {
            return Err("speed outside [-8,8]".into());
        }
        self.speed = v;
        Ok(())
    }
    pub fn key(&mut self, key: char) {
        match key.to_ascii_lowercase() {
            'k' => self.speed = 0.0,
            'j' | 'l' => {
                let sign = if key.eq_ignore_ascii_case(&'j') {
                    -1.0
                } else {
                    1.0
                };
                self.speed = if self.speed.signum() != sign || self.speed == 0.0 {
                    sign
                } else {
                    let i = SPEEDS
                        .iter()
                        .position(|v| *v > self.speed.abs())
                        .unwrap_or(SPEEDS.len() - 1);
                    sign * SPEEDS[i]
                };
            }
            _ => {}
        }
    }
    pub fn jog_target(&self, at: usize, steps: i64, len: usize) -> usize {
        (at as i64).saturating_add(steps).clamp(0, len as i64) as usize
    }
}

/// Limit simulation catch-up so UI work still receives a frame when a step is slow.
#[derive(Clone, Copy, Debug)]
pub struct StepBudget {
    pub steps: u32,
    pub remaining_seconds: f32,
    pub dropped_time: bool,
}
pub fn step_budget(accumulated_seconds: f32, elapsed_seconds: f32) -> StepBudget {
    use sbf_core::settings::FIXED_DT;
    let due = (accumulated_seconds.max(0.0) + elapsed_seconds.max(0.0)).min(1.0);
    let available = (due / FIXED_DT).floor() as u32;
    let steps = available.min(2);
    let remaining_seconds = if available > 2 {
        due % FIXED_DT
    } else {
        due - steps as f32 * FIXED_DT
    };
    StepBudget {
        steps,
        remaining_seconds,
        dropped_time: available > 2,
    }
}

pub fn input_space_label(space: Option<Space>) -> &'static str {
    match space {
        Some(Space::Room) => "room",
        Some(Space::Camera) => "camera",
        None => "no input",
    }
}
pub fn dancer_position_label(position: Option<[f32; 3]>) -> String {
    match position {
        Some([x, y, z]) => format!("x {x:.2} m, y {y:.2} m, z {z:.2} m"),
        None => "no dancer".into(),
    }
}
pub fn packet_age_label(age: Option<std::time::Duration>) -> String {
    match age {
        Some(age) => format!("{:.2} s", age.as_secs_f32()),
        None => "no packet".into(),
    }
}
