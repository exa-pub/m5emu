//! I2S of the classic ESP32 (soc/i2s_reg.h) as the audio drivers use it: master transmit to a
//! DAC or amplifier and master receive from a microphone (I2S or PDM, which the hardware's own
//! filter turns into PCM), both through the controller's built-in DMA — linked lists of
//! descriptors (`size:12 length:12 _:6 eof:1 owner:1`, buffer, next) that the bus walks in
//! guest memory at the pace of the programmed sample clock.
//!
//! Transmitted samples go to whatever the board hangs on the data output, the pin the GPIO matrix
//! routes I2SnO_DATA_OUT23 to, and what it makes of them is collected as 16-bit PCM (`pcm`,
//! interleaved, `channels` a frame) for the host; received ones are what the board puts on the
//! data input, one sample a frame at the receive rate.
//!
//! Camera mode (CONF2 LCD_EN and CAMERA_EN, as esp32-camera's `target/esp32/ll_cam.c` sets
//! them): the receiver takes the bytes of a camera frame instead, one byte a PCLK, packed into
//! FIFO words by RX_FIFO_MOD as that driver describes its sampling modes (3: `00 s1 00 00`,
//! 1: `00 s1 00 s2`, 0: `00 s1 00 s2, 00 s2 00 s3`); IN_SUC_EOF follows RXEOF_NUM words. The
//! frame and its VSYNC come from the bus (`camera` here holds where it is). The LCD output mode
//! and the built-in DAC / ADC routing are not modelled: with LCD_EN set (which the built-in DAC
//! needs, `i2s_ll_enable_builtin_adc_dac`) and in PDM transmit the data output carries no serial
//! frames, so nothing reaches the board's I2S parts, and the host hears the samples as sent.
use esp_periph::{Device, RegRam, WriteEffect};

pub const INT_IN_DONE: u32 = 1 << 8;
pub const INT_IN_SUC_EOF: u32 = 1 << 9;
pub const INT_OUT_DONE: u32 = 1 << 11;
pub const INT_OUT_EOF: u32 = 1 << 12;
pub const INT_IN_DSCR_EMPTY: u32 = 1 << 15;
pub const INT_OUT_TOTAL_EOF: u32 = 1 << 16;
const CONF_TX_START: u32 = 1 << 4;
const CONF_RX_START: u32 = 1 << 5;
const LINK_STOP: u32 = 1 << 28;
const LINK_START: u32 = 1 << 29;
const LINK_RESTART: u32 = 1 << 30;
/// CONF2 (0xA8): CAMERA_EN bit 0, LCD_EN bit 5 (soc/i2s_reg.h)
const CONF2_CAMERA_EN: u32 = 1 << 0;
const CONF2_LCD_EN: u32 = 1 << 5;
/// PDM_CONF (0xB4) TX_PDM_EN, bit 0 (soc/i2s_reg.h; `i2s_ll_tx_enable_pdm`)
const PDM_TX_EN: u32 = 1 << 0;
/// The serial data output of I2S0 and I2S1, the signal ESP-IDF routes to the data pin
/// (`data_out_sig` in [i2s_periph.c](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/esp_hal_i2s/esp32/i2s_periph.c#L28-L47)):
/// I2S0O_DATA_OUT23 and I2S1O_DATA_OUT23 ([gpio_sig_map.h](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/soc/esp32/include/soc/gpio_sig_map.h#L308-L352)).
pub const SIG_DATA_OUT: [u32; 2] = [163, 189];
/// The clock outputs of both units' sides, (signal, unit, transmit side, kind): I2S0O_BCK_OUT 23,
/// I2S1O_BCK_OUT 24, I2S0O_WS_OUT 25, I2S1O_WS_OUT 26, I2S0I_BCK_OUT 27, I2S0I_WS_OUT 28,
/// I2S1I_BCK_OUT 164, I2S1I_WS_OUT 165 ([gpio_sig_map.h](https://github.com/espressif/esp-idf/blob/67c1de1eebe095d554d281952fde63c16ee2dca0/components/soc/esp32/include/soc/gpio_sig_map.h#L61-L72),
/// L309-L312).
pub const SIG_CLOCKS: [(u32, u8, bool, esp_soc::board::I2sClockKind); 8] = {
    use esp_soc::board::I2sClockKind::{Bck, Ws};
    [(23, 0, true, Bck), (25, 0, true, Ws), (27, 0, false, Bck), (28, 0, false, Ws), (24, 1, true, Bck), (26, 1, true, Ws), (164, 1, false, Bck), (165, 1, false, Ws)]
};

/// A camera frame on its way into the receiver.
#[derive(Default, emu_snap::Snap)]
pub struct CameraRx {
    /// the frame on the bus, and how many of its bytes have been clocked in or lost
    pub frame: Option<std::sync::Arc<Vec<u8>>>,
    pub pos: usize,
    /// CPU cycles into the frame period
    pub acc: u64,
    /// VSYNC is high, on `pin` (the GPIO routed to I2S0I_V_SYNC)
    pub vsync: bool,
    pub pin: Option<u8>,
    /// bytes of FIFO words written since the last IN_SUC_EOF
    pub since_eof: u32,
    /// SM_0A0B_0B0C keeps the previous byte for the next word
    pub last: Option<u8>,
    pub frames: u64,
    pub lost: u64,
    pub delivered: u64,
}

