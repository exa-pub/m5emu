//! The USB video class driver of the host: what Linux's uvcvideo does with a camera when a viewer
//! opens it, and the payloads it then receives, checked and counted. Sources, pinned:
//! - UVC 1.5 as Linux implements it: `uvc_driver.c` (descriptors), `uvc_video.c` (probe and
//!   commit, the alternate setting, the payload headers) and `uvc_v4l2.c` (what a format
//!   request probes) in Linux v6.12
//!   <https://github.com/torvalds/linux/tree/adc218676eef25575469234709c2d87185ca223a/drivers/media/usb/uvc>,
//!   constants from `include/uapi/linux/usb/video.h`
//!   <https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/include/uapi/linux/usb/video.h>
//!
//! The steps, each a control transfer on the default pipe:
//! 1. `uvc_video_init`: SET_INTERFACE to alternate setting 0, GET_DEF of the probe control and,
//!    if the device answers it, SET_CUR with that; GET_CUR of the probe control.
//! 2. `uvc_v4l2_try_format`, a viewer asking for the MJPEG format at its default frame and frame
//!    interval: `uvc_probe_video` sends SET_CUR (bmHint dwFrameInterval, the format, frame and
//!    interval), GET_MIN and GET_MAX (the maximum's wCompQuality is kept), SET_CUR, GET_CUR.
//! 3. `uvc_video_start_streaming`: SET_CUR of the commit control with what the probe returned,
//!    then for an isochronous interface SET_INTERFACE to the alternate setting with the smallest
//!    packet that holds dwMaxPayloadTransferSize (`uvc_video_start_transfer`); a bulk interface
//!    (one alternate setting) streams from its endpoint as it is.
//!
//! Payloads (`uvc_video_decode_start`): a header of bHeaderLength bytes, bit 0 of bmHeaderInfo
//! the frame ID, which toggles from frame to frame, bit 1 the end of a frame, bit 6 an error. A
//! frame ends with its end bit or when the frame ID changes. The driver only knows MJPEG: a whole
//! frame starts with SOI and ends with EOI, and its SOF marker gives the picture's size.
use esp_periph::usb::Handshake;

use super::{request, Alt};

/// Interface class and subclasses (video.h UVC_SC_*), class-specific interface descriptor type.
pub const CLASS_VIDEO: u8 = 0x0e;
const SC_VIDEOCONTROL: u8 = 1;
const SC_VIDEOSTREAMING: u8 = 2;
const CS_INTERFACE: u8 = 0x24;
const VC_HEADER: u8 = 0x01;
const VS_FORMAT_MJPEG: u8 = 0x06;
const VS_FRAME_MJPEG: u8 = 0x07;
/// Requests and the streaming interface's controls (video.h).
const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_DEF: u8 = 0x87;
const VS_PROBE_CONTROL: u8 = 1;
const VS_COMMIT_CONTROL: u8 = 2;
/// Payload header bits (video.h UVC_STREAM_*).
const STREAM_FID: u8 = 1 << 0;
const STREAM_EOF: u8 = 1 << 1;
const STREAM_ERR: u8 = 1 << 6;
/// The frames whose line the console gets: the first few, then every hundredth.
const FRAMES_SHOWN: u32 = 10;
/// The largest frame the driver collects; beyond it a frame is broken.
const FRAME_LIMIT: usize = 8 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Step {
    SetAlt0, GetDef, SetDef, GetCur,
    ProbeSet, ProbeMin, ProbeMax, ProbeSet2, ProbeGet,
    Commit, SetAlt, Streaming, Failed,
}

