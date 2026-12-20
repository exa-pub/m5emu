//! I2S of the ESP32-S3 (`soc/esp32s3/register/soc/i2s_reg.h`, `hal/i2s_ll.h`): the clock trees
//! that set the frame rates, the sample sink the SoC's DMA pump fills from TX, and the RX side
//! that turns what the board drives on the data input into DMA data: standard and TDM slots,
//! and PDM, which the receiver's PDM-to-PCM filter delivers as PCM at its decimated rate.
//!
//! Later chips keep the block but moved fields (`I2sLayout`): the C5, P4 and S31 have each
//! direction's BCK divider in TX_CONF / RX_CONF [26:21], CONF1 holds WS_WIDTH [8:0], BITS_MOD
//! [18:14], HALF_SAMPLE_BITS [26:19] (8 bits), TDM_CHAN_BITS [31:27], MONO is bit 6 of CONF,
//! and PDM-to-PCM has a register of its own (ESP-IDF 2ef4b3a9 `components/soc/<chip>/register/
//! soc/i2s_struct.h`; the C6 keeps the S3's layout).
//!
//! And for every SoC, what the board needs to know of the I2S clocks on the pins (`I2sPins`).
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

/// Where an I2S block keeps its frame geometry (see the module).
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum I2sLayout {
    /// The S3's (and the C3's and C6's)
    S3,
    /// The C5's, P4's and S31's; `pdm2pcm` is the offset of RX_PDM2PCM_CONF (PDM2PCM_EN 19,
    /// SINC_DSR_16_EN 20), on chips whose receiver has the filter (P4 0x48, S31 0x4C)
    Moved { pdm2pcm: Option<u32> },
}