/// The transmit FIFO: 64 words of 32 bits (ESP32 TRM, I2S).
pub const TX_FIFO_BYTES: u32 = 256;

/// Samples of `pcm` kept at least, a multiple of every frame's sample count (1 and 2).
const PCM_KEPT: usize = 1 << 19;
/// The block `loudest_tone` analyses, in samples of the first channel.
const TONE_BLOCK: usize = 4096;

#[derive(emu_snap::Snap)]
pub struct I2s {
    pub index: u8,
    pub ram: RegRam,
    pub int_raw: u32,
    pub int_ena: u32,
    /// descriptor the transmitter reads next (0 = chain ended or not started), bytes of it already sent
    pub tx_desc: u32, pub tx_pos: u32, tx_started: bool,
    /// descriptor the receiver fills next, bytes of it already written
    pub rx_desc: u32, pub rx_pos: u32, rx_started: bool,
    /// fractional bytes owed to each direction (bytes × CPU_HZ)
    tx_acc: u64, rx_acc: u64,
    /// the clock registers (CLKM_CONF, SAMPLE_RATE_CONF, PDM_CONF, PDM_FREQ_CONF) the rates
    /// below were derived from: device time asks for them at every register access
    rates_key: [u32; 4], rates: (u32, u32),
    /// what went out: interleaved 16-bit PCM, the last `PCM_KEPT` samples or more (the page
    /// takes it as it plays; a run without the page keeps only the end)
    pub pcm: Vec<i16>,
    /// the first channel of what went out in blocks of `TONE_BLOCK` samples: the block being
    /// filled, and the loudest whole one so far with its energy (`loudest_tone`)
    tone_fill: Vec<i16>, tone_best: Vec<i16>, tone_energy: f64,
    pub frames_out: u64,
    pub frames_in: u64,
    /// the last sample received, held while the input runs dry
    mic_last: i16,
    /// 16-bit single channel: the earlier sample of a FIFO word, waiting to follow the later one
    rx_held: Option<i16>,
    pub camera: CameraRx,
    pub log: bool,
    /// The APLL's frequency (from the analog block), the clock CLKM divides with CLKA_ENA set
    pub apll_hz: Option<f64>,
    /// The transmit FIFO has been filled since the transmitter started (see `tx_due`)
    tx_primed: bool,
}

impl I2s {
    pub fn new(index: u8) -> Self {
        let mut ram = RegRam::new();
        ram.write(0x08, 0x0000_0300);                      // CONF
        ram.write(0x20, 0x0000_1820);                      // FIFO_CONF
        ram.write(0x24, 64);                               // RXEOF_NUM
        ram.write(0xac, 0x0000_0002 | (1 << 20));          // CLKM_CONF
        ram.write(0xb0, 0x0041_0186);                      // SAMPLE_RATE_CONF: 16 bits, BCK divider 6
        ram.write(0xb4, 0x01ca_0520);                      // PDM_CONF
        ram.write(0xb8, 0x000f_01e0);                      // PDM_FREQ_CONF
        I2s { index, ram, int_raw: 0, int_ena: 0, tx_desc: 0, tx_pos: 0, tx_started: false, rx_desc: 0, rx_pos: 0, rx_started: false, tx_acc: 0, rx_acc: 0, rates_key: [u32::MAX; 4], rates: (0, 0),
              pcm: Vec::new(), tone_fill: Vec::new(), tone_best: Vec::new(), tone_energy: 0.0, frames_out: 0, frames_in: 0, mic_last: 0, rx_held: None, camera: CameraRx::default(), log: false, apll_hz: None, tx_primed: false }
    }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    fn conf(&self) -> u32 { self.ram.read(0x08) }
    pub fn tx_running(&self) -> bool { self.conf() & CONF_TX_START != 0 && self.tx_started && self.tx_desc != 0 }
    pub fn rx_running(&self) -> bool { self.conf() & CONF_RX_START != 0 && self.rx_started && self.rx_desc != 0 }
    /// LCD_EN and CAMERA_EN: the receiver samples a camera's parallel bus.
    pub fn camera_mode(&self) -> bool { self.ram.read(0xa8) & (CONF2_CAMERA_EN | CONF2_LCD_EN) == CONF2_CAMERA_EN | CONF2_LCD_EN }
    /// RXEOF_NUM: FIFO words between IN_SUC_EOF interrupts.
    pub fn rx_eof_num(&self) -> u32 { self.ram.read(0x24).max(1) }
    /// Camera bytes as FIFO words in memory order, by RX_FIFO_MOD (FIFO_CONF bits 18:16):
    /// esp32-camera ll_cam.c `i2s_sampling_mode_t` — byte s1 in bits 23:16, s2 in bits 7:0.
    pub fn camera_words(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mode = (self.ram.read(0x20) >> 16) & 7;
        let mut out = Vec::with_capacity(bytes.len() * 4);
        match mode {
            1 => {
                // SM_0A0B_0C0D: two bytes a word; an odd byte waits for its partner
                for &b in bytes {
                    match self.camera.last.take() { Some(a) => out.extend_from_slice(&[b, 0, a, 0]), None => self.camera.last = Some(b) }
                }
            }
            0 => {
                // SM_0A0B_0B0C: every byte starts a word that also holds the next one
                for &b in bytes {
                    if let Some(a) = self.camera.last { out.extend_from_slice(&[b, 0, a, 0]); }
                    self.camera.last = Some(b);
                }
            }
            _ => for &b in bytes { out.extend_from_slice(&[0, 0, b, 0]); },
        }
        out
    }

