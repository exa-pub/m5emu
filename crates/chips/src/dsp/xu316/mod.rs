//! XMOS XU316 (xcore.ai) running a voice front end — XMOS's FFVA, as the Home Assistant Voice
//! PE's `voice-kit-xmos-firmware` and the ReSpeaker Lite's firmware build it — modelled at the
//! interface the ESP32-S3 sees: its I2C control port and its I2S links. The DSP itself (echo
//! cancellation, interference cancellation, noise suppression, AGC) is not modelled.
//!
//! - I2C at 0x42 with XMOS's device-control framing (ESPHome `voice_kit.cpp`, formatBCE
//!   `respeaker_lite.cpp`, the ReSpeaker Lite example `xiao_i2c_get_register_value.ino`): a write
//!   of `resid, cmd, n, data…` sets a value; a write of `resid, cmd | 0x80, n` asks for one, and
//!   the next read returns a status byte (0 = done) followed by the value (`n - 1` bytes, or the
//!   command's own length where it is longer). Resource 240 is
//!   the DFU controller: GETVERSION (88) answers the firmware version given at construction,
//!   GETSTATUS (3) answers OK in dfuIDLE with no poll delay. Resource 241 is the configuration
//!   servicer: what is written is kept and read back; 0x10 (speaker mute: 0 mutes, 1 unmutes,
//!   formatBCE's `mute_speaker`) mutes the playback, 0x01 (microphone mute, read 0x81) reports
//!   the mute state the board sets, 0x00 the VNR (a guess: 0).
//! - Playback: the ESP32's I2S output goes through to the codec behind the XMOS unchanged,
//!   unless muted. Capture: what the microphones hear comes back on the ESP32's I2S input in both
//!   slots (the ASR channel and the comms channel of FFVA) at a fixed gain of 0 dB — a guess
//!   standing in for the processing.
//! - The XMOS drives the I2S clocks (the ESP32 is the I2S slave on these boards); the model
//!   takes the rate the ESP32's controller is set up for.
//! - Held in reset (its reset line high, as ESPHome pulses it), it answers nothing and passes
//!   no sound; out of reset it is ready at once (the firmware boots in about a second).
//!
//! Not modelled: firmware updates over DFU (DNLOAD blocks are accepted and dropped, the
//! version stays), the pipeline stages' effect, the VNR value.
use crate::audio::{AudioChip, Path, Port, Src};
use esp_periph::i2c::I2cDevice;
use std::collections::HashMap;

pub const ADDRESS: u8 = 0x42;
pub const RESID_DFU: u8 = 240;
pub const RESID_CONFIG: u8 = 241;
const DFU_GETSTATUS: u8 = 3;
const DFU_GETVERSION: u8 = 88;

#[derive(emu_snap::Snap)]
pub struct Xu316 {
    pub version: [u8; 3],
    in_reset: bool,
    /// configuration values by (resource, command)
    values: HashMap<(u8, u8), Vec<u8>>,
    /// the bytes written in the transaction now running
    req: Vec<u8>,
    /// what the next read returns
    resp: Vec<u8>,
    pos: usize,
    mic_muted: bool,
}

impl Xu316 {
    pub fn new(version: [u8; 3]) -> Self {
        Xu316 { version, in_reset: false, values: HashMap::new(), req: Vec::new(), resp: Vec::new(), pos: 0, mic_muted: false }
    }
    /// The microphones are muted (a mute key or switch the XMOS reads).
    pub fn set_mic_muted(&mut self, muted: bool) { self.mic_muted = muted; }
    pub fn speaker_muted(&self) -> bool { self.values.get(&(RESID_CONFIG, 0x10)).is_some_and(|v| v.first() == Some(&0)) }
    fn request(&mut self) {
        let r = std::mem::take(&mut self.req);
        if r.len() < 3 { return; }
        let (resid, cmd, n) = (r[0], r[1], r[2] as usize);
        if cmd & 0x80 != 0 {
            let id = cmd & 0x7f;
            let mut data = match (resid, id) {
                (RESID_DFU, DFU_GETVERSION) => self.version.to_vec(),
                // status OK, poll timeout 0 (three bytes), state dfuIDLE (2)
                (RESID_DFU, DFU_GETSTATUS) => vec![0, 0, 0, 0, 2],
                (RESID_CONFIG, 0x01) => vec![self.mic_muted as u8],
                _ => self.values.get(&(resid, id)).cloned().unwrap_or_default(),
            };
            // the command's own length wins: formatBCE asks for the mute state with n = 1 and
            // reads the status and one byte
            if data.len() < n.saturating_sub(1) { data.resize(n - 1, 0); }
            self.resp = std::iter::once(0).chain(data).collect();
            self.pos = 0;
        } else {
            self.values.insert((resid, cmd), r[3..].iter().copied().take(n).collect());
        }
    }
}

