use clap::{Parser, Subcommand};
use serde::Deserialize;
use std::{
    collections::HashMap,
    error::Error,
    fs,
    net::UdpSocket,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Listen {
        #[arg(long, default_value = "127.0.0.1:9600")]
        bind: String,
    },
    Summarize {
        csv: PathBuf,
        #[arg(long)]
        static_window: Option<String>,
        #[arg(long)]
        marks: Option<PathBuf>,
    },
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Joint {
    name: String,
    x: f64,
    y: f64,
    z: f64,
    conf: f64,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pose {
    v: u32,
    source: String,
    frame: u64,
    t_capture_ns: u64,
    t_send_ns: u64,
    space: String,
    joints: Vec<Joint>,
}
#[derive(Default)]
struct Counts {
    bad: u64,
    wrong_version: u64,
    accepted: u64,
}
fn parse_packet(bytes: &[u8], counts: &mut Counts) -> Option<Pose> {
    let pose: Pose = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(_) => {
            counts.bad += 1;
            return None;
        }
    };
    if pose.v != 0 {
        counts.wrong_version += 1;
        return None;
    }
    let valid = !pose.source.is_empty()
        && pose
            .source
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        && (pose.space == "room" || pose.space == "camera")
        && pose.t_send_ns >= pose.t_capture_ns
        && pose.joints.iter().all(|j| {
            !j.name.is_empty()
                && j.name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && [j.x, j.y, j.z, j.conf].iter().all(|v| v.is_finite())
                && (0.0..=1.0).contains(&j.conf)
        });
    if !valid {
        counts.bad += 1;
        return None;
    }
    counts.accepted += 1;
    Some(pose)
}
const HEADER: [&str; 22] = [
    "recv_ns",
    "frame",
    "t_capture_ns",
    "t_send_ns",
    "source",
    "space",
    "joint_count",
    "pelvis_x",
    "pelvis_y",
    "pelvis_z",
    "left_wrist_x",
    "left_wrist_y",
    "left_wrist_z",
    "right_wrist_x",
    "right_wrist_y",
    "right_wrist_z",
    "left_ankle_x",
    "left_ankle_y",
    "left_ankle_z",
    "right_ankle_x",
    "right_ankle_y",
    "right_ankle_z",
];
fn now_ns() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}
fn run_listen(bind: &str) -> Result<(), Box<dyn Error>> {
    let socket = UdpSocket::bind(bind)?;
    socket.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
    eprintln!("Listening on {bind}; Ctrl-C to stop");
    let mut buf = [0u8; 65535];
    let mut counts = Counts::default();
    let mut writer: Option<csv::Writer<std::fs::File>> = None;
    let mut run_path = None;
    loop {
        let (len, _) = match socket.recv_from(&mut buf) {
            Ok(v) => v,
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                if let Some(w) = writer.as_mut() {
                    w.flush()?;
                }
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let received = now_ns();
        let Some(pose) = parse_packet(&buf[..len], &mut counts) else {
            eprintln!(
                "Skipped datagram: malformed={}, wrong_version={}",
                counts.bad, counts.wrong_version
            );
            continue;
        };
        if writer.is_none() {
            let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../runs")
                .join(format!("{}-{stamp}", pose.source));
            fs::create_dir_all(&dir)?;
            let path = dir.join("pose.csv");
            let mut w = csv::Writer::from_path(&path)?;
            w.write_record(HEADER)?;
            eprintln!("CSV: {}", path.display());
            run_path = Some(path);
            writer = Some(w);
        }
        let joints: HashMap<&str, &Joint> =
            pose.joints.iter().map(|j| (j.name.as_str(), j)).collect();
        let mut row = vec![
            received.to_string(),
            pose.frame.to_string(),
            pose.t_capture_ns.to_string(),
            pose.t_send_ns.to_string(),
            pose.source,
            pose.space,
            pose.joints.len().to_string(),
        ];
        for name in [
            "pelvis",
            "left_wrist",
            "right_wrist",
            "left_ankle",
            "right_ankle",
        ] {
            for axis in ['x', 'y', 'z'] {
                row.push(
                    joints
                        .get(name)
                        .map(|j| {
                            match axis {
                                'x' => j.x,
                                'y' => j.y,
                                _ => j.z,
                            }
                            .to_string()
                        })
                        .unwrap_or_default(),
                );
            }
        }
        writer.as_mut().unwrap().write_record(row)?;
        writer.as_mut().unwrap().flush()?;
        if counts.accepted % 100 == 0 {
            writer.as_mut().unwrap().flush()?;
            eprintln!(
                "accepted={}, malformed={}, wrong_version={}, csv={}",
                counts.accepted,
                counts.bad,
                counts.wrong_version,
                run_path.as_ref().unwrap().display()
            );
        }
    }
}
#[derive(Debug, Deserialize)]
struct Row {
    recv_ns: u128,
    frame: u64,
    t_capture_ns: u64,
    t_send_ns: u64,
    space: String,
    joint_count: usize,
    pelvis_x: Option<f64>,
    pelvis_y: Option<f64>,
    pelvis_z: Option<f64>,
    left_wrist_x: Option<f64>,
    left_wrist_y: Option<f64>,
    left_wrist_z: Option<f64>,
    right_wrist_x: Option<f64>,
    right_wrist_y: Option<f64>,
    right_wrist_z: Option<f64>,
}
fn pose_rate(tracked: usize, duration_s: f64) -> Option<f64> {
    if tracked > 1 && duration_s > 0.0 {
        Some((tracked - 1) as f64 / duration_s)
    } else {
        None
    }
}
fn loss_percent(lost: usize, total: usize) -> Option<f64> {
    if total > 0 {
        Some(lost as f64 / total as f64 * 100.0)
    } else {
        None
    }
}
fn room_error(x: f64, z: f64, mark_x: f64, mark_z: f64) -> f64 {
    ((x - mark_x).powi(2) + (z - mark_z).powi(2)).sqrt()
}
fn median(xs: &[f64]) -> Option<f64> {
    percentile(xs, 0.5)
}
fn percentile(xs: &[f64], p: f64) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let ix = (v.len() - 1) as f64 * p;
    let lo = ix.floor() as usize;
    let hi = ix.ceil() as usize;
    Some(v[lo] + (v[hi] - v[lo]) * (ix - lo as f64))
}
fn stddev(xs: &[f64]) -> Option<f64> {
    if xs.len() < 2 {
        return None;
    }
    let mean = xs.iter().sum::<f64>() / xs.len() as f64;
    Some((xs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / xs.len() as f64).sqrt())
}
fn window(s: &str) -> Result<(f64, f64), Box<dyn Error>> {
    let (a, b) = s.split_once("..").ok_or("window must be a..b seconds")?;
    let a: f64 = a.parse()?;
    let b: f64 = b.parse()?;
    if !a.is_finite() || !b.is_finite() || a >= b {
        return Err("invalid window".into());
    }
    Ok((a, b))
}
fn status(value: Option<f64>, budget: f64, less: bool, strict: bool) -> String {
    match value {
        None => format!(
            "N/A (budget {} {})",
            if less {
                if strict {
                    "<"
                } else {
                    "<="
                }
            } else {
                ">="
            },
            budget
        ),
        Some(v) => format!(
            "{v:.3} (budget {} {}) {}",
            if less {
                if strict {
                    "<"
                } else {
                    "<="
                }
            } else {
                ">="
            },
            budget,
            if if less {
                if strict {
                    v < budget
                } else {
                    v <= budget
                }
            } else {
                v >= budget
            } {
                "PASS"
            } else {
                "FAIL"
            }
        ),
    }
}
#[derive(Deserialize)]
struct Mark {
    mark: String,
    x: f64,
    z: f64,
    start_s: f64,
    end_s: f64,
}
fn summarize(
    path: &PathBuf,
    static_window: Option<&str>,
    marks: Option<&PathBuf>,
) -> Result<(), Box<dyn Error>> {
    let mut reader = csv::Reader::from_path(path)?;
    let rows: Vec<Row> = reader.deserialize().collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Err("CSV has no frames".into());
    }
    let first = rows[0].recv_ns;
    let elapsed = |r: &Row| (r.recv_ns.saturating_sub(first)) as f64 / 1e9;
    let tracked: Vec<&Row> = rows.iter().filter(|r| r.joint_count > 0).collect();
    let duration = rows.last().unwrap().recv_ns.saturating_sub(first) as f64 / 1e9;
    let fps = pose_rate(tracked.len(), duration);
    println!("pose rate fps: {}", status(fps, 25.0, false, false));
    let lat: Vec<f64> = rows
        .iter()
        .map(|r| (r.t_send_ns - r.t_capture_ns) as f64 / 1e6)
        .collect();
    println!(
        "latency median ms: {}",
        status(median(&lat), 40.0, true, false)
    );
    println!(
        "latency p95 ms: {}",
        status(percentile(&lat, 0.95), 60.0, true, false)
    );
    let loss = loss_percent(
        rows.iter().filter(|r| r.joint_count == 0).count(),
        rows.len(),
    );
    println!("tracking loss %: {}", status(loss, 5.0, true, true));
    if let Some(w) = static_window {
        let (a, b) = window(w)?;
        let selected: Vec<&Row> = rows
            .iter()
            .filter(|r| elapsed(r) >= a && elapsed(r) <= b && r.space == "room")
            .collect();
        for (name, coords, budget) in [
            (
                "hips",
                selected
                    .iter()
                    .filter_map(|r| Some([r.pelvis_x?, r.pelvis_y?, r.pelvis_z?]))
                    .collect::<Vec<_>>(),
                0.03,
            ),
            (
                "left wrist",
                selected
                    .iter()
                    .filter_map(|r| Some([r.left_wrist_x?, r.left_wrist_y?, r.left_wrist_z?]))
                    .collect(),
                0.05,
            ),
            (
                "right wrist",
                selected
                    .iter()
                    .filter_map(|r| Some([r.right_wrist_x?, r.right_wrist_y?, r.right_wrist_z?]))
                    .collect(),
                0.05,
            ),
        ] {
            let jitter = if coords.len() < 2 {
                None
            } else {
                Some(
                    (0..3)
                        .map(|i| {
                            stddev(&coords.iter().map(|p| p[i]).collect::<Vec<_>>())
                                .unwrap()
                                .powi(2)
                        })
                        .sum::<f64>()
                        .sqrt(),
                )
            };
            println!(
                "static jitter {name} m: {}",
                status(jitter, budget, true, false)
            );
        }
    } else {
        println!("static jitter: N/A (--static-window a..b required)");
    }
    if let Some(file) = marks {
        let mut reader = csv::Reader::from_path(file)?;
        for item in reader.deserialize::<Mark>() {
            let m = item?;
            if m.start_s >= m.end_s {
                return Err("invalid mark window".into());
            }
            let d: Vec<f64> = rows
                .iter()
                .filter(|r| elapsed(r) >= m.start_s && elapsed(r) <= m.end_s && r.space == "room")
                .filter_map(|r| Some(room_error(r.pelvis_x?, r.pelvis_z?, m.x, m.z)))
                .collect();
            println!(
                "room error {} m: {}",
                m.mark,
                status(median(&d), 0.20, true, false)
            );
        }
    } else {
        println!("room error: N/A (--marks file required)");
    }
    let gaps = rows
        .windows(2)
        .map(|w| w[1].frame.saturating_sub(w[0].frame).saturating_sub(1))
        .sum::<u64>();
    println!(
        "frame sequence gaps: {gaps} (diagnostic; source must send empty joints on tracking loss)"
    );
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    match cli.command {
        Command::Listen { bind } => run_listen(&bind),
        Command::Summarize {
            csv,
            static_window,
            marks,
        } => summarize(&csv, static_window.as_deref(), marks.as_ref()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn packet(v: u32) -> Vec<u8> {
        format!(r#"{{"v":{v},"source":"mediapipe","frame":1,"t_capture_ns":10,"t_send_ns":20,"space":"room","joints":[{{"name":"pelvis","x":1.0,"y":2.0,"z":3.0,"conf":0.9}}]}}"#).into_bytes()
    }
    #[test]
    fn parses_v0() {
        let mut c = Counts::default();
        let p = parse_packet(&packet(0), &mut c).unwrap();
        assert_eq!(p.joints[0].name, "pelvis");
        assert_eq!(c.accepted, 1)
    }
    #[test]
    fn skips_bad_and_wrong_version() {
        let mut c = Counts::default();
        assert!(parse_packet(b"not json", &mut c).is_none());
        assert!(parse_packet(&packet(1), &mut c).is_none());
        assert_eq!((c.bad, c.wrong_version, c.accepted), (1, 1, 0))
    }
    #[test]
    fn rejects_hostile_values() {
        let mut c = Counts::default();
        let p = String::from_utf8(packet(0))
            .unwrap()
            .replace("mediapipe", "../escape");
        assert!(parse_packet(p.as_bytes(), &mut c).is_none());
        assert_eq!(c.bad, 1)
    }
    #[test]
    fn statistics() {
        assert_eq!(median(&[1., 3., 2.]), Some(2.));
        assert_eq!(percentile(&[0., 10., 20.], 0.95), Some(19.));
        assert_eq!(stddev(&[1., 3.]), Some(1.));
        assert_eq!(stddev(&[1.]), None)
    }
    #[test]
    fn window_validation() {
        assert!(window("0..10").is_ok());
        assert!(window("10..0").is_err());
        assert!(window("oops").is_err())
    }
    #[test]
    fn rate_loss_and_room_error() {
        assert_eq!(pose_rate(26, 1.), Some(25.));
        assert_eq!(pose_rate(1, 0.), None);
        assert_eq!(loss_percent(1, 20), Some(5.));
        assert_eq!(loss_percent(0, 0), None);
        assert!((room_error(3., 4., 0., 0.) - 5.).abs() < 1e-9)
    }
    #[test]
    fn budget_boundaries() {
        assert!(status(Some(25.), 25., false, false).ends_with("PASS"));
        assert!(status(Some(5.), 5., true, true).ends_with("FAIL"))
    }
}