    /// The APLL's frequency changed (or was set): the rates are derived again.
    pub fn set_apll(&mut self, hz: Option<f64>) { if hz != self.apll_hz { self.apll_hz = hz; self.rates_key = [u32::MAX; 4]; } }
    /// The master clock after CLKM: 160 MHz (PLL / 2), or the APLL with CLKA_ENA (bit 21) set,
    /// divided by N + b / a.
    fn clkm_hz(&self) -> f64 {
        let c = self.ram.read(0xac);
        let (n, b, a) = ((c & 0xff).max(2) as f64, ((c >> 8) & 0x3f) as f64, ((c >> 14) & 0x3f) as f64);
        let source = match self.apll_hz { Some(apll) if c & (1 << 21) != 0 => apll, _ => 160_000_000.0 };
        source / (n + if a > 0.0 { b / a } else { 0.0 })
    }
    fn pdm_conf(&self) -> u32 { self.ram.read(0xb4) }
    /// Frames per second on the transmit side: BCK / (bits per channel × 2), or the PDM sample
    /// rate, or in LCD mode, which feeds the built-in DAC, BCK / 2 (ESP-IDF esp_driver_dac
    /// esp32/dac_dma.c `s_dac_dma_periph_set_clock`: WS = BCK / I2S_LL_AD_BCK_FACTOR; its test
    /// DAC_dma_convert_frequency_test counts WS).
    pub fn tx_rate(&self) -> u32 {
        let s = self.ram.read(0xb0);
        if self.pdm_conf() & 1 != 0 { return (self.ram.read(0xb8) & 0x3ff) * 100; }
        let (div, bits) = ((s & 0x3f).max(1) as f64, ((s >> 12) & 0x3f).max(8) as f64);
        let lcd = self.ram.read(0xa8) & (CONF2_LCD_EN | CONF2_CAMERA_EN) == CONF2_LCD_EN;
        (self.clkm_hz() / div / if lcd { 2.0 } else { bits * 2.0 }).round() as u32
    }
    /// Frames per second on the receive side; a PDM microphone is decimated by 64 (128 with the 16× sinc stage).
    pub fn rx_rate(&self) -> u32 {
        let s = self.ram.read(0xb0);
        let div = ((s >> 6) & 0x3f).max(1) as f64;
        let bck = self.clkm_hz() / div;
        if self.pdm_conf() & 2 != 0 { return (bck / if self.pdm_conf() & (1 << 24) != 0 { 128.0 } else { 64.0 }).round() as u32; }
        let bits = ((s >> 18) & 0x3f).max(8) as f64;
        (bck / (bits * 2.0)).round() as u32
    }
    /// A side's setup as the board sees it on the pins: PDM (PDM_CONF TX_PDM_EN, RX_PDM_EN),
    /// slave (CONF TX_SLAVE_MOD bit 6, RX_SLAVE_MOD bit 7), loopback (CONF SIG_LOOPBACK bit 18,
    /// `soc/i2s_struct.h`), its frame rate
    /// and its bit clock, CLKM / BCK_DIV (in PDM receive the PDM clock).
    pub fn side(&self, tx: bool) -> esp_soc::board::I2sSide {
        let s = self.ram.read(0xb0);
        let div = if tx { s & 0x3f } else { (s >> 6) & 0x3f }.max(1) as f64;
        let pdm = self.pdm_conf() & if tx { 1 } else { 2 } != 0;
        let slave = self.conf() & if tx { 1 << 6 } else { 1 << 7 } != 0;
        let other_master = self.conf() & if tx { 1 << 7 } else { 1 << 6 } == 0;
        esp_soc::board::I2sSide { pdm, slave, loopback: self.conf() & (1 << 18) != 0 && other_master, rate: if tx { self.tx_rate() } else { self.rx_rate() }, bck_hz: (self.clkm_hz() / div).round() as u32 }
    }
    /// (bytes per sample word in memory, channels per frame in memory) for a FIFO mode:
    /// 0 = 16-bit dual, 1 = 16-bit single, 2 = 32-bit dual, 3 = 32-bit single.
    fn layout(mode: u32) -> (u32, u32) { match mode & 3 { 0 => (2, 2), 1 => (2, 1), 2 => (4, 2), _ => (4, 1) } }
    pub fn tx_layout(&self) -> (u32, u32) { Self::layout(self.ram.read(0x20) >> 13) }
    pub fn rx_layout(&self) -> (u32, u32) { Self::layout(self.ram.read(0x20) >> 16) }
    pub fn tx_frame_bytes(&self) -> u32 { let (b, c) = self.tx_layout(); b * c }
    pub fn rx_frame_bytes(&self) -> u32 { let (b, c) = self.rx_layout(); b * c }

