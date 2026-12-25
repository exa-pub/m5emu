//! Stub of the XMOS XVF3800 voice processor (an xcore.ai running XMOS's four-microphone voice
//! front end) as the ESP32-S3 of Seeed's reSpeaker XVF3800 boards sees it: its I2C control port at
//! 0x2C and its I2S link. The DSP itself (beamforming, echo and interference cancellation, noise
//! suppression, AGC), its LED ring and the codec behind it are not modelled.
//!
//! - Control: resource ID, command ID, length, as Seeed's host tools frame it (`xvf_host.py`,
//!   `respeaker_get_doa.py` L9-L70; pinned in the README); a read sets bit 7 of the command ID and
//!   the next I2C read returns a status byte (0 = done) followed by the value — the XU316
//!   framing (`dsp::xu316`), which the README notes as an assumption for this part. VERSION is
//!   resource 48, command 0, three bytes; any other value reads back what was written, zeros
//!   before that.
//! - xiaozhi-esp32 v2.6.0 (`main/boards/seeed/xiao-esp32s3-respeaker-xvf3800/
//!   xiao_esp32s3_respeaker_xvf3800.cc` L33, L110) only probes the address, then streams 32-bit
//!   stereo I2S: in its default build the ESP32 is the I2S master at 16 kHz and the XMOS runs
//!   Seeed's I2S-slave firmware.
//! - Playback: the ESP32's I2S output goes through to the speaker unchanged. Capture: what the
//!   microphones hear comes back in both slots at 0 dB — a guess standing in for the processing.
//!
//! Guesses (README): the framing; the version answered (2.0.6, an arbitrary value); the XMOS is an
//! I2S slave (the firmware Seeed ships for a 16 kHz host master).
use crate::audio::{AudioChip, Mic, Path, Port, Src};
use crate::audio::air::ANALOG_MIC_SNR_DB;
use esp_periph::i2c::I2cDevice;
use std::collections::HashMap;

pub const ADDRESS: u8 = 0x2c;
pub const RESID_VERSION: u8 = 48;

#[derive(emu_snap::Snap)]
pub struct Xvf3800 {
    values: HashMap<(u8, u8), Vec<u8>>,
    req: Vec<u8>,
    resp: Vec<u8>,
    pos: usize,
}
impl Default for Xvf3800 { fn default() -> Self { Self::new() } }

impl Xvf3800 {
    pub fn new() -> Self { Xvf3800 { values: HashMap::new(), req: Vec::new(), resp: Vec::new(), pos: 0 } }
    fn request(&mut self) {
        let r = std::mem::take(&mut self.req);
        if r.len() < 3 { return; }
        let (resid, cmd, n) = (r[0], r[1], r[2] as usize);
        if cmd & 0x80 != 0 {
            let id = cmd & 0x7f;
            let mut data = match (resid, id) {
                (RESID_VERSION, 0) => vec![2, 0, 6],
                _ => self.values.get(&(resid, id)).cloned().unwrap_or_default(),
            };
            if data.len() < n.saturating_sub(1) { data.resize(n - 1, 0); }
            self.resp = std::iter::once(0).chain(data).collect();
            self.pos = 0;
        } else {
            self.values.insert((resid, cmd), r[3..].iter().copied().take(n).collect());
        }
    }
}

impl I2cDevice for Xvf3800 {
    fn start(&mut self, read: bool) -> bool { if !read { self.req.clear(); } true }
    fn write(&mut self, b: u8) -> bool { self.req.push(b); true }
    fn read(&mut self) -> u8 { let v = self.resp.get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
    fn stop(&mut self) { if !self.req.is_empty() { self.request(); } }
}

impl AudioChip for Xvf3800 {
    fn playback(&self) -> Path { Path { on: true, muted: false, gain_db: [0.0; 2], route: [Src::Left, Src::Right], port: Port::I2S16 } }
    fn capture(&self) -> Path { Path { on: true, muted: false, gain_db: [0.0; 2], route: [Src::Mix, Src::Mix], port: Port::I2S16 } }
    /// **Guess**: the chip's gain control brings its microphones to full scale at 94 dB SPL, their
    /// noise with them; what its noise suppression takes away is not modelled.
    fn microphone(&self) -> Mic { Mic::digital(0.0, ANALOG_MIC_SNR_DB) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(c: &mut Xvf3800, bytes: &[u8]) { c.start(false); for &b in bytes { c.write(b); } c.stop(); }
    fn read(c: &mut Xvf3800, n: usize) -> Vec<u8> { c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    /// xiaozhi's probe (an address-only write), then the host tool's VERSION read.
    #[test]
    fn probe_and_version() {
        let mut c = Xvf3800::new();
        assert!(c.start(false));
        c.stop();
        write(&mut c, &[48, 0x80, 4]);
        assert_eq!(read(&mut c, 4), vec![0, 2, 0, 6]);
        write(&mut c, &[33, 1, 1, 5]);
        write(&mut c, &[33, 0x81, 2]);
        assert_eq!(read(&mut c, 2), vec![0, 5]);
        assert!(c.capture().on && c.playback().on);
    }
}