#[derive(emu_snap::Snap)]
pub struct I2s {
    pub rx_conf: u32, pub tx_conf: u32, pub int_raw: u32, pub int_ena: u32,
    ram: RegRam,
    /// TX_CONF1 (0x2c: data/slot/frame widths, BCK divider), TX_CLKM_CONF (0x34: source, integer MCLK divider),
    /// TX_CLKM_DIV_CONF (0x3c: fractional MCLK divider x/y/z/yn1), TX_TDM_CTRL (0x54: slot count)
    pub tx_conf1: u32, pub tx_clkm_conf: u32, pub tx_clkm_div_conf: u32, pub tx_tdm_ctrl: u32,
    /// frame rate on the wire, derived from the clock registers exactly as the silicon divides
    /// its source clock; 44.1 kHz until firmware programs the clock
    pub sample_rate: u32,
    pub bytes_per_frame: u32,
    acc: u64,
    /// what left the transmitter after the board's parts on its data line made of it, one
    /// sample a frame (the first slot), until the host takes it (`take_host_audio`)
    pub pcm: Vec<i16>,
    pub frames_out: u64,
    pub tx_started_log: bool,
    cpu_hz: u64,
    /// RX_CONF1 (0x28), RX_CLKM_CONF (0x30), RX_CLKM_DIV_CONF (0x38), RX_TDM_CTRL (0x50)
    pub rx_conf1: u32, pub rx_clkm_conf: u32, pub rx_clkm_div_conf: u32, pub rx_tdm_ctrl: u32,
    rx_acc: u64,
    pub frames_in: u64,
    pub layout: I2sLayout,
}
impl I2s {
    pub fn new(cpu_hz: u64) -> Self { let mut i = Self::blank(cpu_hz); i.ram.write(0x64, 0x40); i }   // RXEOF_NUM resets to 64
    /// A block with the C5's / P4's / S31's layout, at its reset values: CONF with MONO_FST_VLD,
    /// PCM_BYPASS, MSB_SHIFT, LEFT_ALIGN and BCK_DIV_NUM 6 (TX also STOP_EN and BCK_NO_DLY, RX
    /// PCM_CONF 1), CONF1 with BITS_MOD, HALF_SAMPLE_BITS and TDM_CHAN_BITS 15.
    pub fn moved(cpu_hz: u64, pdm2pcm: Option<u32>) -> Self {
        let mut i = Self::new(cpu_hz);
        i.layout = I2sLayout::Moved { pdm2pcm };
        let conf = (1 << 9) | (1 << 12) | (1 << 13) | (1 << 15) | (6 << 21);
        let conf1 = (15 << 14) | (15 << 19) | (15 << 27);
        (i.tx_conf, i.rx_conf, i.tx_conf1, i.rx_conf1) = (conf | (1 << 4) | (1 << 14), conf | (1 << 10), conf1, conf1);
        i.ram.write(0x2c, conf1);
        i.update_rate();
        i
    }
    fn moved_layout(&self) -> bool { self.layout != I2sLayout::S3 }
    /// BCK divider + 1, data bits, half-frame bits (HALF_SAMPLE_BITS + 1) and the MONO bit of a
    /// direction's CONF and CONF1.
    fn geometry(&self, conf: u32, conf1: u32) -> (u64, u32, u64, bool) {
        if self.moved_layout() {
            (((conf >> 21) & 0x3f) as u64 + 1, ((conf1 >> 14) & 0x1f) + 1, ((conf1 >> 19) & 0xff) as u64 + 1, conf & (1 << 6) != 0)
        } else {
            (((conf1 >> 7) & 0x3f) as u64 + 1, ((conf1 >> 13) & 0x1f) + 1, ((conf1 >> 18) & 0x3f) as u64 + 1, conf & (1 << 5) != 0)
        }
    }
    fn blank(cpu_hz: u64) -> Self { I2s { cpu_hz, rx_conf: 0, tx_conf: 0, int_raw: 0, int_ena: 0, ram: RegRam::new(), tx_conf1: 0, tx_clkm_conf: 0, tx_clkm_div_conf: 0, tx_tdm_ctrl: 0xffff, sample_rate: 44100, bytes_per_frame: 1, acc: 0, pcm: Vec::new(), frames_out: 0, tx_started_log: false,
        // reset values: RX_CONF1 BCK_DIV 6, BITS_MOD and HALF_SAMPLE_BITS and TDM_CHAN_BITS 15, MSB_SHIFT; RX_CLKM_CONF DIV_NUM 2; RX_TDM_CTRL slot 0..15 enabled
        rx_conf1: 0x2f3c_6300, rx_clkm_conf: 2, rx_clkm_div_conf: 0x200, rx_tdm_ctrl: 0xffff, rx_acc: 0, frames_in: 0, layout: I2sLayout::S3 } }
    pub fn tx_running(&self) -> bool { self.tx_conf & (1 << 2) != 0 }
    /// Packed DMA sample width, independent of padding in the wire's time slots.
    pub fn sample_bytes(&self) -> usize { self.geometry(self.tx_conf, self.tx_conf1).1.div_ceil(8) as usize }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0xc => self.int_raw, 0x10 => self.int_raw & self.int_ena, 0x14 => self.int_ena,
            0x20 => self.rx_conf & !(1 << 8) & !3, 0x24 => self.tx_conf & !(1 << 8) & !3,   // update/reset bits self-clear
            0x6c => if self.tx_running() { 0 } else { 1 },                                   // STATE: tx_idle
            0x54 => self.tx_tdm_ctrl,
            0x28 => self.rx_conf1, 0x30 => self.rx_clkm_conf, 0x38 => self.rx_clkm_div_conf, 0x50 => self.rx_tdm_ctrl,
            0x80 => 0x2003070,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x14 => self.int_ena = v, 0x18 => self.int_raw &= !v,
            0x20 => { if v & 3 != 0 { self.rx_acc = 0; } self.rx_conf = v; }
            0x24 => { self.tx_conf = v; self.update_rate(); }
            0x28 => self.rx_conf1 = v, 0x30 => self.rx_clkm_conf = v, 0x38 => self.rx_clkm_div_conf = v, 0x50 => self.rx_tdm_ctrl = v,
            0x2c => { self.tx_conf1 = v; self.ram.write(off, v); self.update_rate(); }
            0x34 => { self.tx_clkm_conf = v; self.ram.write(off, v); self.update_rate(); }
            0x3c => { self.tx_clkm_div_conf = v; self.ram.write(off, v); self.update_rate(); }
            0x54 => { self.tx_tdm_ctrl = v; self.ram.write(off, v); self.update_rate(); }
            _ => self.ram.fallback_write(off, v),
        }
    }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    /// The TX frame rate the clock tree produces:
    ///   MCLK = src / (div_num + b/a)   with b/a recovered from the x/y/z/yn1 fields the way
    ///                                  `i2s_ll_tx_set_mclk` encodes them (b = z, a = (x+1)·z + y;
    ///                                  with yn1 the fraction is 1 − b/a)
    ///   BCK  = MCLK / (bck_div_num + 1)
    ///   fs   = BCK / (2 · (half_sample_bits + 1))
    /// Returns None while the clock is off or unprogrammed, so the default stays in force.
    pub fn derive_rate(&self) -> Option<u32> {
        let (bck, _, half, _) = self.geometry(self.tx_conf, self.tx_conf1);
        Self::rate(self.tx_clkm_conf, self.tx_clkm_div_conf, bck, 2 * half)
    }
    /// The frame rate a clock tree (CLKM_CONF, CLKM_DIV_CONF, the BCK divider + 1 `bck`) makes
    /// of `frame_bits` bit clocks a frame. WS_WIDTH controls the WS pulse, not the frame
    /// duration: IDF programs HALF_SAMPLE_BITS = slot_bits * total_slots / 2 - 1 for standard and TDM.
    fn rate(c: u32, d: u32, bck: u64, frame_bits: u64) -> Option<u32> {
        if c & (1 << 26) == 0 { return None; }                                   // CLK_ACTIVE
        let src: u64 = match (c >> 27) & 3 { 0 => 40_000_000, 1 => 240_000_000, 2 => 160_000_000, _ => return None };   // XTAL / PLL240M / PLL160M / external
        let n = (c & 0xff) as u64;
        if n == 0 { return None; }
        let (z, y, x, yn1) = ((d & 0x1ff) as u64, ((d >> 9) & 0x1ff) as u64, ((d >> 18) & 0x1ff) as u64, d & (1 << 27) != 0);
        let (a, b) = if z == 0 { (1, 0) } else { let a = (x + 1) * z + y; (a, if yn1 { a - z } else { z }) };
        let denom = (n * a + b) * bck * frame_bits;
        if denom == 0 { return None; }
        let fs = (src * a + denom / 2) / denom;
        if !(1_000..=400_000).contains(&fs) { return None; }
        Some(fs as u32)
    }

    /// A side's setup as the board sees it on the pins: PDM (TX_CONF / RX_CONF PDM_EN, bit 20),
    /// slave (SLAVE_MOD, bit 3), loopback (TX_CONF SIG_LOOPBACK, bit 27, or 30 in the moved
    /// layout, with the other side a master; `soc/<chip>/register/soc/i2s_struct.h`), its frame
    /// rate and bit clock (in PDM receive the PDM clock: 64 or 128 a frame).
    pub fn side(&self, tx: bool) -> I2sSide {
        let shared = self.tx_conf & (1 << if self.moved_layout() { 30 } else { 27 }) != 0;
        let slave = |conf: u32| conf & (1 << 3) != 0;
        if tx {
            let frame_bits = 2 * self.geometry(self.tx_conf, self.tx_conf1).2 as u32;
            I2sSide { pdm: self.tx_conf & (1 << 20) != 0, slave: slave(self.tx_conf), loopback: shared && !slave(self.rx_conf), rate: self.sample_rate, bck_hz: self.sample_rate.saturating_mul(frame_bits) }
        } else {
            let frame_bits = match self.rx_pdm_filter() { Some(true) => 128, Some(false) => 64, None => 2 * self.geometry(self.rx_conf, self.rx_conf1).2 as u32 };
            let rate = self.rx_rate();
            I2sSide { pdm: self.rx_pdm(), slave: slave(self.rx_conf), loopback: shared && !slave(self.tx_conf), rate, bck_hz: rate.saturating_mul(frame_bits) }
        }
    }

    // ------------------------------------------------------------------ receive
    pub fn rx_running(&self) -> bool { self.rx_conf & (1 << 2) != 0 }
    /// PDM receive with the PDM-to-PCM filter (RX_PDM_EN, RX_PDM2PCM_EN), and whether the
    /// filter's 16x sinc stage is on (RX_PDM_SINC_DSR_16_EN).
    fn rx_pdm(&self) -> bool { self.rx_pdm_filter().is_some() }
    fn rx_pdm_filter(&self) -> Option<bool> {
        match self.layout {
            I2sLayout::S3 => (self.rx_conf & (3 << 20) == 3 << 20).then_some(self.rx_conf & (1 << 22) != 0),
            I2sLayout::Moved { pdm2pcm: Some(off) } => {
                let f = self.ram.read(off);
                (self.rx_conf & (1 << 20) != 0 && f & (1 << 19) != 0).then_some(f & (1 << 20) != 0)
            }
            // a receiver without the filter takes PDM raw, which is not modelled: standard frames
            I2sLayout::Moved { pdm2pcm: None } => None,
        }
    }
    /// The receive frame rate. In PDM the bit clock is the PDM clock, and the filter decimates
    /// it by 64, or by 128 with RX_PDM_SINC_DSR_16_EN (`i2s_pdm_rx_calculate_clock`:
    /// bclk = rate × I2S_LL_PDM_BCK_FACTOR (64) × 2 for the 16× sinc stage).
    pub fn rx_rate(&self) -> u32 {
        let (bck, _, half, _) = self.geometry(self.rx_conf, self.rx_conf1);
        let frame_bits = match self.rx_pdm_filter() { Some(true) => 128, Some(false) => 64, None => 2 * half };
        Self::rate(self.rx_clkm_conf, self.rx_clkm_div_conf, bck, frame_bits).unwrap_or(16_000)
    }
    /// Slots in a frame on the wire (RX_TDM_TOT_CHAN_NUM + 1; one in PDM).
    pub fn rx_slots(&self) -> u8 { if self.rx_pdm() { 1 } else { (((self.rx_tdm_ctrl >> 16) & 0xf) + 1) as u8 } }
    /// Bytes a sample takes in memory: RX_BITS_MOD + 1 bits, 24 of them filled to 32 with RX_24_FILL_EN.
    pub fn rx_sample_bytes(&self) -> usize {
        let bits = self.geometry(self.rx_conf, self.rx_conf1).1;
        if bits == 24 && self.rx_conf & (1 << 16) != 0 { 4 } else { bits.div_ceil(8) as usize }
    }
    /// CPU cycles until the next received frame is due (`rx_frames_due`), while receiving.
    pub fn cycles_until_rx_frame(&self) -> Option<u64> {
        let rate = self.rx_rate() as u64;
        (self.rx_running() && rate != 0).then(|| self.cpu_hz.saturating_sub(self.rx_acc).div_ceil(rate))
    }
    /// CPU cycles until the next transmitted frame is due (`frames_due`), while transmitting.
    pub fn cycles_until_tx_frame(&self) -> Option<u64> {
        let rate = self.sample_rate as u64;
        (self.tx_running() && rate != 0).then(|| self.cpu_hz.saturating_sub(self.acc).div_ceil(rate))
    }
    /// Frames due after `cycles` CPU cycles at the receive rate.
    pub fn rx_frames_due(&mut self, cycles: u64) -> u32 {
        if !self.rx_running() { self.rx_acc = 0; return 0; }
        self.rx_acc += cycles * self.rx_rate() as u64;
        let n = (self.rx_acc / self.cpu_hz) as u32;
        self.rx_acc %= self.cpu_hz;
        n
    }
    /// DMA data for received frames: `wire` holds `rx_slots()` interleaved samples a frame. The
    /// enabled slots (RX_TDM_CHANn_EN) go to memory in order, or only the first one in mono
    /// (RX_MONO), each sample left-aligned in its little-endian word as the receiver puts it.
    pub fn rx_pack(&mut self, wire: &[i16]) -> Vec<u8> {
        let slots = self.rx_slots() as usize;
        let mono = self.geometry(self.rx_conf, self.rx_conf1).3;
        let enabled: Vec<usize> = (0..slots).filter(|&n| self.rx_pdm() || self.rx_tdm_ctrl & (1 << n) != 0).take(if mono { 1 } else { slots }).collect();
        let bytes = self.rx_sample_bytes();
        let mut out = Vec::with_capacity(wire.len() / slots.max(1) * enabled.len() * bytes);
        for frame in wire.chunks_exact(slots.max(1)) {
            for &n in &enabled {
                let v = (frame[n] as i32) << 16;
                out.extend_from_slice(&v.to_le_bytes()[4 - bytes..]);
            }
            self.frames_in += 1;
        }
        out
    }
    /// Bytes after which the receiver marks a DMA descriptor EOF (RXEOF_NUM, a byte count in
    /// ESP-IDF's `i2s_ll_rx_set_eof_num`).
    pub fn rx_eof_bytes(&self) -> u32 { self.ram.read(0x64) & 0xfff }

    fn update_rate(&mut self) {
        if let Some(fs) = self.derive_rate() { self.sample_rate = fs; }
        let slots = ((self.tx_tdm_ctrl >> 16) & 0xf) + 1;
        let active = (self.tx_tdm_ctrl & ((1 << slots) - 1)).count_ones();
        // SKIP_MSK consumes DMA data for inactive slots too. Otherwise only
        // enabled slots have data; mono reuses one sample across the frame.
        let dma_slots = if self.geometry(self.tx_conf, self.tx_conf1).3 { u32::from(active != 0) }
            else if self.tx_tdm_ctrl & (1 << 20) != 0 { slots } else { active };
        self.bytes_per_frame = self.sample_bytes() as u32 * dma_slots;
    }
    /// Samples that left the transmitter (`frame_samples`, after what the board made of them):
    /// counted, and kept for the host. A run that no host drains keeps the last 2^19.
    pub fn sent(&mut self, samples: &[i16]) {
        self.frames_out += samples.len() as u64;
        self.pcm.extend_from_slice(samples);
        if self.pcm.len() > PCM_KEPT << 1 { let n = self.pcm.len() - PCM_KEPT; self.pcm.drain(..n); }
    }
    /// Number of frames due after `cycles` CPU cycles at the configured sample rate.
    pub fn frames_due(&mut self, cycles: u64) -> u32 {
        if !self.tx_running() { self.acc = 0; return 0; }
        self.acc += cycles * self.sample_rate as u64;
        let n = (self.acc / self.cpu_hz) as u32;
        self.acc %= self.cpu_hz;
        n
    }
}