    /// (transmit, receive) frames per second, derived again only when a clock register changed.
    fn rates(&mut self) -> (u32, u32) {
        let key = [self.ram.read(0xac), self.ram.read(0xb0), self.ram.read(0xb4), self.ram.read(0xb8) ^ (self.ram.read(0xa8) & CONF2_LCD_EN) << 26];
        if key != self.rates_key { self.rates_key = key; self.rates = (self.tx_rate(), self.rx_rate()); }
        self.rates
    }
    /// CPU cycles until the transmitter has consumed `bytes` more (in whole frames, as `tx_due`
    /// counts them); None while it is stopped.
    pub fn tx_cycles_until(&mut self, bytes: u32, cpu_hz: u64) -> Option<u64> {
        if !self.tx_running() { return None; }
        if !self.tx_primed { return Some(1); }
        let (rate, fb) = (self.rates().0 as u64, self.tx_frame_bytes() as u64);
        Self::cycles_until(bytes, fb, rate, self.tx_acc, cpu_hz)
    }
    /// The same for the receiver.
    pub fn rx_cycles_until(&mut self, bytes: u32, cpu_hz: u64) -> Option<u64> {
        if !self.rx_running() { return None; }
        let (rate, fb) = (self.rates().1 as u64, self.rx_frame_bytes() as u64);
        Self::cycles_until(bytes, fb, rate, self.rx_acc, cpu_hz)
    }
    /// After `c` cycles a direction has moved fb·⌊(acc + c·rate·fb) / (fb·cpu_hz)⌋ bytes.
    fn cycles_until(bytes: u32, fb: u64, rate: u64, acc: u64, cpu_hz: u64) -> Option<u64> {
        if rate == 0 || fb == 0 { return None; }
        let need = (bytes as u64).div_ceil(fb) * fb * cpu_hz;
        Some(need.saturating_sub(acc).div_ceil(rate * fb).max(1))
    }
    /// Bytes the transmitter's DMA takes for `cycles` CPU cycles of time: as the line sends
    /// them, plus, when the transmitter starts, a FIFO's worth at once — the DMA fills the
    /// 64 × 32-bit transmit FIFO (ESP32 TRM, I2S) ahead of the line, so a descriptor is done
    /// (OUT_EOF) that long before its last frame leaves. Without the lead, a receiver started
    /// with the transmitter on the same clocks completes its descriptors in the same instant,
    /// and ESP-IDF 3.x's handler, which clears the status it reads again at its end, loses the
    /// receive half (its `in_suc_eof` arriving between its test and its clear). That the DMA
    /// keeps the FIFO full is a guess from the FIFO's purpose; the TRM does not say when it
    /// fetches.
    pub fn tx_due(&mut self, cycles: u64, cpu_hz: u64) -> u32 {
        if !self.tx_running() { self.tx_acc = 0; self.tx_primed = false; return 0; }
        let lead = if self.tx_primed { 0 } else { self.tx_primed = true; TX_FIFO_BYTES - TX_FIFO_BYTES % self.tx_frame_bytes().max(1) };
        self.tx_acc += lead as u64 * cpu_hz;
        self.tx_acc += cycles * self.rates().0 as u64 * self.tx_frame_bytes() as u64;
        let n = self.tx_acc / cpu_hz;
        self.tx_acc %= cpu_hz;
        // whole frames only; the remainder is carried
        let fb = self.tx_frame_bytes() as u64;
        self.tx_acc += (n % fb) * cpu_hz;
        (n - n % fb) as u32
    }
    pub fn rx_due(&mut self, cycles: u64, cpu_hz: u64) -> u32 {
        if !self.rx_running() { self.rx_acc = 0; return 0; }
        self.rx_acc += cycles * self.rates().1 as u64 * self.rx_frame_bytes() as u64;
        let n = self.rx_acc / cpu_hz;
        self.rx_acc %= cpu_hz;
        let fb = self.rx_frame_bytes() as u64;
        self.rx_acc += (n % fb) * cpu_hz;
        (n - n % fb) as u32
    }

