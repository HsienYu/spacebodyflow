//! Live camera previews from sensing in the main view (2026-11-22). The fixture is a packet
//! made by sensing's `encode_preview` (480 x 270 JPEG, side 1, frame 7).
use sbf_app::live_preview::{LivePreview, parse_preview_packet};
use std::time::{Duration, Instant};

fn fixture() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/preview-packet.bin"
    ))
    .unwrap()
}

#[test]
fn a_sensing_packet_decodes_to_rgba() {
    let p = parse_preview_packet(&fixture()).unwrap();
    assert_eq!(
        (p.side, p.frame_no, p.frame.width, p.frame.height),
        (1, 7, 480, 270)
    );
    assert_eq!(p.frame.rgba.len(), 480 * 270 * 4);
    // The gradient runs dark to bright green from left to right.
    let green = |x: usize| p.frame.rgba[(135 * 480 + x) * 4 + 1];
    assert!(green(470) > green(10) + 150);
}

#[test]
fn hostile_or_broken_packets_are_refused() {
    let good = fixture();
    assert!(parse_preview_packet(&good[..10]).is_err());
    let mut magic = good.clone();
    magic[0] = b'X';
    assert!(parse_preview_packet(&magic).is_err());
    let mut version = good.clone();
    version[4] = 2;
    assert!(parse_preview_packet(&version).is_err());
    let mut side = good.clone();
    side[5] = 2;
    assert!(parse_preview_packet(&side).is_err());
    let mut size = good.clone();
    size[10..12].copy_from_slice(&5000u16.to_le_bytes()); // claims 5000 px wide
    assert!(parse_preview_packet(&size).is_err());
    let mut lie = good.clone();
    lie[10..12].copy_from_slice(&400u16.to_le_bytes()); // differs from the JPEG
    assert!(parse_preview_packet(&lie).is_err());
    let mut corrupt = good.clone();
    let n = corrupt.len();
    corrupt.truncate(n / 3);
    assert!(parse_preview_packet(&corrupt).is_err());
    assert!(parse_preview_packet(&vec![0u8; 70_000]).is_err());
}

#[test]
fn receiver_keeps_the_latest_frame_per_camera() {
    let preview = LivePreview::bind("127.0.0.1:0").unwrap();
    let addr = preview.local_addr();
    let tx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    tx.send_to(b"garbage", addr).unwrap();
    tx.send_to(&fixture(), addr).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    let mut got = None;
    while Instant::now() < until && got.is_none() {
        got = preview.take(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    let frame = got.expect("no preview received");
    assert_eq!((frame.width, frame.height), (480, 270));
    assert!(preview.take(1).is_none(), "the same frame is taken once");
    assert!(preview.take(0).is_none());
    assert_eq!(preview.refused(), 1);
    assert!(preview.age(1).unwrap() < Duration::from_secs(3));
}