impl Device for I2s {
    fn read(&mut self, off: u32) -> u32 { I2s::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { I2s::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
}

/// Samples of `I2s::pcm` a run that no host drains keeps at least.
const PCM_KEPT: usize = 1 << 19;

/// The sound for the host's speaker since the last call (`esp_soc::SocBus::take_audio`): what
/// the transmitter that has sent the most frames sent, one channel at its frame rate. The
/// others' samples are dropped, so that a port that starts playing later starts afresh.
pub fn take_host_audio<'a>(ports: impl IntoIterator<Item = &'a mut I2s>) -> Option<(Vec<i16>, u32, u8)> {
    let mut busiest: Option<&mut I2s> = None;
    for p in ports {
        match &mut busiest {
            Some(b) if b.frames_out >= p.frames_out => p.pcm.clear(),
            _ => { if let Some(b) = busiest.take() { b.pcm.clear(); } busiest = Some(p); }
        }
    }
    let b = busiest?;
    (!b.pcm.is_empty()).then(|| (std::mem::take(&mut b.pcm), b.sample_rate, 1))
}

/// What the board hears of TX frames as the DMA delivered them: of each whole frame of `bpf`
/// bytes, the first slot's sample as 16 bits (its top two bytes, little-endian; an 8-bit sample
/// shifted up). A sample wider than the frame, which a firmware can configure between computing
/// the frame and sending it, is read within the frame.
pub fn frame_samples(bytes: &[u8], bpf: usize, sample_bytes: usize) -> Vec<i16> {
    if bpf == 0 { return Vec::new(); }
    bytes.chunks_exact(bpf).map(|f| match sample_bytes.min(bpf) {
        0 | 1 => (f[0] as i8 as i16) << 8,
        n => i16::from_le_bytes([f[n - 2], f[n - 1]]),
    }).collect()
}

// ------------------------------------------------------------------ the clocks on the pins

/// Which clock of an I2S unit a pin carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum I2sClockKind { Bck, Ws }

/// An I2S clock on a pin: the unit and side (`tx`) whose clock signal the GPIO matrix routes
/// to the pin's output, and what is on the wire. In PDM mode the side's WS signal carries the
/// PDM clock (ESP-IDF routes a PDM microphone's clock to the WS signal, `i2s_pdm_rx_set_gpio`
/// in [i2s_pdm.c](https://github.com/espressif/esp-idf/blob/67c1de1eebe095d554d281952fde63c16ee2dca0/components/esp_driver_i2s/i2s_pdm.c#L428-L439)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct I2sClock {
    pub unit: u8,
    pub tx: bool,
    pub kind: I2sClockKind,
    /// the side is in PDM mode
    pub pdm: bool,
    /// the side's frame rate (in PDM, the PCM rate its filter makes)
    pub rate: u32,
    /// the signal's frequency on the pin
    pub hz: u32,
}