    /// Bytes that leave the transmitter, as the DMA buffers held them: interleaved 16-bit
    /// samples, `channels()` a frame. The first in memory is taken as the left channel whatever
    /// TX_MSB_RIGHT and TX_RIGHT_FIRST say: a guess (ESP-IDF's HAL finds TX_MSB_RIGHT acting
    /// opposite to the TRM, [i2s_hal.c](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/esp_hal_i2s/i2s_hal.c#L159-L161)).
    pub fn samples_of(&self, data: &[u8]) -> Vec<i16> {
        let (word, channels) = self.tx_layout();
        let frame = (word * channels) as usize;
        let mut out = Vec::with_capacity(data.len() / word as usize);
        for f in data.chunks_exact(frame) {
            for w in f.chunks_exact(word as usize) {
                // 32-bit words carry the sample in their upper half
                out.push(if word == 2 { i16::from_le_bytes([w[0], w[1]]) } else { i16::from_le_bytes([w[2], w[3]]) });
            }
        }
        out
    }
    /// The mean level of the data line over each frame of `data`, -1 (low throughout) to 1: what
    /// a buzzer straight on the line hears of it (`PinSpeaker::line`). The top TX_BITS_MOD bits
    /// of each word in memory count; in PDM the line's density is the sample.
    pub fn line_levels(&self, data: &[u8]) -> Vec<f64> {
        let (word, channels) = self.tx_layout();
        if self.pdm_conf() & PDM_TX_EN != 0 {
            return self.samples_of(data).chunks_exact(channels as usize).map(|f| f.iter().map(|&v| v as f64).sum::<f64>() / f.len() as f64 / 32768.0).collect();
        }
        let bits = ((self.ram.read(0xb0) >> 12) & 0x3f).clamp(8, 8 * word);
        data.chunks_exact((word * channels) as usize).map(|f| {
            let ones: u32 = f.chunks_exact(word as usize).map(|w| (w.iter().rev().fold(0u64, |v, &b| v << 8 | b as u64) >> (8 * word - bits)).count_ones()).sum();
            2.0 * ones as f64 / (channels * bits) as f64 - 1.0
        }).collect()
    }
    /// The data output carries serial frames: neither PDM transmit nor LCD mode (CONF2 LCD_EN,
    /// on which the built-in DAC also depends) sends them.
    pub fn serial_out(&self) -> bool { self.pdm_conf() & PDM_TX_EN == 0 && self.ram.read(0xa8) & CONF2_LCD_EN == 0 }
    /// Frames per second on the transmit side, derived again only when a clock register changed.
    pub fn tx_frame_rate(&mut self) -> u32 { self.rates().0 }
    /// Samples that left the transmitter (`samples_of`, after what the board made of them):
    /// collect them as PCM.
    pub fn sent(&mut self, samples: &[i16]) {
        let channels = self.channels() as usize;
        for f in samples.chunks_exact(channels) {
            self.pcm.extend_from_slice(f);
            self.tone_sample(f[0]);
            self.frames_out += 1;
        }
        // whole frames are dropped from the front: PCM_KEPT is a multiple of every frame's samples
        if self.pcm.len() > 2 * PCM_KEPT { let n = self.pcm.len() - PCM_KEPT; self.pcm.drain(..n); }
    }
    /// What was sent before a reset, which the capture goes on from.
    pub fn keep_capture(&mut self, old: I2s) {
        (self.pcm, self.frames_out, self.tone_fill, self.tone_best, self.tone_energy) = (old.pcm, old.frames_out, old.tone_fill, old.tone_best, old.tone_energy);
    }
    fn tone_sample(&mut self, v: i16) {
        self.tone_fill.push(v);
        if self.tone_fill.len() < TONE_BLOCK { return; }
        let e = self.tone_fill.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>();
        // the later of two equally loud blocks, as `Iterator::max_by` picked over the whole capture
        if self.tone_best.is_empty() || e >= self.tone_energy { std::mem::swap(&mut self.tone_best, &mut self.tone_fill); self.tone_energy = e; }
        self.tone_fill.clear();
    }
    /// The tone of the loudest stretch of what was sent (the first channel's 4096-sample block of
    /// the highest RMS since power-on): the frequency of the strongest DFT bin from 20 Hz to
    /// half the rate, 5 Hz apart, and its block's peak; None for silence. For the run's report.
    pub fn loudest_tone(&self) -> Option<(f64, f64)> {
        let rate = f64::from(self.tx_rate().max(1));
        if self.tone_best.is_empty() { return None; }
        let block: Vec<f64> = self.tone_best.iter().map(|&v| f64::from(v)).collect();
        let block = &block[..];
        let peak = block.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if peak < 1.0 { return None; }
        let power = |hz: f64| {
            let w = 2.0 * std::f64::consts::PI * hz / rate;
            let (mut s1, mut s2) = (0.0, 0.0);
            for &x in block { let s0 = x + 2.0 * w.cos() * s1 - s2; s2 = s1; s1 = s0; }
            s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2
        };
        let hz = (4..(rate / 10.0) as usize).map(|k| k as f64 * 5.0).max_by(|a, b| power(*a).total_cmp(&power(*b)))?;
        Some((hz, 20.0 * (peak / 32768.0).log10()))
    }
    /// Channels per frame in `pcm`.
    pub fn channels(&self) -> u32 { self.tx_layout().1 }

