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
//!   unless muted. The XMOS takes that signal, decimated to 16 kHz, as its echo canceller's
//!   reference ([voice-kit-xmos-firmware v1.3.1 `main.c` L122-L143][vk];
//!   [Satellite1-XMOS v1.1.0 `main.c` L54-L112][s1]).
//! - Capture: both slots carry the microphones after that echo canceller, slot 0 after AGC and
//!   slot 1 after noise suppression ([vk] L147-L217, ESPHome `voice_kit` sets the stages AGC and
//!   NS; [s1] L186-L244). Neither slot ever carries the reference or the speaker signal, so the
//!   board feeds no playback back into the capture (`loopback = false`): with no acoustic path
//!   from the page's speaker to its microphone, the cancelled echo is none and what the
//!   microphones hear comes back at a fixed gain of 0 dB in both slots — a guess standing in for
//!   the noise suppression and AGC.
//!
//! [vk]: https://github.com/esphome/voice-kit-xmos-firmware/blob/1a1df7c2b3e578431b1550a8defe8ae2c8b54d93/src/ffva/src/main.c
//! [s1]: https://github.com/FutureProofHomes/Satellite1-XMOS/blob/758ebcc14380ce9b51e0edf817ea7a983771f5ea/satellite-xmos-firmware/src/main.c
//! - The XMOS drives the I2S clocks (the ESP32 is the I2S slave on these boards); the model
//!   takes the rate the ESP32's controller is set up for.
//! - Held in reset (its reset line high, as ESPHome pulses it), it answers nothing and passes
//!   no sound; out of reset it is ready at once (the firmware boots in about a second).
//!
//! - SPI control, as FutureProofHomes' Satellite1 XMOS firmware offers it to the ESP32-S3 (the
//!   host side is Satellite1-ESPHome v0.2.2-beta.2 `satellite1.h`, `satellite1.cpp` `transfer`,
//!   `check_for_xmos_`, `sat_gpio.cpp`; pinned in the README): every full-duplex frame the host
//!   sends is `resid, cmd, len, payload…`, padded so that the device can shift out its status
//!   report at the same time, `1, 0` then ten status bytes (device status 1 = ready, GPIO ports
//!   in A, in B and out A). A read command (bit 7 set) is answered in the next frame with
//!   `23, 0, payload…` (`len - 1` bytes): resource 0 command 80h the control protocol version
//!   (11h), 81h the last command's status (0); resource 240 GET_VERSION (88) the five version
//!   bytes, GET_FLASH_SERIAL (90) eight serial bytes, GET_IMAGE_STATUS (91) no upgrade image.
//!   Resource 221 SET_PIN (2) with `pin, value` sets a pin of output port A. Port in A carries the
//!   Up and Down keys (bits 0 and 2, high when released) and the mute switch (bit 3, set when
//!   muted), `buttons.yaml` and `satellite1.cpp`. Guesses: the flash serial (zero bytes but the
//!   last, 1), that the device is never busy (7) and that unknown reads answer zeros.
//!
//! Not modelled: firmware updates over DFU (DNLOAD blocks are accepted and dropped, the
//! version stays), the pipeline stages' effect, the VNR value.
use crate::audio::{AudioChip, Mic, Path, Port, Src};
use crate::audio::air::ANALOG_MIC_SNR_DB;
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
    /// SPI control (Satellite1): the five version bytes, and what the next frame shifts out
    spi_version: Option<[u8; 5]>,
    spi_out: Vec<u8>,
    /// GPIO ports in A, in B, out A
    ports: [u8; 3],
}

/// SPI control: the control resource's id, status bytes, the protocol version
const SPI_CNTRL_ID: u8 = 1;
const SPI_PAYLOAD_AVAILABLE: u8 = 23;
const SPI_PROTOCOL_VERSION: u8 = 0x11;
const SPI_STATUS_LEN: usize = 10;
pub const RESID_GPIO_OUT_A: u8 = 221;
/// Port in A's pins: the Up and Down keys (released high) and the mute switch (set when muted).
pub const PORT_A_UP: u8 = 1 << 0;
pub const PORT_A_DOWN: u8 = 1 << 2;
pub const PORT_A_MUTE: u8 = 1 << 3;

