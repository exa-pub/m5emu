//! I2S of the ESP32-S3 (`soc/esp32s3/register/soc/i2s_reg.h`, `hal/i2s_ll.h`): the clock trees
//! that set the frame rates, the sample sink the SoC's DMA pump fills from TX, and the RX side
//! that turns what the board drives on the data input into DMA data: standard and TDM slots,
//! and PDM, which the receiver's PDM-to-PCM filter delivers as PCM at its decimated rate.
//!
//! What the transmitter sends (`tx_frames`) is the frame on the wire, every slot of it: an
//! enabled slot takes the next DMA sample; a disabled one sends the enabled slot's sample with
//! TX_CHAN_EQUAL (which ESP-IDF sets with TX_MONO) and CONF_SINGLE_DATA without it, and with
//! TX_TDM_SKIP_MSK_EN still uses up its DMA sample (`hal/i2s_ll.h`
//! `i2s_ll_tx_enable_mono_mode`, `i2s_ll_tx_set_skip_mask`, `i2s_hal_tdm_set_tx_slot`). In PDM
//! transmit with the PCM-to-PDM filter (TX_PDM_EN, PCM2PDM_CONV_EN) the PDM clock is
//! 64 × Fpcm × TX_PDM_FP / TX_PDM_FS (`i2s_ll_tx_set_pdm_fpfs`), and the data line carries the
//! PCM the DMA gives one 16-bit sample a frame in mono, or a left and a right one in the 32-bit
//! word of a stereo frame (`i2s_hal_pdm_set_tx_slot`); the board hears that PCM at Fpcm, as a
//! PDM DAC's low-pass filter makes it. ESP-IDF 2ef4b3a9: [i2s_hal.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_hal_i2s/i2s_hal.c#L218-L265),
//! [i2s_ll.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_hal_i2s/esp32s3/include/hal/i2s_ll.h#L848-L860),
//! [i2s_pdm.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_driver_i2s/i2s_pdm.c#L35-L58).
//!
//! With TX_START set, STATE.TX_IDLE tells whether there was data for the last frame, which is how
//! software learns that a transfer is over (C5 TRM v1.1, 35.13.1, steps 9 to 11, where TX_START is
//! cleared last; esp-hal e985953b, src/i2s/master/mod.rs `I2sWriteDmaTransfer::is_done`). Then the
//! master stops its clocks with TX_STOP_EN (35.8.1). Under SIG_LOOPBACK a side that is a slave runs
//! only while the other one gives it its clocks.
//!
//! INT_RAW: TX_DONE (1) when the data ran out ("all data in I2S TX FIFO has been sent", C5 TRM v1.1,
//! 35.12). RX_DONE (0) when the receive FIFO (64 x 32 bits, in every TRM's I2S feature list) is full,
//! which it never is while the DMA takes the data: a one-shot read ends with it, a running stream
//! never shows it. It comes at RX_EOF_NUM instead with RX_STOP_MODE 1, or on the chips that have
//! RX_DONE_MODE (C5, S31) with that bit set. The sources:
//! - Chips: with RX_STOP_MODE 2 and RX_EOF_NUM at 4094 (65534 on the C5 and S31) esp-hal ends a
//!   blocking read of 512 bytes, which holds no EOF, on RX_DONE; the test passes on a real C3, C5, C6,
//!   P4, S3 and S31 ([`pdm_rx_init_and_read`](https://github.com/esp-rs/esp-hal/blob/e985953ba69e9c3f10d237aa27df217d6da9bc7b/hil-test/src/bin/i2s.rs#L1758-L1785),
//!   [run](https://github.com/esp-rs/esp-hal/actions/runs/45809831340)).
//! - ESP-IDF on the ETM event of the same name: "If rx_stop_mode = 1, this event will trigger when
//!   DMA in_suc_eof", "= 2 ... when RX FIFO is full" ([i2s_types.h](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/esp_hal_i2s/include/hal/i2s_types.h#L230-L236));
//!   the TRMs of the C3, S3, C6 and P4 say only "when receiving data is completed".
//! - RX_DONE_MODE: "1: ... when in_suc_eof is 1. 0: ... when RX FIFO is full" ([i2s_struct.h](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/soc/esp32c5/register/soc/i2s_struct.h#L177-L181),
//!   and the register's description in the C5 TRM). Section 35.12 of that TRM has the two the other
//!   way round, which the test on the C5 refutes.
//!
//! RX_STOP_MODE suspends reception until RX_RESET or a new RX_START: 1 at RX_EOF_NUM, 2 at a full
//! FIFO (C5 TRM 35.8.2). The hung interrupts are not modelled.
//!
//! Known discrepancies: RX_DONE at a full FIFO with RX_STOP_MODE 0 is a guess (i2s_types.h names the
//! end of the DMA's list, the C5 TRM's ETM event none at all); what waits in a full FIFO is lost when
//! the DMA starts again; the DMA's own FIFO adds nothing to the time until it is full;
//! a frame the DMA has nothing for is sent as nothing, where without TX_STOP_EN
//! the last one is repeated; a receiver looped back takes the slots by number, whatever the two
//! sides' data widths; what a disabled slot sends of the 32-bit CONF_SINGLE_DATA is taken as
//! its upper half (a guess; ESP-IDF leaves it 0); raw PDM transmit (without the filter) is
//! taken as standard frames.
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
    /// The C5's, P4's and S31's; `pcm2pdm` is the offset of TX_PCM2PDM_CONF (C5 and S31 0x44,
    /// P4 0x40; TX_PCM2PDM_CONF1 follows it), `pdm2pcm` that of RX_PDM2PCM_CONF (PDM2PCM_EN 19,
    /// SINC_DSR_16_EN 20), on chips whose receiver has the filter (P4 0x48, S31 0x4C);
    /// `done_mode`: RX_CONF has RX_DONE_MODE (bit 14) and RX_EOF_NUM 16 bits, not 12 (C5 and S31)
    Moved { pcm2pdm: u32, pdm2pcm: Option<u32>, done_mode: bool },
}

