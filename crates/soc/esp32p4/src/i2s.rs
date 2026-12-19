//! I2S0..2 through the AHB DMA: the S3's I2S model (`esp_periph::I2s`, whose registers the P4's
//! match except the clock dividers, which live in HP_SYS_CLKRST here and are mirrored into it,
//! `periph::Peripherals::write32`) paces the frames; this moves them between the DMA descriptors
//! and the board, as the C5's pump does. Port n is AHB DMA peripheral 3 + n
//! (`SOC_GDMA_TRIG_PERIPH_I2Sn`, esp_hal_dma `esp32p4/include/hal/gdma_channel.h`); its data
//! line is matrix signal 28, 34 or 40 (`I2Sn_O_SD_PAD_OUT_IDX` / `I2Sn_I_SD_PAD_IN_IDX`,
//! `include/soc/gpio_sig_map.h`).
use crate::bus::SocBus;

const SIG_SD: [u32; 3] = [28, 34, 40];

impl SocBus {

    /// The pad the GPIO matrix routes output `signal` to (`GPIO_FUNCn_OUT_SEL_CFG` at 0x558 + 4n).
    fn pad_for_output(&mut self, signal: u32) -> Option<u8> { (0..57u8).find(|&n| self.periph.gpio.read(0x558 + 4 * n as u32) & 0x1ff == signal) }
    /// The pad input `signal` takes (`GPIO_FUNCm_IN_SEL_CFG` at 0x158 + 4m, pad in bits 5:0).
    fn pad_for_input(&mut self, signal: u32) -> Option<u8> { let v = self.periph.gpio.read(0x158 + 4 * signal) & 0x3f; (v < 57).then_some(v as u8) }

    pub(crate) fn i2s_step(&mut self, cycles: u64) {
        for port in 0..3 {
            self.i2s_tx(port, cycles);
            self.i2s_rx(port, cycles);
        }
    }

    fn i2s_tx(&mut self, port: usize, cycles: u64) {
        let i2s = &mut self.periph.i2s[port];
        let (frames, bpf, sample_bytes) = (i2s.frames_due(cycles), i2s.bytes_per_frame as usize, i2s.sample_bytes());
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.ahb_dma.inner.gdma.out_channel_for(3 + port as u32) else { return };
        let mut c = self.periph.ahb_dma.inner.gdma.out[ch];
        let int_before = c.int_raw;
        let bytes = c.pull(self, frames as usize * bpf, false);
        self.periph.ahb_dma.inner.gdma.out[ch] = c;
        if c.int_raw != int_before { self.irq_dirty = true; }
        let mut samples = esp_periph::i2s::frame_samples(&bytes, bpf, sample_bytes);
        if !samples.is_empty() {
            if let Some(pin) = self.pad_for_output(SIG_SD[port]) {
                let rate = self.periph.i2s[port].sample_rate;
                self.board.i2s_output(pin, rate, 1, &mut samples);
            }
            let i2s = &mut self.periph.i2s[port];
            i2s.frames_out += samples.len() as u64;
        }
    }

    fn i2s_rx(&mut self, port: usize, cycles: u64) {
        let frames = self.periph.i2s[port].rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (self.periph.i2s[port].rx_rate(), self.periph.i2s[port].rx_slots(), self.periph.i2s[port].rx_eof_bytes());
        let Some(ch) = self.periph.ahb_dma.inner.gdma.in_channel_for(3 + port as u32) else { return };
        let pin = self.pad_for_input(SIG_SD[port]);
        let wire = pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]);
        let data = self.periph.i2s[port].rx_pack(&wire);
        self.scatter_in(ch, &data, eof);
        self.irq_dirty = true;
    }

    /// Received bytes into the IN chain (`GdmaInCh::push`): each descriptor filled to its size,
    /// or closed with SUC_EOF after `eof` bytes (RXEOF_NUM).
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) {
        let mut r = self.periph.ahb_dma.inner.gdma.inp[ch];
        r.push(self, data, eof, false);
        self.periph.ahb_dma.inner.gdma.inp[ch] = r;
    }
}