/// One side of an I2S unit as its registers set it up: PDM or not, slave (its clocks come from
/// the pins) or master, `loopback` (the unit's sides share one WS and BCK and this one, a slave,
/// takes the other side's, a master's, inside the unit), its frame rate, its bit clock (in PDM
/// the PDM clock).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct I2sSide { pub pdm: bool, pub slave: bool, pub loopback: bool, pub rate: u32, pub bck_hz: u32 }

/// What the board needs to know besides the data of an I2S transfer
/// (`esp_soc::board::BoardModel::i2s_pins`): the side that moves it (`unit`, `tx`, its setup) and every pin that carries an I2S clock now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct I2sPins { pub unit: u8, pub tx: bool, pub side: I2sSide, pub clocks: Vec<(u8, I2sClock)> }

impl I2sPins {
    /// The pins of a transfer by side `tx` of `unit`: `out_sel(pin)` is the signal the output
    /// select of each of `pins` pins names (`GPIO_FUNCn_OUT_SEL`), `signals` the SoC's I2S clock
    /// signals as (signal, unit, transmit side, kind) from its `gpio_sig_map.h`, `side(unit, tx)`
    /// a side's setup. Only master sides drive their clock signals out.
    pub fn of(unit: u8, tx: bool, pins: u8, out_sel: impl Fn(u8) -> u32, signals: &[(u32, u8, bool, I2sClockKind)], side: impl Fn(u8, bool) -> I2sSide) -> Self {
        let mut clocks = Vec::new();
        for pin in 0..pins {
            let sig = out_sel(pin);
            let Some(&(_, u, t, kind)) = signals.iter().find(|s| s.0 == sig) else { continue };
            let s = side(u, t);
            if s.slave { continue; }
            let hz = match kind { I2sClockKind::Bck => s.bck_hz, I2sClockKind::Ws if s.pdm => s.bck_hz, I2sClockKind::Ws => s.rate };
            clocks.push((pin, I2sClock { unit: u, tx: t, kind, pdm: s.pdm, rate: s.rate, hz }));
        }
        I2sPins { unit, tx, side: side(unit, tx), clocks }
    }
    /// The clock on `pin`, if one is.
    pub fn on(&self, pin: u8) -> Option<I2sClock> { self.clocks.iter().find(|c| c.0 == pin).map(|c| c.1) }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn sides_and_the_clocks_on_the_pins() {
        let mut i = I2s::new(240_000_000);
        i.write(0x20, 3 << 20);                                   // RX: PDM with the PDM-to-PCM filter
        i.write(0x24, (1 << 27) | (1 << 3));                      // TX: slave, SIG_LOOPBACK
        let (rx, tx) = (i.side(false), i.side(true));
        assert!(rx.pdm && !rx.slave && !rx.loopback);
        assert_eq!(rx.bck_hz, rx.rate * 64, "the PDM clock is 64 a frame");
        assert!(tx.slave && tx.loopback, "the slave transmitter takes the receiver's clocks");
        // pin 4 carries the receiver's WS, pin 5 the slave transmitter's BCK, which it does not drive
        let sel = |p: u8| match p { 4 => 27, 5 => 22, _ => 0x100 };
        let signals = [(22, 0, true, I2sClockKind::Bck), (27, 0, false, I2sClockKind::Ws)];
        let pins = I2sPins::of(0, false, 8, sel, &signals, |_, t| i.side(t));
        assert_eq!(pins.clocks.len(), 1);
        assert_eq!(pins.on(4).map(|c| (c.kind, c.pdm, c.hz)), Some((I2sClockKind::Ws, true, rx.bck_hz)));
    }

