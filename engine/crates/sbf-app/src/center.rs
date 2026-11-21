use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CenterPhase {
    Idle,
    Countdown,
    Sampling,
    Success,
    Error,
}

pub struct CenterSampler {
    countdown: Duration,
    started: Option<Duration>,
    phase: CenterPhase,
    samples: Vec<[f32; 2]>,
    mean: Option<[f32; 2]>,
    message: String,
}
impl CenterSampler {
    pub fn new(seconds: u8) -> Result<Self, String> {
        if seconds > 10 {
            return Err("center countdown must be 0 to 10 seconds".into());
        }
        Ok(Self {
            countdown: Duration::from_secs(seconds as u64),
            started: None,
            phase: CenterPhase::Idle,
            samples: Vec::new(),
            mean: None,
            message: String::new(),
        })
    }
    pub fn phase(&self) -> CenterPhase {
        self.phase
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn mean(&self) -> Option<[f32; 2]> {
        self.mean
    }
    pub fn remaining(&self, now: Duration) -> Duration {
        self.started
            .map(|start| (start + self.countdown).saturating_sub(now))
            .unwrap_or_default()
    }
    pub fn start(&mut self, now: Duration) {
        self.started = Some(now);
        self.samples.clear();
        self.mean = None;
        self.message.clear();
        self.phase = if self.countdown.is_zero() {
            CenterPhase::Sampling
        } else {
            CenterPhase::Countdown
        };
    }
    pub fn reject_people_count(&mut self) {
        if self.phase == CenterPhase::Sampling {
            self.phase = CenterPhase::Error;
            self.message = "Set center needs exactly one tracked person. Retry.".into();
        }
    }
    pub fn observe(&mut self, now: Duration, pelvis: Option<[f32; 2]>) {
        let Some(start) = self.started else {
            return;
        };
        let sample_start = start + self.countdown;
        if self.phase == CenterPhase::Countdown && now >= sample_start {
            self.phase = CenterPhase::Sampling;
        }
        if self.phase != CenterPhase::Sampling || now < sample_start {
            return;
        }
        if now < sample_start + Duration::from_secs(1) {
            if let Some(p) = pelvis.filter(|p| p.iter().all(|v| v.is_finite())) {
                self.samples.push(p);
            }
            return;
        }
        if self.samples.len() < 10 {
            self.message = format!(
                "Need at least 10 samples of the pelvis; received {}. Retry.",
                self.samples.len()
            );
            self.phase = CenterPhase::Error;
            return;
        }
        let count = self.samples.len() as f32;
        let mean = [
            self.samples.iter().map(|p| p[0]).sum::<f32>() / count,
            self.samples.iter().map(|p| p[1]).sum::<f32>() / count,
        ];
        let worst = self
            .samples
            .iter()
            .map(|p| ((p[0] - mean[0]).powi(2) + (p[1] - mean[1]).powi(2)).sqrt())
            .fold(0.0f32, f32::max);
        if worst > 0.10 {
            self.message = format!(
                "Pelvis moved {:.2} m from the mean (limit 0.10 m). Retry.",
                worst
            );
            self.phase = CenterPhase::Error;
            return;
        }
        self.mean = Some(mean);
        self.message = format!("Center set from {} samples", self.samples.len());
        self.phase = CenterPhase::Success;
    }
}
