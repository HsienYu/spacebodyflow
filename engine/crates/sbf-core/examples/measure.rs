use sbf_core::settings::Settings;
use sbf_core::{Engine, Timeline};
use std::io::{self, Write};
use std::time::Instant;

struct Count(usize);
impl Write for Count {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn stats(values: &mut [f64]) -> (f64, f64) {
    values.sort_by(|a, b| a.total_cmp(b));
    (
        values.iter().sum::<f64>() / values.len() as f64,
        values[(values.len() * 95 / 100).min(values.len() - 1)],
    )
}
fn main() -> Result<(), String> {
    let spacing: f32 = std::env::args()
        .nth(1)
        .unwrap_or("0.1".into())
        .parse::<f32>()
        .map_err(|e| e.to_string())?;
    let mut s = Settings::default();
    s.spacing_m = spacing;
    let dots = s.validate()?;
    println!(
        "spacing_m={spacing} dots={dots} interval_steps={} quota=300%",
        s.keyframe_interval_steps
    );
    let mut e = Engine::new(s)?;
    let mut times = Vec::with_capacity(600);
    for i in 0..600 {
        let start = Instant::now();
        e.step_synthetic(i as f32 / 60.0);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let (mean, p95) = stats(&mut times);
    println!("live_600_steps mean_ms={mean:.3} p95_ms={p95:.3}");
    e.start_recording()?;
    let start = Instant::now();
    for i in 0..36_000 {
        e.step_synthetic(i as f32 / 60.0);
    }
    println!(
        "record_10_min_elapsed_s={:.3}",
        start.elapsed().as_secs_f64()
    );
    let take = e.stop_recording()?;
    println!(
        "take_steps={} keyframes={} last_keyframe_dots={}",
        take.steps.len(),
        take.keyframes.len(),
        take.keyframes.last().unwrap().dots.len()
    );
    let mut count = Count(0);
    let start = Instant::now();
    take.save(&mut count)?;
    println!(
        "take_file_bytes={} take_file_mib={:.3} save_elapsed_s={:.3}",
        count.0,
        count.0 as f64 / 1048576.0,
        start.elapsed().as_secs_f64()
    );
    let mut timeline = Timeline::new(take)?;
    let step = 26_330;
    let start = Instant::now();
    timeline.seek_step(step)?;
    println!(
        "seek_step={step} seek_ms={:.3} influencers={}",
        start.elapsed().as_secs_f64() * 1000.0,
        timeline.influencers().len()
    );
    Ok(())
}