/// One video streaming interface and what the driver does with it.
#[derive(Clone, Debug, emu_snap::Snap)]
pub struct Uvc {
    /// the streaming interface's number
    pub interface: u8,
    /// bcdUVC of the control interface's header: the size of the probe and commit controls
    version: u16,
    format: u8, frame: u8, pub width: u16, pub height: u16, interval: u32,
    /// alternate settings with a video IN endpoint: (setting, endpoint, isochronous, bytes per
    /// frame or packet size, frames between transactions)
    alts: Vec<(u8, u8, bool, usize, u32)>,
    step: Step,
    probe: Vec<u8>,
    /// the alternate setting chosen: endpoint, isochronous, packet size, period in frames
    ep: u8, iso: bool, psize: usize, period: u32, alt: u8,
    payload_max: usize,
    /// a bulk payload being collected
    bulk: Vec<u8>,
    /// the frame being collected, whether one is, and the frame ID last seen
    buf: Vec<u8>, active: bool, last_fid: Option<u8>, error: bool,
    pub frames: u32, pub broken: u32, pub bytes: u64,
}

/// The little-endian u16 / u32 at `i`.
fn le16(d: &[u8], i: usize) -> u16 { u16::from_le_bytes([d[i], d[i + 1]]) }
fn le32(d: &[u8], i: usize) -> u32 { u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) }

/// The class-specific descriptors (bLength, bDescriptorType, bDescriptorSubtype, …) in `extra`.
fn descriptors(extra: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut i = 0;
    std::iter::from_fn(move || {
        let len = usize::from(*extra.get(i)?);
        if len < 3 || i + len > extra.len() { return None; }
        let d = &extra[i..i + len];
        i += len;
        Some(d)
    })
}

/// The picture size of a whole JPEG image: SOI first, EOI last, and the SOFn segment's lines
/// and samples per line (ITU-T T.81 B.2.2). None when it is not one.
pub fn jpeg_size(data: &[u8]) -> Option<(u16, u16)> {
    if data.len() < 4 || data[..2] != [0xff, 0xd8] || data[data.len() - 2..] != [0xff, 0xd9] { return None; }
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xff { return None; }
        let marker = data[i + 1];
        if marker == 0xff { i += 1; continue; }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) { i += 2; continue; }
        let len = usize::from(u16::from_be_bytes([data[i + 2], data[i + 3]]));
        // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC)
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            if i + 9 > data.len() { return None; }
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]);
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]);
            return Some((w, h));
        }
        if marker == 0xda { return None; }   // scan data before any frame header
        i += 2 + len;
    }
    None
}

impl Uvc {
    /// Bind to every streaming interface a video control interface names that offers MJPEG
    /// (`uvc_parse_control`, `uvc_parse_streaming`). `alts` is every alternate setting of the
    /// configuration; `say` hears why an interface is left alone.
    pub fn bind(alts: &[Alt], say: &mut dyn FnMut(String)) -> Vec<Uvc> {
        let mut out = Vec::new();
        for vc in alts.iter().filter(|a| a.class == CLASS_VIDEO && a.subclass == SC_VIDEOCONTROL && a.alt == 0) {
            // the header: bcdUVC at 3, bInCollection at 11, baInterfaceNr from 12
            let Some(h) = descriptors(&vc.extra).find(|d| d[1] == CS_INTERFACE && d[2] == VC_HEADER && d.len() >= 12) else { continue };
            let version = le16(h, 3);
            let n = usize::from(h[11]);
            for &vs in h.get(12..12 + n).unwrap_or_default() {
                let settings: Vec<&Alt> = alts.iter().filter(|a| a.number == vs && a.class == CLASS_VIDEO && a.subclass == SC_VIDEOSTREAMING).collect();
                let Some(alt0) = settings.iter().find(|a| a.alt == 0) else { continue };
                match Uvc::new(vs, version, alt0, &settings) {
                    Ok(u) => out.push(u),
                    Err(why) => say(format!("uvc: interface {vs} left alone: {why}")),
                }
            }
        }
        out
    }