    /// `bytes` of receive data in the layout the FIFO mode asks for, from `sound` (one sample a
    /// frame at the receive rate; when it runs dry the input fades to silence).
    pub fn receive(&mut self, bytes: u32, sound: &[i16]) -> Vec<u8> {
        let (word, channels) = self.rx_layout();
        let frame = word * channels;
        let mut out = Vec::with_capacity(bytes as usize);
        let mut sound = sound.iter().copied();
        // 16-bit single channel: the chip packs two samples into each 32-bit FIFO word, the
        // earlier one in the upper half; read as little-endian 16-bit words they come out as
        // s1 s0 s3 s2 … (measured on a Core2: project log, m5emu-patches.md §7). RX_MSB_RIGHT, which
        // ESP-IDF sets for 16-bit slots, does not change that: "the data of tx/rx channels are
        // flipped on ESP32" in ESP-IDF's test I2S_mono_stereo_loopback_test.
        let pairs = word == 2 && channels == 1;
        for _ in 0..bytes / frame {
            let s = match (pairs, self.rx_held.take()) {
                (true, Some(earlier)) => earlier,
                (true, None) => { let earlier = self.next_sample(&mut sound); let later = self.next_sample(&mut sound); self.rx_held = Some(earlier); later }
                (false, _) => self.next_sample(&mut sound),
            }.to_le_bytes();
            for _ in 0..channels { if word == 2 { out.extend_from_slice(&s); } else { out.extend_from_slice(&[0, 0, s[0], s[1]]); } }
            self.frames_in += 1;
        }
        out
    }
    /// `bytes` of receive data from stereo frames on the line (left, right): both slots in a dual
    /// layout, in a single one the slot RX_CHAN_MOD (CONF_CHAN 4:3) names, 1 the right one, else
    /// the left (ESP-IDF `i2s_ll_rx_select_std_slot`).
    pub fn receive_line(&mut self, bytes: u32, line: &[[i16; 2]]) -> Vec<u8> {
        let (word, channels) = self.rx_layout();
        if channels == 1 {
            let right = usize::from((self.ram.read(0x2c) >> 3) & 3 == 1);
            let sound: Vec<i16> = line.iter().map(|f| f[right]).collect();
            return self.receive(bytes, &sound);
        }
        self.frames_in += line.len() as u64;
        line.iter().flatten().flat_map(|v| { let s = v.to_le_bytes(); if word == 2 { vec![s[0], s[1]] } else { vec![0, 0, s[0], s[1]] } }).take(bytes as usize).collect()
    }
    /// `bytes` of receive data in a 32-bit layout from a TDM source's slots (`wire`, a frame's
    /// slots one after another, `per_word` of them in each 32-bit word): each word holds the slots
    /// as they arrive, the earlier in the upper bits, and the words of a frame land in memory
    /// right channel first. The Korvo's ESP-Skainet firmware (ESP-IDF 3.2, 32-bit stereo receive
    /// from an ES7210 in 16-bit TDM) reads its frames that way: `recsrc.c` takes the echo
    /// reference from int16 3 of 4 (`rsp_in[4 * i + 2]`), which is slot 1, the ES7210's MIC3 that
    /// the board wires to the speaker. The order is derived from that firmware, not from the TRM.
    pub fn receive_tdm(&mut self, bytes: u32, wire: &[i16], per_word: usize) -> Vec<u8> {
        let (word, channels) = self.rx_layout();
        let (channels, per_word) = (channels as usize, per_word.max(1));
        let slots = channels * per_word;
        let mut out = Vec::with_capacity(bytes as usize);
        for f in 0..(bytes / (word * channels as u32)) as usize {
            let frame = |k: usize| wire.get(f * slots + k).copied().unwrap_or(0) as u16 as u32;
            for ch in (0..channels).rev() {
                let w = if per_word == 2 { frame(2 * ch) << 16 | frame(2 * ch + 1) } else { frame(ch) << 16 };
                out.extend_from_slice(&w.to_le_bytes());
            }
            self.frames_in += 1;
        }
        out
    }
    /// How many samples `receive` takes for `bytes`: one a frame, but in the packed 16-bit single
    /// channel layout two at the start of each FIFO word.
    pub fn samples_needed(&self, bytes: u32) -> usize {
        let (word, channels) = self.rx_layout();
        let frames = bytes / (word * channels);
        if !(word == 2 && channels == 1) { return frames as usize; }
        (frames.saturating_sub(self.rx_held.is_some() as u32).div_ceil(2) * 2) as usize
    }
    fn next_sample(&mut self, sound: &mut impl Iterator<Item = i16>) -> i16 {
        self.mic_last = sound.next().unwrap_or((self.mic_last as i32 * 7 / 8) as i16);
        self.mic_last
    }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0c => self.int_raw,
            0x10 => self.int_raw & self.int_ena,
            0x14 => self.int_ena,
            // STATE: TX_IDLE (bit 0) while the transmitter has nothing to send. esp-hal waits for
            // the bit to clear after TX_START and takes its return as the end of a transfer.
            0xbc => !self.tx_running() as u32,
            0xfc => 0x0150_3040 | 0x0000_0000,
            // CONF, FIFO_CONF, RXEOF_NUM, the DMA links and EOF descriptors, LC_CONF, CONF2 .. PDM_FREQ_CONF: kept and used
            0x08 | 0x20 | 0x24 | 0x30..=0x3c | 0x60 | 0xa8..=0xb8 => self.ram.read(off),
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if self.log { eprintln!("[i2s{}] {:#04x} <- {:#010x}", self.index, off, v); }
        match off {
            0x08 => {
                // reset bits are pulses: writing 1 resets, the driver writes 0 afterwards
                if v & 1 != 0 { self.tx_acc = 0; }
                if v & 2 != 0 { self.rx_acc = 0; }
                self.ram.write(off, v);
            }
            0x14 => self.int_ena = v,
            0x18 => self.int_raw &= !v,
            0x30 => {
                if v & LINK_STOP != 0 { self.tx_started = false; }
                if v & (LINK_START | LINK_RESTART) != 0 { self.tx_started = true; self.tx_desc = crate::periph::DMA_ADDR_BASE | (v & 0xf_ffff); self.tx_pos = 0; }
                self.ram.write(off, v & 0xf_ffff);
            }
            0x34 => {
                if v & LINK_STOP != 0 { self.rx_started = false; }
                if v & (LINK_START | LINK_RESTART) != 0 { self.rx_started = true; self.rx_desc = crate::periph::DMA_ADDR_BASE | (v & 0xf_ffff); self.rx_pos = 0; self.rx_held = None; }
                self.ram.write(off, v & 0xf_ffff);
            }
            0x60 => {
                // LC_CONF: IN_RST (0) / OUT_RST (1) reset the DMA state machines
                if v & 1 != 0 { self.rx_started = false; self.rx_desc = 0; self.rx_pos = 0; self.camera.since_eof = 0; self.camera.last = None; }
                if v & 2 != 0 { self.tx_started = false; self.tx_desc = 0; self.tx_pos = 0; }
                self.ram.write(off, v);
            }
            0x20 | 0x24 | 0xa8..=0xb8 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
    }
}