/// Bytes the receive FIFO holds (64 x 32 bits).
const RX_FIFO: u32 = 256;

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
    /// the frames due in the last step, and those of them the DMA had no data for; none for the last one
    due: u32, short: u32, dry: bool,
    /// data has gone out since the last TX_DONE
    sending: bool,
    /// bytes received since the receiver's reset or the last RX_EOF_NUM
    rx_bytes: u32,
    /// bytes in the receive FIFO that the DMA did not take
    rx_fifo: u32,
    /// RX_STOP_MODE has suspended reception
    rx_stopped: bool,
    /// what left the transmitter after the board's parts on its data line made of it, of each
    /// frame the slots that carry the DMA's channels (the first two of them, `pcm_channels`),
    /// until the host takes it (`take_host_audio`)
    pub pcm: Vec<i16>,
    pub pcm_channels: u8,
    pub frames_out: u64,
    pub tx_started_log: bool,
    cpu_hz: u64,
    /// RX_CONF1 (0x28), RX_CLKM_CONF (0x30), RX_CLKM_DIV_CONF (0x38), RX_TDM_CTRL (0x50)
    pub rx_conf1: u32, pub rx_clkm_conf: u32, pub rx_clkm_div_conf: u32, pub rx_tdm_ctrl: u32,
    rx_acc: u64,
    pub frames_in: u64,
    pub layout: I2sLayout,
    /// the crystal, clock source 0 (40 MHz; the C5's is 48 MHz)
    pub xtal_hz: u64,
    /// source 3: the audio PLL where the SoC gives it (the P4), 0 for an external clock, which nobody drives
    pub apll_hz: u64,
}
impl I2s {
    pub fn new(cpu_hz: u64) -> Self { let mut i = Self::blank(cpu_hz); i.ram.write(0x64, 0x40); i }   // RXEOF_NUM resets to 64
    /// A block with the C5's / P4's / S31's layout, at its reset values: CONF with MONO_FST_VLD,
    /// PCM_BYPASS, MSB_SHIFT, LEFT_ALIGN and BCK_DIV_NUM 6 (TX also STOP_EN and BCK_NO_DLY, RX
    /// PCM_CONF 1), CONF1 with BITS_MOD, HALF_SAMPLE_BITS and TDM_CHAN_BITS 15.
    pub fn moved(cpu_hz: u64, pcm2pdm: u32, pdm2pcm: Option<u32>, done_mode: bool) -> Self {
        let mut i = Self::new(cpu_hz);
        i.layout = I2sLayout::Moved { pcm2pdm, pdm2pcm, done_mode };
        let conf = (1 << 9) | (1 << 12) | (1 << 13) | (1 << 15) | (6 << 21);
        let conf1 = (15 << 14) | (15 << 19) | (15 << 27);
        (i.tx_conf, i.rx_conf, i.tx_conf1, i.rx_conf1) = (conf | (1 << 4) | (1 << 14), conf | (1 << 10), conf1, conf1);
        i.ram.write(0x2c, conf1);
        i.update_rate();
        i
    }
    fn moved_layout(&self) -> bool { self.layout != I2sLayout::S3 }
    /// TX_PCM2PDM_CONF's offset (S3, C3, C6: 0x40)
    fn pcm2pdm_conf(&self) -> u32 { match self.layout { I2sLayout::S3 => 0x40, I2sLayout::Moved { pcm2pdm, .. } => pcm2pdm } }
    /// PDM transmit (TX_CONF TX_PDM_EN, bit 20 on every layout)
    pub fn tx_pdm(&self) -> bool { self.tx_conf & (1 << 20) != 0 }
    /// The PCM-to-PDM filter's up-sampling TX_PDM_FP / TX_PDM_FS (TX_PCM2PDM_CONF1 [9:0], [19:10]),
    /// while it converts (PCM2PDM_CONV_EN, TX_PCM2PDM_CONF bit 25) in PDM transmit.
    fn tx_pdm_upsampling(&self) -> Option<(u64, u64)> {
        let off = self.pcm2pdm_conf();
        if !self.tx_pdm() || self.ram.read(off) & (1 << 25) == 0 { return None; }
        let c1 = self.ram.read(off + 4);
        let (fp, fs) = ((c1 & 0x3ff) as u64, ((c1 >> 10) & 0x3ff) as u64);
        (fp != 0 && fs != 0).then_some((fp, fs))
    }
    /// TX_CHAN_EQUAL (bit 6 of TX_CONF, bit 5 in the moved layout)
    fn tx_chan_equal(&self) -> bool { self.tx_conf & (1 << if self.moved_layout() { 5 } else { 6 }) != 0 }
    /// BCK divider + 1, data bits, half-frame bits (HALF_SAMPLE_BITS + 1) and the MONO bit of a
    /// direction's CONF and CONF1.
    fn geometry(&self, conf: u32, conf1: u32) -> (u64, u32, u64, bool) {
        if self.moved_layout() {
            (((conf >> 21) & 0x3f) as u64 + 1, ((conf1 >> 14) & 0x1f) + 1, ((conf1 >> 19) & 0xff) as u64 + 1, conf & (1 << 6) != 0)
        } else {
            (((conf1 >> 7) & 0x3f) as u64 + 1, ((conf1 >> 13) & 0x1f) + 1, ((conf1 >> 18) & 0x3f) as u64 + 1, conf & (1 << 5) != 0)
        }
    }
    fn blank(cpu_hz: u64) -> Self { I2s { cpu_hz, rx_conf: 0, tx_conf: 0, int_raw: 0, int_ena: 0, ram: RegRam::new(), tx_conf1: 0, tx_clkm_conf: 0, tx_clkm_div_conf: 0, tx_tdm_ctrl: 0xffff, sample_rate: 44100, bytes_per_frame: 1, acc: 0, due: 0, short: 0, dry: false, sending: false, rx_bytes: 0, rx_fifo: 0, rx_stopped: false, pcm: Vec::new(), pcm_channels: 1, frames_out: 0, tx_started_log: false,
        // reset values: RX_CONF1 BCK_DIV 6, BITS_MOD and HALF_SAMPLE_BITS and TDM_CHAN_BITS 15, MSB_SHIFT; RX_CLKM_CONF DIV_NUM 2; RX_TDM_CTRL slot 0..15 enabled
        rx_conf1: 0x2f3c_6300, rx_clkm_conf: 2, rx_clkm_div_conf: 0x200, rx_tdm_ctrl: 0xffff, rx_acc: 0, frames_in: 0, layout: I2sLayout::S3, xtal_hz: 40_000_000, apll_hz: 0 } }
    /// SIG_LOOPBACK: the sides share one BCK and WS (TX_CONF bit 27, or 30 in the moved layout).
    fn shared_clocks(&self) -> bool { self.tx_conf & (1 << if self.moved_layout() { 30 } else { 27 }) != 0 }
    /// A slave whose clocks come from the unit's other side, the master.
    fn clocked_by_other(&self, conf: u32, other: u32) -> bool { self.shared_clocks() && conf & (1 << 3) != 0 && other & (1 << 3) == 0 }
    /// The DMA brought `frames` of those due (`frames_due`).
    pub fn brought(&mut self, frames: u32) {
        self.short = self.short.saturating_sub(frames);
        self.dry = self.short != 0;
        self.sending |= frames != 0;
        self.tx_done();
    }
    /// TX_DONE, once after the last data.
    fn tx_done(&mut self) { if self.dry && self.sending { self.sending = false; self.int_raw |= 1 << 1; } }
    pub fn tx_running(&self) -> bool { self.tx_conf & (1 << 2) != 0 }
    /// Packed DMA sample width, independent of padding in the wire's time slots.
    pub fn sample_bytes(&self) -> usize { self.geometry(self.tx_conf, self.tx_conf1).1.div_ceil(8) as usize }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0xc => self.int_raw, 0x10 => self.int_raw & self.int_ena, 0x14 => self.int_ena,
            0x20 => self.rx_conf & !(1 << 8) & !3, 0x24 => self.tx_conf & !(1 << 8) & !3,   // update/reset bits self-clear
            0x6c => u32::from(!self.tx_running() || self.dry),                               // STATE: TX_IDLE
            0x54 => self.tx_tdm_ctrl,
            0x28 => self.rx_conf1, 0x30 => self.rx_clkm_conf, 0x38 => self.rx_clkm_div_conf, 0x50 => self.rx_tdm_ctrl,
            0x80 => 0x2003070,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x14 => self.int_ena = v, 0x18 => self.int_raw &= !v,
            0x20 => {
                if v & 3 != 0 { self.rx_acc = 0; self.rx_bytes = 0; self.rx_fifo = 0; }
                if v & 1 != 0 || v & (1 << 2) == 0 { self.rx_stopped = false; }
                self.rx_conf = v;
            }
            0x24 => { self.tx_conf = v; self.update_rate(); }
            0x28 => self.rx_conf1 = v, 0x30 => self.rx_clkm_conf = v, 0x38 => self.rx_clkm_div_conf = v, 0x50 => self.rx_tdm_ctrl = v,
            0x2c => { self.tx_conf1 = v; self.ram.write(off, v); self.update_rate(); }
            0x34 => { self.tx_clkm_conf = v; self.ram.write(off, v); self.update_rate(); }
            0x3c => { self.tx_clkm_div_conf = v; self.ram.write(off, v); self.update_rate(); }
            0x54 => { self.tx_tdm_ctrl = v; self.ram.write(off, v); self.update_rate(); }
            _ => {
                self.ram.fallback_write(off, v);
                if off == self.pcm2pdm_conf() || off == self.pcm2pdm_conf() + 4 { self.update_rate(); }
            }
        }
    }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    /// The TX frame rate the clock tree produces:
    ///   MCLK = src / (div_num + b/a)   with b/a recovered from the x/y/z/yn1 fields the way
    ///                                  `i2s_ll_tx_set_mclk` encodes them (b = z, a = (x+1)·z + y;
    ///                                  with yn1 the fraction is 1 − b/a)
    ///   BCK  = MCLK / (bck_div_num + 1)
    ///   fs   = BCK / (2 · (half_sample_bits + 1)), or in PDM through the PCM-to-PDM filter
    ///   Fpcm = BCK · TX_PDM_FS / (64 · TX_PDM_FP)
    /// Returns None while the clock is off or unprogrammed, so the default stays in force.
    pub fn derive_rate(&self) -> Option<u32> {
        let (bck, _, half, _) = self.geometry(self.tx_conf, self.tx_conf1);
        let (bits, per) = self.tx_pdm_upsampling().map_or((2 * half, 1), |(fp, fs)| (64 * fp, fs));
        Self::rate((self.xtal_hz, self.apll_hz), self.tx_clkm_conf, self.tx_clkm_div_conf, bck, bits, per)
    }
    /// The frame rate a clock tree (CLKM_CONF, CLKM_DIV_CONF, the BCK divider + 1 `bck`) makes
    /// of `frame_bits` / `per` bit clocks a frame. WS_WIDTH controls the WS pulse, not the frame
    /// duration: IDF programs HALF_SAMPLE_BITS = slot_bits * total_slots / 2 - 1 for standard and TDM.
    fn rate((xtal, apll): (u64, u64), c: u32, d: u32, bck: u64, frame_bits: u64, per: u64) -> Option<u32> {
        if c & (1 << 26) == 0 { return None; }                                   // CLK_ACTIVE
        let src: u64 = match (c >> 27) & 3 { 0 => xtal, 1 => 240_000_000, 2 => 160_000_000, _ if apll != 0 => apll, _ => return None };   // XTAL / PLL240M / PLL160M / external, or the P4's APLL
        let n = (c & 0xff) as u64;
        if n == 0 { return None; }
        let (z, y, x, yn1) = ((d & 0x1ff) as u64, ((d >> 9) & 0x1ff) as u64, ((d >> 18) & 0x1ff) as u64, d & (1 << 27) != 0);
        let (a, b) = if z == 0 { (1, 0) } else { let a = (x + 1) * z + y; (a, if yn1 { a - z } else { z }) };
        let denom = (n * a + b) * bck * frame_bits;
        if denom == 0 { return None; }
        let fs = (src * a * per + denom / 2) / denom;
        if !(1_000..=400_000).contains(&fs) { return None; }
        Some(fs as u32)
    }

    /// A side's setup as the board sees it on the pins: PDM (TX_CONF / RX_CONF PDM_EN, bit 20),
    /// slave (SLAVE_MOD, bit 3), loopback (TX_CONF SIG_LOOPBACK, bit 27, or 30 in the moved
    /// layout, with the other side a master; `soc/<chip>/register/soc/i2s_struct.h`), its frame
    /// rate and bit clock (in PDM receive the PDM clock: 64 or 128 a frame).
    pub fn side(&self, tx: bool) -> I2sSide {
        let shared = self.shared_clocks();
        let slave = |conf: u32| conf & (1 << 3) != 0;
        if tx {
            // in PDM through the filter the bit clock is the PDM clock, 64 x FP / FS a frame
            let bck_hz = match self.tx_pdm_upsampling() {
                Some((fp, fs)) => (self.sample_rate as u64 * 64 * fp / fs).min(u32::MAX as u64) as u32,
                None => self.sample_rate.saturating_mul(2 * self.geometry(self.tx_conf, self.tx_conf1).2 as u32),
            };
            I2sSide { pdm: self.tx_pdm(), slave: slave(self.tx_conf), loopback: shared && !slave(self.rx_conf), rate: self.sample_rate, bck_hz }
        } else {
            let frame_bits = match self.rx_pdm_filter() { Some(true) => 128, Some(false) => 64, None => 2 * self.geometry(self.rx_conf, self.rx_conf1).2 as u32 };
            let rate = self.rx_rate();
            I2sSide { pdm: self.rx_pdm(), slave: slave(self.rx_conf), loopback: shared && !slave(self.tx_conf), rate, bck_hz: rate.saturating_mul(frame_bits) }
        }
    }

    // ------------------------------------------------------------------ receive
    pub fn rx_running(&self) -> bool { self.rx_conf & (1 << 2) != 0 }
    /// RX_STOP_MODE (RX_CONF [14:13], [5:4] in the moved layout)
    fn rx_stop_mode(&self) -> u32 { (self.rx_conf >> if self.moved_layout() { 4 } else { 13 }) & 3 }
    fn has_done_mode(&self) -> bool { matches!(self.layout, I2sLayout::Moved { done_mode: true, .. }) }
    /// RX_DONE comes with the EOF, not with a full FIFO (see the module).
    fn rx_done_at_eof(&self) -> bool { if self.has_done_mode() { self.rx_conf & (1 << 14) != 0 } else { self.rx_stop_mode() == 1 } }
    /// PDM receive with the PDM-to-PCM filter (RX_PDM_EN, RX_PDM2PCM_EN), and whether the
    /// filter's 16x sinc stage is on (RX_PDM_SINC_DSR_16_EN).
    fn rx_pdm(&self) -> bool { self.rx_pdm_filter().is_some() }
    fn rx_pdm_filter(&self) -> Option<bool> {
        match self.layout {
            I2sLayout::S3 => (self.rx_conf & (3 << 20) == 3 << 20).then_some(self.rx_conf & (1 << 22) != 0),
            I2sLayout::Moved { pdm2pcm: Some(off), .. } => {
                let f = self.ram.read(off);
                (self.rx_conf & (1 << 20) != 0 && f & (1 << 19) != 0).then_some(f & (1 << 20) != 0)
            }
            // a receiver without the filter takes PDM raw, which is not modelled: standard frames
            I2sLayout::Moved { pdm2pcm: None, .. } => None,
        }
    }
    /// The receive frame rate. In PDM the bit clock is the PDM clock, and the filter decimates
    /// it by 64, or by 128 with RX_PDM_SINC_DSR_16_EN (`i2s_pdm_rx_calculate_clock`:
    /// bclk = rate × I2S_LL_PDM_BCK_FACTOR (64) × 2 for the 16× sinc stage).
    pub fn rx_rate(&self) -> u32 {
        let (bck, _, half, _) = self.geometry(self.rx_conf, self.rx_conf1);
        let frame_bits = match self.rx_pdm_filter() { Some(true) => 128, Some(false) => 64, None => 2 * half };
        Self::rate((self.xtal_hz, self.apll_hz), self.rx_clkm_conf, self.rx_clkm_div_conf, bck, frame_bits, 1).unwrap_or(16_000)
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
        // asked at every deadline, of an idle side too: its rate only when it runs
        if !self.rx_running() || self.rx_stopped { return None; }
        if self.clocked_by_other(self.rx_conf, self.tx_conf) { return self.cycles_until_tx_frame(); }
        let rate = self.rx_rate() as u64;
        (rate != 0).then(|| self.cpu_hz.saturating_sub(self.rx_acc).div_ceil(rate))
    }
    /// CPU cycles until the next transmitted frame is due (`frames_due`), while transmitting.
    pub fn cycles_until_tx_frame(&self) -> Option<u64> {
        let rate = self.sample_rate as u64;
        (self.tx_running() && rate != 0).then(|| self.cpu_hz.saturating_sub(self.acc).div_ceil(rate))
    }
    /// Frames due after `cycles` CPU cycles at the receive rate.
    pub fn rx_frames_due(&mut self, cycles: u64) -> u32 {
        if !self.rx_running() || self.rx_stopped { self.rx_acc = 0; return 0; }
        // on the transmitter's clocks it takes a frame when that one sends one
        if self.clocked_by_other(self.rx_conf, self.tx_conf) {
            let stop = self.tx_conf & (1 << if self.moved_layout() { 4 } else { 13 }) != 0;     // TX_STOP_EN
            return if self.tx_running() { self.due - if stop { self.short } else { 0 } } else { 0 };
        }
        self.rx_acc += cycles * self.rx_rate() as u64;
        let n = (self.rx_acc / self.cpu_hz) as u32;
        self.rx_acc %= self.cpu_hz;
        n
    }
    /// The slots of a frame that go to memory: the enabled ones (RX_TDM_CHANn_EN), in mono only the first.
    fn rx_enabled(&self) -> Vec<usize> {
        let slots = self.rx_slots() as usize;
        let mono = self.geometry(self.rx_conf, self.rx_conf1).3;
        (0..slots).filter(|&n| self.rx_pdm() || self.rx_tdm_ctrl & (1 << n) != 0).take(if mono { 1 } else { slots }).collect()
    }
    /// DMA data for received frames: `wire` holds `rx_slots()` interleaved samples a frame. The
    /// enabled slots go to memory in order, each sample left-aligned in its little-endian word as
    /// the receiver puts it. Tell `rx_taken` how much of it the DMA took.
    pub fn rx_pack(&mut self, wire: &[i16]) -> Vec<u8> {
        let slots = self.rx_slots() as usize;
        let enabled = self.rx_enabled();
        let bytes = self.rx_sample_bytes();
        let mut out = Vec::with_capacity(wire.len() / slots.max(1) * enabled.len() * bytes);
        for frame in wire.chunks_exact(slots.max(1)) {
            for &n in &enabled {
                let v = (frame[n] as i32) << 16;
                out.extend_from_slice(&v.to_le_bytes()[4 - bytes..]);
            }
            self.frames_in += 1;
        }
        out.truncate(self.rx_count(out.len() as u32) as usize);
        out
    }
    /// Count received bytes up to RX_EOF_NUM; how many of them the receiver took before it stopped.
    fn rx_count(&mut self, bytes: u32) -> u32 {
        let eof = self.rx_eof_bytes();
        let before = self.rx_bytes;
        self.rx_bytes += bytes;
        if eof == 0 || self.rx_bytes < eof { return bytes; }
        self.rx_bytes %= eof;
        if self.rx_done_at_eof() { self.int_raw |= 1; }
        if self.rx_stop_mode() != 1 { return bytes; }
        self.rx_stopped = true;
        // RX_EOF_NUM may have been set below what had come already
        eof.saturating_sub(before)
    }
    /// The DMA took `taken` of `received` bytes (`rx_pack`); the rest waits in the FIFO.
    pub fn rx_taken(&mut self, received: usize, taken: usize) {
        if taken >= received { if received != 0 { self.rx_fifo = 0; } return; }
        let before = self.rx_fifo;
        self.rx_fifo = before.saturating_add((received - taken) as u32).min(RX_FIFO);
        if before == RX_FIFO || self.rx_fifo != RX_FIFO { return; }
        if !self.rx_done_at_eof() { self.int_raw |= 1; }
        if self.rx_stop_mode() == 2 { self.rx_stopped = true; }
    }
    /// `frames` came while no DMA channel takes the receiver's data. Whether INT_RAW changed.
    pub fn rx_untaken(&mut self, frames: usize) -> bool {
        let int_before = self.int_raw;
        let bytes = frames * self.rx_enabled().len() * self.rx_sample_bytes();
        let received = self.rx_count(bytes as u32) as usize;
        self.rx_taken(received, 0);
        self.int_raw != int_before
    }
    /// Bytes after which the receiver marks a DMA descriptor EOF (RX_EOF_NUM, a byte count in
    /// ESP-IDF's `i2s_ll_rx_set_eof_num`; 12 bits, 16 on the C5 and S31).
    pub fn rx_eof_bytes(&self) -> u32 { self.ram.read(0x64) & if self.has_done_mode() { 0xffff } else { 0xfff } }

    fn update_rate(&mut self) {
        if let Some(fs) = self.derive_rate() { self.sample_rate = fs; }
        let slots = ((self.tx_tdm_ctrl >> 16) & 0xf) + 1;
        let active = (self.tx_tdm_ctrl & ((1 << slots) - 1)).count_ones();
        // SKIP_MSK consumes DMA data for inactive slots too. Otherwise only
        // enabled slots have data; mono reuses one sample across the frame.
        // PDM: one DMA word a frame (16 bits mono, 32 bits holding left and right in stereo)
        let dma_slots = if self.tx_pdm() { 1 }
            else if self.geometry(self.tx_conf, self.tx_conf1).3 { u32::from(active != 0) }
            else if self.tx_tdm_ctrl & (1 << 20) != 0 { slots } else { active };
        self.bytes_per_frame = self.sample_bytes() as u32 * dma_slots;
    }
    /// The frames on the wire for `bytes` of DMA data in whole frames (`bytes_per_frame`):
    /// interleaved slots, and how many a frame (see the module). A sample is its top 16 bits
    /// (an 8-bit one shifted up); one wider than the frame, which a firmware can configure
    /// between computing the frame and sending it, is read within the frame.
    pub fn tx_frames(&self, bytes: &[u8]) -> (Vec<i16>, u8) {
        let bpf = self.bytes_per_frame as usize;
        if bpf == 0 { return (Vec::new(), 1); }
        let sb = self.sample_bytes().clamp(1, bpf);
        let sample = |w: &[u8]| if sb == 1 { (w[0] as i8 as i16) << 8 } else { i16::from_le_bytes([w[sb - 2], w[sb - 1]]) };
        let mono = self.mono();
        let frames = bytes.chunks_exact(bpf);
        if self.tx_pdm() {
            if !mono && bpf >= 4 { return (frames.flat_map(|f| [i16::from_le_bytes([f[0], f[1]]), i16::from_le_bytes([f[2], f[3]])]).collect(), 2); }
            return (frames.map(|f| sample(f)).collect(), 1);
        }
        let slots = self.tx_slots();
        let (skip, equal) = (self.tx_tdm_ctrl & (1 << 20) != 0, self.tx_chan_equal());
        // guess: a disabled slot sends the upper half of CONF_SINGLE_DATA
        let single = (self.ram.read(0x68) >> 16) as i16;
        let first = (0..slots).find(|&n| self.takes_dma(n));
        let takes = |n: usize| self.takes_dma(n);
        let mut out = Vec::with_capacity(bytes.len() / bpf * slots);
        let mut frame: Vec<Option<i16>> = vec![None; slots];
        for f in frames {
            let mut words = f.chunks_exact(sb).map(sample);
            for (n, v) in frame.iter_mut().enumerate() {
                *v = if takes(n) { Some(words.next().unwrap_or(0)) } else { if skip && !mono { words.next(); } None };
            }
            let other = match first.and_then(|n| frame[n]) { Some(v) if equal => v, _ => single };
            out.extend(frame.iter().map(|v| v.unwrap_or(other)));
        }
        (out, slots as u8)
    }
    /// The mean level of the data line over each frame of `bytes` (whole frames), -1 (low
    /// throughout) to 1 (high): what a buzzer straight on the line hears of it, the line's bits
    /// averaged by the buzzer's inertia. The data bits of the slots that take DMA data count
    /// (BITS_MOD + 1 of each, the top of its word), the rest of the frame (2 × (HALF_SAMPLE_BITS
    /// + 1) bit clocks) is low; in PDM the line's density is the PCM the filter makes of the
    /// samples.
    pub fn tx_line_levels(&self, bytes: &[u8]) -> Vec<f64> {
        let bpf = self.bytes_per_frame as usize;
        if bpf == 0 { return Vec::new(); }
        if self.tx_pdm() {
            let (pcm, ch) = self.tx_frames(bytes);
            return pcm.chunks_exact(ch as usize).map(|f| f.iter().map(|&v| v as f64).sum::<f64>() / f.len() as f64 / 32768.0).collect();
        }
        let (_, bits, half, _) = self.geometry(self.tx_conf, self.tx_conf1);
        let sb = self.sample_bytes().clamp(1, bpf);
        let frame_bits = (2 * half).max(1) as f64;
        bytes.chunks_exact(bpf).map(|f| {
            let ones: u32 = f.chunks_exact(sb).map(|w| {
                let v = w.iter().rev().fold(0u64, |v, &b| v << 8 | b as u64);
                let top = (v >> (8 * sb as u32).saturating_sub(bits)) as u32;
                top.count_ones()
            }).sum();
            2.0 * (ones as f64 / frame_bits).min(1.0) - 1.0
        }).collect()
    }
    fn mono(&self) -> bool { self.geometry(self.tx_conf, self.tx_conf1).3 }
    /// Slots in a transmitted frame (TX_TDM_TOT_CHAN_NUM + 1).
    fn tx_slots(&self) -> usize { ((self.tx_tdm_ctrl >> 16) & 0xf) as usize + 1 }
    /// Whether slot `n` takes a DMA sample: an enabled one (TX_TDM_CHANn_EN), in mono only the
    /// first of them.
    fn takes_dma(&self, n: usize) -> bool {
        let on = |n: usize| self.tx_tdm_ctrl & (1 << n) != 0;
        on(n) && (!self.mono() || (0..n).all(|m| !on(m)))
    }
    /// Frames that left the transmitter (`tx_frames`, after what the board made of them, `slots`
    /// a frame): counted, and the slots that carry the DMA's channels kept for the host, the
    /// first two of them. A run that no host drains keeps the last 2^19 samples.
    pub fn sent(&mut self, samples: &[i16], slots: u8) {
        let slots = slots.max(1) as usize;
        let mut keep: Vec<usize> = if self.tx_pdm() { (0..slots).collect() } else { (0..slots).filter(|&n| self.takes_dma(n)).collect() };
        if keep.is_empty() { keep.push(0); }
        keep.truncate(2);
        if keep.len() as u8 != self.pcm_channels { self.pcm.clear(); self.pcm_channels = keep.len() as u8; }
        self.frames_out += (samples.len() / slots) as u64;
        for f in samples.chunks_exact(slots) { self.pcm.extend(keep.iter().map(|&n| f[n])); }
        if self.pcm.len() > PCM_KEPT << 1 { let n = self.pcm.len() - PCM_KEPT; self.pcm.drain(..n); }
    }
    /// Number of frames due after `cycles` CPU cycles at the configured sample rate.
    pub fn frames_due(&mut self, cycles: u64) -> u32 {
        self.tx_done();
        if !self.tx_running() { (self.acc, self.due, self.dry) = (0, 0, false); return 0; }
        if self.clocked_by_other(self.tx_conf, self.rx_conf) && !self.rx_running() { self.due = 0; return 0; }
        self.acc += cycles * self.sample_rate as u64;
        let n = (self.acc / self.cpu_hz) as u32;
        self.acc %= self.cpu_hz;
        (self.due, self.short, self.dry) = (n, n, self.dry || n != 0);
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
/// the transmitter that has sent the most frames sent, at its frame rate. The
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
    (!b.pcm.is_empty()).then(|| (std::mem::take(&mut b.pcm), b.sample_rate, b.pcm_channels))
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

impl I2sSide {
    /// The frequencies of the bit clock and the word select this side puts on the pads: none
    /// while it is stopped or a slave; in PDM the word select carries the PDM clock.
    pub fn clocks_hz(&self, running: bool) -> (f64, f64) {
        if !running || self.slave { return (0.0, 0.0); }
        (self.bck_hz as f64, if self.pdm { self.bck_hz } else { self.rate } as f64)
    }
}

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

    /// TX_START stays set at the end of a transfer: TX_IDLE tells that the data ran out, and with
    /// TX_STOP_EN the receiver on the transmitter's clocks (SIG_LOOPBACK) stops with it.
    #[test]
    fn the_transmitter_goes_idle_without_data_and_stops_the_slave_receivers_clocks() {
        let mut i = I2s::new(240_000_000);
        i.write(0x20, 1 << 3 | 1 << 2);                                   // RX: slave, running
        i.write(0x24, 1 << 27 | 1 << 13);                                 // TX: SIG_LOOPBACK, TX_STOP_EN
        let frame = 240_000_000 / i.sample_rate as u64 + 1;
        assert_eq!((i.frames_due(8 * frame), i.rx_frames_due(8 * frame), i.read(0x6c)), (0, 0, 1), "no clocks yet");
        i.write(0x24, 1 << 27 | 1 << 13 | 1 << 2);
        assert_eq!((i.read(0x6c), i.cycles_until_rx_frame()), (0, i.cycles_until_tx_frame()));
        assert_eq!(i.frames_due(8 * frame), 8);
        i.brought(8);
        assert_eq!((i.read(0x6c), i.rx_frames_due(8 * frame)), (0, 8));
        assert_eq!(i.frames_due(8 * frame), 8);
        i.brought(3);
        assert_eq!((i.read(0x6c), i.rx_frames_due(8 * frame)), (1, 3));
        i.write(0x24, 1 << 27 | 1 << 2);
        i.frames_due(8 * frame);
        assert_eq!((i.read(0x6c), i.rx_frames_due(8 * frame)), (1, 8), "the clocks go on");
    }

    #[test]
    fn tx_done_comes_with_the_last_data() {
        let mut i = tx16((1 << 16) | 3, 1 << 2);
        i.frames_due(10 * 240_000_000 / 44_100);
        assert_ne!(i.short, 0);
        i.brought(i.short);
        assert_eq!(i.read(0xc), 0);
        for _ in 0..2 { i.frames_due(10 * 240_000_000 / 44_100); }       // no channel has data
        assert_eq!(i.read(0xc), 1 << 1);
        i.write(0x18, 1 << 1);
        for _ in 0..2 { i.frames_due(10 * 240_000_000 / 44_100); }
        assert_eq!(i.read(0xc), 0, "nothing more was sent");
    }

    /// 16-bit stereo receive with `conf` in RX_CONF beside RX_START; `frames` of it, taken by the DMA or not.
    fn receive(i: &mut super::I2s, frames: usize, taken: bool) -> usize {
        let n = i.rx_pack(&vec![0; 2 * frames]).len();
        i.rx_taken(n, if taken { n } else { 0 });
        n
    }

    /// What esp-hal asks of an S3: RX_STOP_MODE 2 and RX_EOF_NUM `usize::MAX - 1`, 4094 of it in
    /// the 12 bits (e985953b, src/i2s/master/low_level/v2.rs, `configure_rx` and `rx_start`). A
    /// stream polls RX_DONE for a ring that ran full, a one-shot read ends on it.
    #[test]
    fn rx_done_is_a_full_fifo_not_an_eof() {
        let mut i = I2s::new(240_000_000);
        i.write(0x28, 15 << 13);
        i.write(0x50, 1 << 16 | 3);
        i.write(0x64, 0xffff_fffe);
        let conf = 2 << 13 | 1 << 2;
        i.write(0x20, conf);
        assert_eq!(i.rx_eof_bytes(), 4094);
        for _ in 0..100 { receive(&mut i, 256, true); }
        assert_eq!(i.read(0xc), 0, "25 EOFs in a stream the DMA takes");
        receive(&mut i, 63, false);
        assert_eq!(i.read(0xc), 0, "252 bytes wait");
        receive(&mut i, 1, true);
        receive(&mut i, 63, false);
        assert_eq!(i.read(0xc), 0, "the DMA emptied the FIFO in between");
        receive(&mut i, 1, false);
        assert_eq!(i.read(0xc), 1, "64 words");
        assert_eq!((i.cycles_until_rx_frame(), i.rx_frames_due(240_000_000)), (None, 0), "suspended");
        i.write(0x18, 1);
        i.write(0x20, conf | 3);
        assert!(i.rx_frames_due(240_000_000) > 0, "RX_RESET starts it again");
        assert!(!i.rx_untaken(63));
        assert!(i.rx_untaken(1), "without a DMA channel the FIFO fills too");
    }

    #[test]
    fn rx_stop_mode_1_ends_at_the_eof() {
        let mut i = I2s::new(240_000_000);
        i.write(0x28, 15 << 13);
        i.write(0x50, 1 << 16 | 3);
        i.write(0x64, 16);
        i.write(0x20, 1 << 13 | 1 << 2);
        assert_eq!((receive(&mut i, 3, true), i.read(0xc)), (12, 0));
        assert_eq!((receive(&mut i, 3, true), i.read(0xc)), (4, 1));
        assert_eq!(i.rx_frames_due(240_000_000), 0);
        i.write(0x20, 0);
        i.write(0x20, 1 << 13 | 1 << 2);
        assert!(i.rx_frames_due(240_000_000) > 0);
        i.write(0x20, 1 << 13 | 1 << 2 | 3);
        assert_eq!(receive(&mut i, 3, true), 12);
        i.write(0x64, 8);
        assert_eq!(receive(&mut i, 1, true), 0, "the EOF was moved below what had come");
    }

    /// The C5 and S31 choose with RX_DONE_MODE, and their RX_EOF_NUM has 16 bits.
    #[test]
    fn rx_done_mode_chooses_the_eof_or_the_full_fifo() {
        for (mode, at_eof, full) in [(0, 0, 1), (1 << 14, 1, 1)] {
            let mut i = super::I2s::moved(240_000_000, 0x44, None, true);
            i.write(0x28, 15 << 14);
            i.write(0x50, 1 << 16 | 3);
            i.write(0x64, 0xfffe);
            i.write(0x20, mode | 2 << 4 | 1 << 2);
            receive(&mut i, 0xfffc / 4, true);
            assert_eq!(i.read(0xc), 0, "12 bits would have been over 15 times");
            receive(&mut i, 1, true);
            assert_eq!(i.read(0xc), at_eof);
            receive(&mut i, 64, false);
            assert_eq!(i.read(0xc), full);
        }
        // the P4 has the layout without the bit: RX_STOP_MODE says
        let mut i = super::I2s::moved(240_000_000, 0x40, Some(0x48), false);
        i.write(0x28, 15 << 14);
        i.write(0x50, 1 << 16 | 3);
        i.write(0x64, 0xfffe);
        i.write(0x20, 1 << 14 | 2 << 4 | 1 << 2);
        receive(&mut i, 1024, true);
        assert_eq!((i.rx_eof_bytes(), i.read(0xc)), (4094, 0));
    }

    /// An S3-layout transmitter with 16-bit samples and the slots of `tdm` (TX_TDM_CTRL).
    fn tx16(tdm: u32, conf: u32) -> super::I2s {
        let mut i = I2s::new(240_000_000);
        i.write(0x2c, 15 << 13);
        i.write(0x54, tdm);
        i.write(0x24, conf);
        i
    }
    fn le(v: &[i16]) -> Vec<u8> { v.iter().flat_map(|s| s.to_le_bytes()).collect() }

    #[test]
    fn every_slot_of_the_frame_goes_out() {
        // stereo: two slots, both enabled
        let i = tx16((1 << 16) | 3, 0);
        assert_eq!(i.tx_frames(&le(&[1, 2, 3, 4])), (vec![1, 2, 3, 4], 2));
        // ESP-IDF's mono on the left slot: the right one sends CONF_SINGLE_DATA (0)
        let mut i = tx16((1 << 16) | 1, 0);
        assert_eq!(i.tx_frames(&le(&[5, 6])), (vec![5, 0, 6, 0], 2));
        i.write(0x68, 0x1234_0000);
        assert_eq!(i.tx_frames(&le(&[5])), (vec![5, 0x1234], 2), "guess: the upper half");
        // ESP-IDF's mono on both slots: TX_MONO and TX_CHAN_EQUAL
        let i = tx16((1 << 16) | 3, (1 << 5) | (1 << 6));
        assert_eq!(i.tx_frames(&le(&[7, 8])), (vec![7, 7, 8, 8], 2));
        // four TDM slots, 0 and 2 enabled; with SKIP_MSK the DMA holds all four
        let i = tx16((3 << 16) | 0b0101, 0);
        assert_eq!(i.tx_frames(&le(&[1, 2])), (vec![1, 0, 2, 0], 4));
        let i = tx16((3 << 16) | 0b0101 | (1 << 20), 0);
        assert_eq!(i.tx_frames(&le(&[1, 2, 3, 4])), (vec![1, 0, 3, 0], 4));
        // 8-bit samples shifted up; 32-bit ones read from their top half
        let mut i = tx16(1 << 16 | 3, 0);
        i.write(0x2c, 7 << 13);
        assert_eq!(i.tx_frames(&[0x80, 0x7f]), (vec![-0x8000, 0x7f00], 2));
        i.write(0x2c, 31 << 13);
        assert_eq!(i.tx_frames(&[1, 2, 3, 4, 5, 6, 7, 8]), (vec![0x0403, 0x0807], 2));
    }

    /// M5Unified's buzzer mode: a 1-bit delta-sigma stream in 16-bit stereo frames on the data
    /// line (`Speaker_Class.inl`); a buzzer on the line hears the share of ones in each frame.
    #[test]
    fn a_buzzer_on_the_line_hears_its_mean_level() {
        let mut i = tx16((1 << 16) | 3, 0);
        i.write(0x2c, (15 << 13) | (15 << 18));
        let levels = i.tx_line_levels(&le(&[-1, 0, -1, -1, 0x5555, 0x5555, 0x0001, 0]));
        assert_eq!(levels, [0.0, 1.0, 0.0, 2.0 / 32.0 - 1.0]);
    }

    #[test]
    fn the_host_keeps_the_channels_the_dma_gave() {
        let mut i = tx16((1 << 16) | 1, 0);
        i.sent(&[5, 0, 6, 0], 2);
        assert_eq!((i.pcm.as_slice(), i.pcm_channels, i.frames_out), (&[5, 6][..], 1, 2));
        let mut i = tx16((3 << 16) | 0b1111, 0);
        i.sent(&[1, 2, 3, 4], 4);
        assert_eq!((i.pcm.as_slice(), i.pcm_channels), (&[1, 2][..], 2), "the first two of a TDM frame");
    }

    /// PDM transmit through the PCM-to-PDM filter: ESP-IDF's 24 kHz with fp 960, fs 480 asks for
    /// a 3.072 MHz PDM clock (24 kHz x 64 x 2), which the divider makes of 160 MHz / 6 / 8 =
    /// 3.333 MHz (it keeps only the integer part, `i2s_ll_tx_set_raw_clk_div`): 26042 Hz.
    #[test]
    fn pdm_transmit_runs_at_the_pcm_rate() {
        let mut i = super::I2s::moved(240_000_000, 0x44, None, true);
        i.write(0x34, (1 << 26) | (2 << 27) | 6);
        i.write(0x2c, (15 << 14) | (15 << 19));
        i.write(0x24, (7 << 21) | (1 << 20) | (1 << 6));
        assert_eq!(i.sample_rate, 104_167, "raw PDM: frames of 32 bit clocks");
        i.write(0x48, (480 << 10) | 960);
        i.write(0x44, 1 << 25);
        assert_eq!((i.sample_rate, i.bytes_per_frame), (26_042, 2));
        assert_eq!(i.tx_frames(&le(&[100, -100])), (vec![100, -100], 1));
        // stereo: a 32-bit word a frame, left then right
        i.write(0x2c, (31 << 14) | (15 << 19));
        i.write(0x24, (7 << 21) | (1 << 20));
        assert_eq!(i.tx_frames(&le(&[1, 2, 3, 4])), (vec![1, 2, 3, 4], 2));
    }

    /// The P4's layout: the BCK divider in TX_CONF / RX_CONF, the widths one bit up in CONF1;
    /// 160 MHz / 40 / 8 = 500 kHz BCK, 16-bit slots, two of them: 15625 frames a second.
    #[test]
    fn the_moved_layout_reads_its_own_fields() {
        let mut i = super::I2s::moved(240_000_000, 0x40, Some(0x48), false);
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
        a.sent(&[1, 2], 1);
        b.sent(&[7, 8, 9], 1);
        b.sample_rate = 16_000;
        assert_eq!(super::take_host_audio([&mut a, &mut b]), Some((vec![7, 8, 9], 16_000, 1)));
        assert!(a.pcm.is_empty(), "the quieter port's samples are dropped");
        assert_eq!(super::take_host_audio([&mut a, &mut b]), None, "taken once");
        assert_eq!((a.frames_out, b.frames_out), (2, 3));
    }
}