impl Xu316 {
    pub fn new(version: [u8; 3]) -> Self {
        Xu316 { version, in_reset: false, values: HashMap::new(), req: Vec::new(), resp: Vec::new(), pos: 0, mic_muted: false,
                spi_version: None, spi_out: Vec::new(), ports: [PORT_A_UP | PORT_A_DOWN, 0, 0] }
    }
    /// The XMOS with the Satellite1 firmware: controlled over SPI, reporting `version`
    /// (major, minor, patch, pre-release kind, pre-release number).
    pub fn with_spi_control(version: [u8; 5]) -> Self {
        Xu316 { spi_version: Some(version), ..Xu316::new([version[0], version[1], version[2]]) }
    }
    /// A key on port in A pressed (`mask` one of the `PORT_A_*` keys).
    pub fn set_port_key(&mut self, mask: u8, down: bool) { if down { self.ports[0] &= !mask } else { self.ports[0] |= mask } }
    pub fn port_out_a(&self) -> u8 { self.ports[2] }
    fn spi_status(&self) -> Vec<u8> {
        let mut v = vec![SPI_CNTRL_ID, 0, 1, self.ports[0] | if self.mic_muted { PORT_A_MUTE } else { 0 }, self.ports[1], self.ports[2]];
        v.resize(2 + SPI_STATUS_LEN, 0);
        v
    }
    fn spi_frame(&mut self, rx: &[u8]) {
        if rx.len() < 3 { return; }
        let (resid, cmd, n) = (rx[0], rx[1], rx[2] as usize);
        let payload = &rx[3..rx.len().min(3 + n)];
        if cmd & 0x80 != 0 {
            let data: Vec<u8> = match (resid, cmd & 0x7f) {
                (0, 0) => vec![SPI_PROTOCOL_VERSION],
                (RESID_DFU, DFU_GETVERSION) => self.spi_version.unwrap_or_default().to_vec(),
                (RESID_DFU, 90) => vec![0, 0, 0, 0, 0, 0, 0, 1],
                _ => self.values.get(&(resid, cmd & 0x7f)).cloned().unwrap_or_default(),
            };
            let mut out = vec![SPI_PAYLOAD_AVAILABLE, 0];
            out.extend(data);
            out.resize(2 + n.saturating_sub(1), 0);
            self.spi_out = out;
        } else if resid == RESID_GPIO_OUT_A && cmd == 2 && payload.len() >= 2 && payload[0] < 8 {
            if payload[1] != 0 { self.ports[2] |= 1 << payload[0] } else { self.ports[2] &= !(1 << payload[0]) }
        } else if resid != 0 || cmd != 0 {
            self.values.insert((resid, cmd), payload.to_vec());
        }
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

/// SPI control (the Satellite1 firmware): a frame shifts out the pending answer or the status
/// report while the host's request shifts in.
impl crate::SpiDevice for Xu316 {
    fn transfer(&mut self, tx: &[u8], rx_len: usize, full_duplex: bool) -> Vec<u8> {
        if self.in_reset || self.spi_version.is_none() { return vec![0; if full_duplex { tx.len() } else { rx_len }]; }
        let mut out = if self.spi_out.is_empty() { self.spi_status() } else { std::mem::take(&mut self.spi_out) };
        let len = if full_duplex { tx.len() } else { rx_len };
        out.resize(len, 0);
        self.spi_frame(tx);
        out
    }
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
    /// **Guess**: the chip's gain control brings its microphones to full scale at 94 dB SPL, their
    /// noise with them; what its noise suppression takes away is not modelled.
    fn microphone(&self) -> Mic { Mic::digital(0.0, ANALOG_MIC_SNR_DB) }
    fn set_reset(&mut self, asserted: bool) {
        if asserted && !self.in_reset { self.values.clear(); self.resp.clear(); self.spi_out.clear(); self.ports[2] = 0; }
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

    /// satellite1.cpp: the status request, check_for_xmos_ (control version, GET_VERSION,
    /// GET_FLASH_SERIAL), a SET_PIN on port out A and a key on port in A.
    #[test]
    fn satellite1_spi_control() {
        use crate::SpiDevice;
        let mut c = Xu316::with_spi_control([1, 1, 0, 0, 0]);
        let frame = |c: &mut Xu316, req: &[u8], len: usize| { let mut tx = req.to_vec(); tx.resize(len, 0); c.transfer(&tx, len, true) };
        let st = frame(&mut c, &[0, 0, 0], 12);
        assert_eq!(&st[..4], &[1, 0, 1, PORT_A_UP | PORT_A_DOWN]);
        frame(&mut c, &[0, 0x80, 2], 12);
        assert_eq!(frame(&mut c, &[], 4), vec![23, 0, 0x11, 0]);
        frame(&mut c, &[240, 88 | 0x80, 6], 12);
        assert_eq!(frame(&mut c, &[], 8), vec![23, 0, 1, 1, 0, 0, 0, 0]);
        frame(&mut c, &[221, 2, 2, 3, 1], 12);
        assert_eq!(c.port_out_a(), 1 << 3);
        c.set_port_key(PORT_A_UP, true);
        assert_eq!(frame(&mut c, &[0, 0, 0], 12)[3] & PORT_A_UP, 0);
        c.set_reset(true);
        assert_eq!(frame(&mut c, &[0, 0, 0], 12), vec![0; 12]);
    }
}