    fn new(vs: u8, version: u16, alt0: &Alt, settings: &[&Alt]) -> Result<Uvc, &'static str> {
        // the MJPEG format (bFormatIndex 3, bDefaultFrameIndex 6) and its frames (bFrameIndex 3,
        // wWidth 5, wHeight 7, dwDefaultFrameInterval 21)
        let mut format = None;
        let mut frames = Vec::new();
        for d in descriptors(&alt0.extra).filter(|d| d[1] == CS_INTERFACE) {
            match d[2] {
                VS_FORMAT_MJPEG if d.len() >= 11 && format.is_none() => format = Some((d[3], d[6])),
                VS_FRAME_MJPEG if d.len() >= 26 && format.is_some() && frames.len() < 256 => frames.push((d[3], le16(d, 5), le16(d, 7), le32(d, 21))),
                VS_FORMAT_MJPEG => break,   // the next format: its frames are not ours
                _ => {}
            }
        }
        let (format, default) = format.ok_or("no MJPEG format")?;
        let &(frame, width, height, interval) = frames.iter().find(|f| f.0 == default).or(frames.first()).ok_or("no MJPEG frame")?;
        // the video IN endpoints: an isochronous one in each alternate setting but 0 (its packet
        // size times the transactions per microframe, uvc_endpoint_max_bpi), or a bulk one in
        // setting 0 when there is no other setting
        let mut alts = Vec::new();
        for a in settings {
            for e in a.endpoints.iter().filter(|e| e.address & 0x80 != 0) {
                let iso = e.kind == 1;
                if iso == (settings.len() == 1) || (iso && a.alt == 0) { continue; }
                let size = (e.size & 0x7ff) * (1 + ((e.size >> 11) & 3));
                // full speed: an isochronous endpoint every 2^(bInterval-1) frames (USB 2.0 §9.6.6)
                let period = if iso { 1u32 << (e.interval.clamp(1, 11) - 1) } else { 1 };
                alts.push((a.alt, e.address & 0xf, iso, size, period));
            }
        }
        if alts.is_empty() { return Err("no video endpoint"); }
        Ok(Uvc {
            interface: vs, version, format, frame, width, height, interval, alts, step: Step::SetAlt0, probe: Vec::new(),
            ep: 0, iso: false, psize: 0, period: 1, alt: 0, payload_max: 0, bulk: Vec::new(),
            buf: Vec::new(), active: false, last_fid: None, error: false, frames: 0, broken: 0, bytes: 0,
        })
    }

    /// Bytes of the probe and commit controls (`uvc_video_ctrl_size`).
    fn ctrl_size(&self) -> usize { if self.version < 0x0110 { 26 } else if self.version < 0x0150 { 34 } else { 48 } }
    fn get(&self, req: u8, cs: u8) -> [u8; 8] { request(0xa1, req, u16::from(cs) << 8, u16::from(self.interface), self.ctrl_size() as u16) }
    fn set(&self, cs: u8) -> [u8; 8] { request(0x21, SET_CUR, u16::from(cs) << 8, u16::from(self.interface), self.ctrl_size() as u16) }
    fn set_interface(&self, alt: u8) -> [u8; 8] { request(0x01, 11, u16::from(alt), u16::from(self.interface), 0) }

    /// What a viewer asks for (`uvc_v4l2_try_format`): everything 0 but bmHint (dwFrameInterval
    /// is to be kept), the format, the frame and its interval.
    fn try_format(&self) -> Vec<u8> {
        let mut p = vec![0u8; self.ctrl_size()];
        p[0] = 1;
        p[2] = self.format;
        p[3] = self.frame;
        p[4..8].copy_from_slice(&self.interval.to_le_bytes());
        p
    }

    /// Whether the driver still has requests to make.
    pub fn busy(&self) -> bool { !matches!(self.step, Step::Streaming | Step::Failed) }
    pub fn streaming(&self) -> bool { self.step == Step::Streaming }

    /// The next control transfer: its setup packet and the data of its OUT stage.
    pub fn request(&self) -> Option<([u8; 8], Vec<u8>)> {
        Some(match self.step {
            Step::SetAlt0 => (self.set_interface(0), Vec::new()),
            Step::GetDef => (self.get(GET_DEF, VS_PROBE_CONTROL), Vec::new()),
            Step::SetDef | Step::ProbeSet2 => (self.set(VS_PROBE_CONTROL), self.probe.clone()),
            Step::GetCur | Step::ProbeGet => (self.get(GET_CUR, VS_PROBE_CONTROL), Vec::new()),
            Step::ProbeSet => (self.set(VS_PROBE_CONTROL), self.try_format()),
            Step::ProbeMin => (self.get(GET_MIN, VS_PROBE_CONTROL), Vec::new()),
            Step::ProbeMax => (self.get(GET_MAX, VS_PROBE_CONTROL), Vec::new()),
            Step::Commit => (self.set(VS_COMMIT_CONTROL), self.probe.clone()),
            Step::SetAlt => (self.set_interface(self.alt), Vec::new()),
            Step::Streaming | Step::Failed => return None,
        })
    }

    fn fail(&mut self, what: &str, result: &Result<Vec<u8>, Handshake>) -> Option<String> {
        self.step = Step::Failed;
        let how = match result { Ok(d) => format!("{} bytes", d.len()), Err(h) => format!("{h:?}") };
        Some(format!("uvc: interface {} not started: {what} failed ({how})", self.interface))
    }

    /// The outcome of the request `request` made. Returns what is worth saying.
    pub fn answer(&mut self, result: Result<Vec<u8>, Handshake>) -> Option<String> {
        let size = self.ctrl_size();
        let control = match &result { Ok(d) if d.len() == size => Some(d.clone()), _ => None };
        match self.step {
            // SET_INTERFACE's result is not checked (uvc_video_init ignores it)
            Step::SetAlt0 => self.step = Step::GetDef,
            // a device without GET_DEF keeps its current parameters
            Step::GetDef => match control {
                Some(d) => { self.probe = d; self.step = Step::SetDef; }
                None => self.step = Step::GetCur,
            },
            Step::SetDef => self.step = Step::GetCur,
            Step::GetCur => if control.is_some() { self.step = Step::ProbeSet } else { return self.fail("GET_CUR of the probe control", &result) },
            Step::ProbeSet => if result.is_ok() { self.step = Step::ProbeMin } else { return self.fail("SET_CUR of the probe control", &result) },
            Step::ProbeMin => if control.is_some() { self.step = Step::ProbeMax } else { return self.fail("GET_MIN of the probe control", &result) },
            Step::ProbeMax => match control {
                Some(d) => {
                    // the probe again, with the maximum's quality (uvc_probe_video)
                    self.probe = self.try_format();
                    self.probe[12..14].copy_from_slice(&d[12..14]);
                    self.step = Step::ProbeSet2;
                }
                None => return self.fail("GET_MAX of the probe control", &result),
            },
            Step::ProbeSet2 => if result.is_ok() { self.step = Step::ProbeGet } else { return self.fail("SET_CUR of the probe control", &result) },
            Step::ProbeGet => match control {
                Some(d) => {
                    self.payload_max = le32(&d, 22) as usize;
                    self.probe = d;
                    self.step = Step::Commit;
                }
                None => return self.fail("GET_CUR of the probe control", &result),
            },
            Step::Commit => {
                if result.is_err() { return self.fail("SET_CUR of the commit control", &result); }
                // the alternate setting with the smallest packet that holds a payload
                let need = self.payload_max.max(1);
                let best = self.alts.iter().filter(|a| !a.2 || a.3 >= need).min_by_key(|a| (a.2, a.3)).copied();
                let Some((alt, ep, iso, psize, period)) = best else {
                    self.step = Step::Failed;
                    return Some(format!("uvc: interface {} not started: no alternate setting carries {need} bytes per frame", self.interface));
                };
                (self.alt, self.ep, self.iso, self.psize, self.period) = (alt, ep, iso, psize, period);
                if !iso { self.step = Step::Streaming; return Some(self.started()); }
                self.step = Step::SetAlt;
            }
            Step::SetAlt => {
                if result.is_err() { return self.fail("SET_INTERFACE", &result); }
                self.step = Step::Streaming;
                return Some(self.started());
            }
            Step::Streaming | Step::Failed => {}
        }
        None
    }

    fn started(&self) -> String {
        let (format, frame, interval) = (self.probe[2], self.probe[3], le32(&self.probe, 4));
        let fps = if interval == 0 { 0.0 } else { 1e7 / f64::from(interval) };
        let how = if self.iso { format!("alternate setting {}, isochronous, {} bytes per {} ms", self.alt, self.psize, self.period) } else { format!("bulk, {}-byte payloads", self.payload_max) };
        format!("uvc: streaming MJPEG {}x{} (format {format}, frame {frame}) at {fps:.1} fps from interface {}, {how}", self.width, self.height, self.interface)
    }

    /// Whether the endpoint is due a transaction in `frame`.
    pub fn due(&self, frame: u16) -> bool { self.streaming() && u32::from(frame) % self.period.min(1024) == 0 }
    pub fn endpoint(&self) -> u8 { self.ep }
    pub fn isochronous(&self) -> bool { self.iso }
    pub fn packet_size(&self) -> usize { self.psize }

    /// A packet from the endpoint. Isochronous packets are payloads; bulk packets are collected
    /// until a short one or dwMaxPayloadTransferSize bytes make a payload. Returns whether a bulk
    /// payload ended.
    pub fn packet(&mut self, p: &[u8]) -> bool {
        self.bytes += p.len() as u64;
        if self.iso { self.payload(p); return true; }
        self.bulk.extend_from_slice(p);
        if p.len() < self.psize || self.bulk.len() >= self.payload_max.max(self.psize) {
            let payload = std::mem::take(&mut self.bulk);
            self.payload(&payload);
            return true;
        }
        false
    }

    /// One payload (`uvc_video_decode_start`, `_data`, `_end`).
    fn payload(&mut self, p: &[u8]) {
        if p.len() < 2 || p[0] < 2 || usize::from(p[0]) > p.len() { return; }
        let (info, data) = (p[1], &p[usize::from(p[0])..]);
        let fid = info & STREAM_FID;
        if self.active && self.last_fid != Some(fid) {
            self.complete();
        }
        if !self.active {
            // out of sync: wait for the frame ID to change (the first payload is in sync)
            if self.last_fid == Some(fid) { return; }
            self.active = true; self.error = false; self.buf.clear();
        }
        self.last_fid = Some(fid);
        if info & STREAM_ERR != 0 { self.error = true; }
        if self.buf.len() + data.len() <= FRAME_LIMIT { self.buf.extend_from_slice(data); } else { self.error = true; }
        if info & STREAM_EOF != 0 { self.complete(); }
    }

    fn complete(&mut self) {
        self.active = false;
        if self.buf.is_empty() { return; }
        self.frames += 1;
        let (n, len) = (self.frames, self.buf.len());
        let size = if self.error { None } else { jpeg_size(&self.buf) };
        self.buf.clear();
        if size.is_none() { self.broken += 1; }
        if n <= FRAMES_SHOWN || n % 100 == 0 {
            match size {
                Some((w, h)) => eprintln!("[usb] uvc: frame {n}, {w}x{h}, {len} bytes"),
                None => eprintln!("[usb] uvc: frame {n}, {len} bytes, not a whole JPEG image{}", if self.error { " (error bit)" } else { "" }),
            }
        }
    }

    /// A short summary for the end-of-run report.
    pub fn summary(&self) -> String {
        match self.step {
            Step::Streaming => format!("video {}x{}: {} frames ({} broken), {} bytes", self.width, self.height, self.frames, self.broken, self.bytes),
            Step::Failed => format!("video on interface {}: not started", self.interface),
            _ => format!("video on interface {}: negotiating", self.interface),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_size_reads_the_frame_header() {
        let mut j = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, 0, 240, 1, 64, 3, 1, 0x22, 0];
        j.extend([0xff, 0xda, 0, 2, 0x12, 0x34, 0xff, 0xd9]);
        assert_eq!(jpeg_size(&j), Some((320, 240)));
        assert_eq!(jpeg_size(&j[..j.len() - 1]), None, "no EOI");
        assert_eq!(jpeg_size(&j[2..]), None, "no SOI");
    }
}