    #[test]
    fn samples_of_frames() {
        assert_eq!(super::frame_samples(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2), [0x0201, 0x0605]);
        assert_eq!(super::frame_samples(&[0x80, 0, 0x7f], 1, 1), [-0x8000, 0, 0x7f00]);
        assert_eq!(super::frame_samples(&[1, 2, 3], 2, 4), [0x0201], "a sample wider than its frame stays inside it");
        assert!(super::frame_samples(&[1], 0, 2).is_empty());
    }

    /// The P4's layout: the BCK divider in TX_CONF / RX_CONF, the widths one bit up in CONF1;
    /// 160 MHz / 40 / 8 = 500 kHz BCK, 16-bit slots, two of them: 15625 frames a second.
    #[test]
    fn the_moved_layout_reads_its_own_fields() {
        let mut i = super::I2s::moved(240_000_000, Some(0x48));
        assert_eq!((i.read(0x24) >> 21 & 0x3f, i.read(0x28) >> 14 & 0x1f), (6, 15), "reset values");
        i.write(0x34, (1 << 26) | (2 << 27) | 40);
        i.write(0x2c, (15 << 14) | (15 << 19));
        i.write(0x24, (7 << 21) | (1 << 6));
        assert_eq!((i.sample_rate, i.sample_bytes(), i.bytes_per_frame), (15_625, 2, 2), "mono is bit 6");
        i.write(0x30, (1 << 26) | (2 << 27) | 40);
        i.write(0x28, (31 << 14) | (15 << 19));
        i.write(0x20, 7 << 21);
        assert_eq!((i.rx_rate(), i.rx_sample_bytes()), (15_625, 4));
        // PDM with the filter: PDM_EN in RX_CONF, PDM2PCM_EN in its own register; 64 BCK a frame
        i.write(0x20, (7 << 21) | (1 << 20));
        assert_eq!(i.rx_rate(), 15_625, "PDM_EN alone");
        i.write(0x48, 1 << 19);
        assert_eq!(i.rx_rate(), 7_813);
    }

    #[test]
    fn the_host_hears_the_busiest_transmitter_once() {
        let (mut a, mut b) = (super::I2s::new(240_000_000), super::I2s::new(240_000_000));
        a.sent(&[1, 2]);
        b.sent(&[7, 8, 9]);
        b.sample_rate = 16_000;
        assert_eq!(super::take_host_audio([&mut a, &mut b]), Some((vec![7, 8, 9], 16_000, 1)));
        assert!(a.pcm.is_empty(), "the quieter port's samples are dropped");
        assert_eq!(super::take_host_audio([&mut a, &mut b]), None, "taken once");
        assert_eq!((a.frames_out, b.frames_out), (2, 3));
    }
}
