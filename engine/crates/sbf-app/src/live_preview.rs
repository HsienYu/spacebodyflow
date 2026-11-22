//! Live camera previews sent by sensing: small JPEG frames with the detected skeletons, one
//! UDP datagram each (`sensing/core.py` `encode_preview`). Shown in the main view while the
//! cameras run, because sensing owns the cameras then.
use crate::calibration::Frame;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};

pub const PREVIEW_ADDR: &str = "127.0.0.1:9610";
const HEADER: usize = 14;
const MAX_W: usize = 1920;
const MAX_H: usize = 1080;

pub struct PreviewPacket {
    pub side: usize,
    pub frame_no: u32,
    pub frame: Frame,
}

/// `SBFP`, version 1, side (0 or 1), frame u32, width u16, height u16 (little endian), JPEG.
pub fn parse_preview_packet(bytes: &[u8]) -> Result<PreviewPacket, String> {
    if bytes.len() <= HEADER || bytes.len() > 65_507 {
        return Err("preview packet has a bad length".into());
    }
    if &bytes[0..4] != b"SBFP" || bytes[4] != 1 {
        return Err("not a version 1 preview packet".into());
    }
    let side = bytes[5] as usize;
    if side > 1 {
        return Err("preview side must be 0 or 1".into());
    }
    let frame_no = u32::from_le_bytes(bytes[6..10].try_into().unwrap());
    let w = u16::from_le_bytes([bytes[10], bytes[11]]) as usize;
    let h = u16::from_le_bytes([bytes[12], bytes[13]]) as usize;
    if w == 0 || h == 0 || w > MAX_W || h > MAX_H {
        return Err("preview size out of range".into());
    }
    // A whole JPEG ends with the end-of-image marker; the decoder alone accepts truncated data.
    if !bytes.ends_with(&[0xFF, 0xD9]) {
        return Err("preview JPEG is incomplete".into());
    }
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .set_max_width(MAX_W)
        .set_max_height(MAX_H);
    let mut decoder =
        JpegDecoder::new_with_options(std::io::Cursor::new(&bytes[HEADER..]), options);
    let rgba = decoder
        .decode()
        .map_err(|e| format!("preview JPEG: {e:?}"))?;
    let (dw, dh) = decoder.dimensions().ok_or("preview JPEG has no size")?;
    if (dw, dh) != (w, h) || rgba.len() != w * h * 4 {
        return Err("preview JPEG size differs from its header".into());
    }
    Ok(PreviewPacket {
        side,
        frame_no,
        frame: Frame {
            width: w as u32,
            height: h as u32,
            rgba,
        },
    })
}

#[derive(Default)]
struct Latest {
    frame: [Option<Frame>; 2],
    at: [Option<Instant>; 2],
}

/// Receives previews on a background thread and keeps the newest frame per camera.
pub struct LivePreview {
    latest: Arc<Mutex<Latest>>,
    refused: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    addr: SocketAddr,
}
impl LivePreview {
    pub fn bind(addr: &str) -> Result<Self, String> {
        let socket = UdpSocket::bind(addr).map_err(|e| format!("Preview port {addr}: {e}"))?;
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| e.to_string())?;
        let local = socket.local_addr().map_err(|e| e.to_string())?;
        let latest = Arc::new(Mutex::new(Latest::default()));
        let refused = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, r, s) = (latest.clone(), refused.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65_536];
            while !s.load(Ordering::Relaxed) {
                let Ok((n, _)) = socket.recv_from(&mut buf) else {
                    continue;
                };
                match parse_preview_packet(&buf[..n]) {
                    Ok(p) => {
                        if let Ok(mut latest) = l.lock() {
                            latest.frame[p.side] = Some(p.frame);
                            latest.at[p.side] = Some(Instant::now());
                        }
                    }
                    Err(_) => {
                        r.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        });
        Ok(Self {
            latest,
            refused,
            stop,
            addr: local,
        })
    }
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
    /// The newest frame for a camera, once; None when nothing new arrived.
    pub fn take(&self, side: usize) -> Option<Frame> {
        self.latest.lock().ok()?.frame.get_mut(side)?.take()
    }
    /// Packets refused as malformed.
    pub fn refused(&self) -> usize {
        self.refused.load(Ordering::Relaxed)
    }
    /// Time since the last frame for a camera.
    pub fn age(&self, side: usize) -> Option<Duration> {
        Some(self.latest.lock().ok()?.at.get(side).copied()??.elapsed())
    }
}
impl Drop for LivePreview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
