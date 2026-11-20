use sbf_app::center::{CenterPhase, CenterSampler};
use std::time::Duration;

#[test]
fn countdown_then_one_second_average() {
    let mut sampler = CenterSampler::new(3).unwrap();
    sampler.start(Duration::ZERO);
    sampler.observe(Duration::from_secs(2), Some([1.0, 1.0]));
    assert_eq!(sampler.phase(), CenterPhase::Countdown);
    for n in 0..20 {
        sampler.observe(
            Duration::from_millis(3000 + n * 50),
            Some([1.0 + n as f32 * 0.001, 2.0]),
        );
    }
    sampler.observe(Duration::from_millis(4000), None);
    assert_eq!(sampler.phase(), CenterPhase::Success);
    let mean = sampler.mean().unwrap();
    assert!((mean[0] - 1.0095).abs() < 0.01);
    assert_eq!(mean[1], 2.0);
}

#[test]
fn too_few_or_moving_samples_refuse_center_and_retry() {
    let mut sampler = CenterSampler::new(0).unwrap();
    sampler.start(Duration::ZERO);
    for n in 0..5 {
        sampler.observe(Duration::from_millis(n * 100), Some([1.0, 2.0]));
    }
    sampler.observe(Duration::from_secs(1), None);
    assert_eq!(sampler.phase(), CenterPhase::Error);
    assert!(sampler.message().contains("10 samples"));
    sampler.start(Duration::from_secs(2));
    for n in 0..20 {
        sampler.observe(
            Duration::from_millis(2000 + n * 50),
            Some([if n < 10 { 1.0 } else { 1.3 }, 2.0]),
        );
    }
    sampler.observe(Duration::from_secs(3), None);
    assert_eq!(sampler.phase(), CenterPhase::Error);
    assert!(sampler.message().contains("moved"));
    assert!(CenterSampler::new(11).is_err());
}