impl Device for I2s {
    fn read(&mut self, off: u32) -> u32 { I2s::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { I2s::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_bytes_are_packed_as_esp32_camera_samples_them() {
        let mut i = I2s::new(0);
        assert!(!i.camera_mode());
        i.write(0xa8, CONF2_LCD_EN | CONF2_CAMERA_EN);       // ll_cam_config
        assert!(i.camera_mode());
        i.write(0x20, (3 << 16) | (1 << 20));               // SM_0A00_0B00
        assert_eq!(i.camera_words(&[0x11, 0x22]), [0, 0, 0x11, 0, 0, 0, 0x22, 0]);
        i.write(0x20, (1 << 16) | (1 << 20));               // SM_0A0B_0C0D
        assert_eq!(i.camera_words(&[0x11, 0x22, 0x33]), [0x22, 0, 0x11, 0]);
        assert_eq!(i.camera_words(&[0x44]), [0x44, 0, 0x33, 0], "an odd byte waits for the next");
        let mut i = I2s::new(0);
        i.write(0x20, 1 << 20);                              // SM_0A0B_0B0C
        assert_eq!(i.camera_words(&[1, 2, 3]), [2, 0, 1, 0, 3, 0, 2, 0]);
        // esp32-camera's filters read sample1 (bits 23:16) and sample2 (bits 7:0) back
        let w = u32::from_le_bytes([2, 0, 1, 0]);
        assert_eq!(((w >> 16) & 0xff, w & 0xff), (1, 2));
    }

    #[test]
    fn the_apll_clocks_the_master_clock_when_clka_ena_is_set() {
        let mut i = I2s::new(0);
        // 16 kHz, 16-bit stereo from a 16.384 MHz APLL: CLKM / 4, BCK / 8, 32 bits a frame
        i.write(0xac, 4 | (1 << 14) | (1 << 21));
        i.write(0xb0, 8 | (8 << 6) | (16 << 12) | (16 << 18));
        assert_eq!(i.tx_rate(), 160_000_000 / 4 / 8 / 32, "no APLL configured: the PLL");
        i.set_apll(Some(16_384_000.0));
        assert_eq!((i.tx_rate(), i.rx_rate()), (16_000, 16_000));
        i.write(0xac, 4 | (1 << 14));
        assert_eq!(i.tx_rate(), 160_000_000 / 4 / 8 / 32, "CLKA_ENA clear: the PLL again");
    }

    #[test]
    fn rates_follow_the_dividers_for_pcm_and_pdm() {
        let mut i = I2s::new(0);
        // 44.1 kHz stereo 16-bit: 160 MHz / (14 + 10/58) / 8 / 32
        i.write(0xac, 14 | (10 << 8) | (58 << 14) | (1 << 20));
        i.write(0xb0, 8 | (8 << 6) | (16 << 12) | (16 << 18));
        assert_eq!(i.tx_rate(), 44_100);
        // PDM receive at 16 kHz: BCK = 16 kHz × 64
        i.write(0xb4, 0x2);
        i.write(0xac, 39 | (1 << 8) | (16 << 14) | (1 << 20));
        i.write(0xb0, 4 | (4 << 6) | (16 << 12) | (16 << 18));
        assert!((i.rx_rate() as i32 - 16_000).abs() < 20, "{}", i.rx_rate());
    }

    #[test]
    fn transmit_pace_and_capture() {
        let mut i = I2s::new(0);
        i.write(0xac, 14 | (10 << 8) | (58 << 14) | (1 << 20));
        i.write(0xb0, 8 | (8 << 6) | (16 << 12) | (16 << 18));
        i.write(0x20, 0x1820);                              // 16-bit dual
        assert_eq!(i.tx_due(240_000_000, 240_000_000), 0, "not started");
        i.write(0x30, LINK_START | 0xb_0000);
        i.write(0x08, CONF_TX_START);
        assert_eq!(i.tx_due(240_000_000, 240_000_000), 44_100 * 4 + TX_FIFO_BYTES, "a second of frames and the FIFO filled at the start");
        assert_eq!(i.tx_due(240_000_000, 240_000_000), 44_100 * 4, "then the line's pace");
        let samples = i.samples_of(&[0x34, 0x12, 0xfe, 0xff, 0x00, 0x80, 0xff, 0x7f]);
        i.sent(&samples);
        assert_eq!((i.pcm.as_slice(), i.frames_out, i.channels()), (&[0x1234, -2, i16::MIN, i16::MAX][..], 2, 2));
    }

    #[test]
    fn a_long_capture_keeps_its_end_and_its_loudest_tone() {
        let mut i = I2s::new(0);
        i.write(0xac, 14 | (10 << 8) | (58 << 14) | (1 << 20));
        i.write(0xb0, 8 | (8 << 6) | (16 << 12) | (16 << 18));
        i.write(0x20, 0x1820);                              // 16-bit dual
        // a 1 kHz tone at half scale in the left channel early on, then quiet sound for long
        let frames = |hz: f64, amp: f64, n: usize, from: usize| -> Vec<u8> {
            (from..from + n).flat_map(|k| {
                let v = (amp * (2.0 * std::f64::consts::PI * hz * k as f64 / 44_100.0).sin()) as i16;
                [v.to_le_bytes(), 0i16.to_le_bytes()].concat()
            }).collect()
        };
        i.sent(&i.samples_of(&frames(1000.0, 16384.0, 3 * TONE_BLOCK, 0)));
        for n in 0..8 { i.sent(&i.samples_of(&frames(300.0, 1000.0, PCM_KEPT / 2, n * PCM_KEPT / 2))); }
        assert!(i.pcm.len() <= 2 * PCM_KEPT && i.pcm.len() >= PCM_KEPT, "{}", i.pcm.len());
        assert_eq!(i.frames_out as usize, 3 * TONE_BLOCK + 4 * PCM_KEPT);
        let (hz, db) = i.loudest_tone().unwrap();
        assert_eq!(hz, 1000.0);
        assert!((db + 6.0).abs() < 0.1, "{db}");
    }

    #[test]
    fn a_tdm_source_fills_32_bit_words_right_channel_first() {
        let mut i = I2s::new(1);
        i.write(0x20, 2 << 16);                             // receive 32-bit dual
        let d = i.receive_tdm(8, &[10, 11, 12, 13], 2);
        let as_read: Vec<i16> = d.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        assert_eq!(as_read, [13, 12, 11, 10], "the Korvo's rsp_in[4i + 2] is slot 1");
    }

    #[test]
    fn the_board_s_sound_goes_into_the_receive_layout() {
        let mut i = I2s::new(0);
        i.write(0xb4, 0x2);
        i.write(0xac, 39 | (1 << 8) | (16 << 14) | (1 << 20));
        i.write(0xb0, 4 | (4 << 6) | (16 << 12) | (16 << 18));
        i.write(0x20, 0x1820);                              // receive 16-bit dual
        let d = i.receive(8, &[100, 200]);
        let as_read: Vec<i16> = d.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        assert_eq!(as_read, [100, 100, 200, 200], "one sample a frame, in both channels");
        let d = i.receive(4, &[]);
        assert_eq!(i16::from_le_bytes([d[0], d[1]]), 175, "nothing on the input: it fades");
    }

    #[test]
    fn sixteen_bit_single_channel_packs_the_earlier_sample_into_the_upper_half() {
        let mut i = I2s::new(0);
        i.write(0xb4, 0x2);
        i.write(0xac, 39 | (1 << 8) | (16 << 14) | (1 << 20));
        i.write(0xb0, 4 | (4 << 6) | (16 << 12) | (16 << 18));
        i.write(0x20, 0x1820 | (1 << 16));                  // receive 16-bit single
        let d = i.receive(16, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let words: Vec<u32> = d.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        // each FIFO word: earlier sample in bits 31..16, later one in bits 15..0
        assert_eq!(words, [0x0001_0002, 0x0003_0004, 0x0005_0006, 0x0007_0008]);
        let as_read: Vec<i16> = d.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        assert_eq!(as_read, [2, 1, 4, 3, 6, 5, 8, 7], "what a driver sees that reads 16-bit words in memory order");
        // the same stream whatever the size of the pieces the DMA model asks for
        assert_eq!((i.samples_needed(2), i.samples_needed(4)), (2, 2));
        let mut d = i.receive(2, &[11, 12]);
        assert_eq!((i.samples_needed(2), i.samples_needed(6)), (0, 2), "one sample is held for the next frame");
        d.extend(i.receive(6, &[13, 14]));
        d.extend(i.receive(4, &[15, 16]));
        let as_read: Vec<i16> = d.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        assert_eq!(as_read, [12, 11, 14, 13, 16, 15]);
        // RX_MSB_RIGHT changes nothing of it (ESP-IDF's I2S_mono_stereo_loopback_test)
        let conf = i.read(0x08);
        i.write(0x08, conf | 1 << 17);
        let d = i.receive(8, &[21, 22, 23, 24]);
        let as_read: Vec<i16> = d.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        assert_eq!(as_read, [22, 21, 24, 23]);
    }
}