impl I2cDevice for Xu316 {
    fn start(&mut self, read: bool) -> bool {
        if self.in_reset { return false; }
        if !read { self.req.clear(); }
        true
    }
    fn write(&mut self, b: u8) -> bool { self.req.push(b); true }
    fn read(&mut self) -> u8 { let v = self.resp.get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
    fn stop(&mut self) { if !self.req.is_empty() { self.request(); } }
}

impl AudioChip for Xu316 {
    fn playback(&self) -> Path {
        if self.in_reset { return Path::OFF; }
        Path { on: true, muted: self.speaker_muted(), gain_db: [0.0; 2], route: [Src::Left, Src::Right], port: Port { master: true, ..Port::I2S16 } }
    }
    fn capture(&self) -> Path {
        if self.in_reset { return Path::OFF; }
        Path { on: true, muted: self.mic_muted, gain_db: [0.0; 2], route: [Src::Mix, Src::Mix], port: Port { master: true, ..Port::I2S16 } }
    }
    fn set_reset(&mut self, asserted: bool) {
        if asserted && !self.in_reset { self.values.clear(); self.resp.clear(); }
        self.in_reset = asserted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(c: &mut Xu316, bytes: &[u8]) -> bool { if !c.start(false) { return false; } for &b in bytes { c.write(b); } c.stop(); true }
    fn read(c: &mut Xu316, n: usize) -> Vec<u8> { c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    /// ESPHome voice_kit: dfu_get_version_, then write_pipeline_stages and read_pipeline_stage.
    #[test]
    fn esphome_voice_kit_reads_the_version_and_sets_the_stages() {
        let mut c = Xu316::new([1, 3, 1]);
        assert!(write(&mut c, &[240, 88 | 0x80, 4]));
        assert_eq!(read(&mut c, 4), vec![0, 1, 3, 1]);
        write(&mut c, &[241, 0x30, 1, 3]);
        write(&mut c, &[241, 0x40 | 0x80, 2]);
        assert_eq!(read(&mut c, 2), vec![0, 0], "channel 1 not set yet");
        write(&mut c, &[241, 0x30 | 0x80, 2]);
        assert_eq!(read(&mut c, 2), vec![0, 3]);
    }

    /// formatBCE respeaker_lite: mute_speaker / unmute_speaker and get_mic_mute_state_.
    #[test]
    fn respeaker_lite_mutes_the_speaker_and_reads_the_mic_mute() {
        let mut c = Xu316::new([1, 1, 0]);
        assert!(c.playback().live());
        write(&mut c, &[241, 0x10, 1, 0]);
        assert!(!c.playback().live());
        write(&mut c, &[241, 0x10, 1, 1]);
        assert!(c.playback().live());
        c.set_mic_muted(true);
        write(&mut c, &[241, 0x81, 1]);
        assert_eq!(read(&mut c, 2), vec![0, 1]);
        assert!(!c.capture().live());
    }

    #[test]
    fn in_reset_it_answers_nothing() {
        let mut c = Xu316::new([1, 3, 1]);
        c.set_reset(true);
        assert!(!write(&mut c, &[240, 88 | 0x80, 4]));
        assert_eq!(c.capture(), Path::OFF);
    }
}
