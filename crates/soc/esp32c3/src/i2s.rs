//! I2S of the ESP32-C3 through its GDMA (peripheral 3, `SOC_GDMA_TRIG_PERIPH_I2S0`). The C3's I2S
//! is the S3's block (`soc/esp32c3/register/soc/i2s_reg.h` has the S3's layout: TX/RX_CONF with
//! the self-clearing UPDATE bits the driver polls, the clock dividers in TX/RX_CLKM_CONF and
//! CLKM_DIV_CONF, the TDM control), so `esp_periph::I2s` paces the frames; this moves them between
//! the descriptors in internal SRAM and the board, as the C5's and the S3's DMA pumps do: TX
//! frames to whatever hangs on the pin of `I2SO_SD_OUT` (signal 15), RX frames from the pin of
//! `I2SI_SD_IN` (signal 15; `soc/esp32c3/include/soc/gpio_sig_map.h`).
use crate::bus::SocBus;

const GDMA_I2S0: u32 = 3;
const SIG_I2S_SD: u32 = 15;

impl SocBus {
    pub(crate) fn i2s_step(&mut self, cycles: u64) {
        if !self.periph.i2s.tx_running() && !self.periph.i2s.rx_running() { return; }
        self.i2s_tx(cycles);
        self.i2s_rx(cycles);
    }

    fn i2s_tx(&mut self, cycles: u64) {
        let i2s = &mut self.periph.i2s;
        let (frames, bpf, sample_bytes) = (i2s.frames_due(cycles), i2s.bytes_per_frame as usize, i2s.sample_bytes());
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.gdma.state.out_channel_for(GDMA_I2S0) else { return };
        let mut c = self.periph.gdma.state.out[ch];
        let int_before = c.int_raw;
        let bytes = c.pull(self, frames as usize * bpf, false);
        self.periph.gdma.state.out[ch] = c;
        if c.int_raw != int_before { self.irq_dirty = true; }
        let mut samples = esp_periph::i2s::frame_samples(&bytes, bpf, sample_bytes);
        if !samples.is_empty() {
            if let Some(pin) = self.periph.gpio.pin_for_signal(SIG_I2S_SD) {
                let rate = self.periph.i2s.sample_rate;
                self.board.i2s_output(pin, rate, 1, &mut samples);
            }
            let i2s = &mut self.periph.i2s;
            i2s.frames_out += samples.len() as u64;
            i2s.pcm.extend_from_slice(&samples);
            if i2s.pcm.len() > 1 << 16 { let n = i2s.pcm.len() - (1 << 15); i2s.pcm.drain(..n); }
        }
    }

    fn i2s_rx(&mut self, cycles: u64) {
        let frames = self.periph.i2s.rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (self.periph.i2s.rx_rate(), self.periph.i2s.rx_slots(), self.periph.i2s.rx_eof_bytes());
        let Some(ch) = self.periph.gdma.state.in_channel_for(GDMA_I2S0) else { return };
        let sel = self.periph.gpio.func_in_sel[SIG_I2S_SD as usize];
        let routed = self.periph.gpio.input_select;
        let pin = (sel & routed != 0).then_some((sel & (routed - 1)) as u8).filter(|&p| p < 22);
        let wire = pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]);
        let data = self.periph.i2s.rx_pack(&wire);
        self.scatter_in(ch, &data, eof);
        self.irq_dirty = true;
    }

    /// Received bytes into the IN chain (`GdmaInCh::push`): each descriptor filled to its size,
    /// or closed with SUC_EOF after `eof` bytes (RXEOF_NUM).
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) {
        let mut r = self.periph.gdma.state.inp[ch];
        r.push(self, data, eof, false);
        self.periph.gdma.state.inp[ch] = r;
    }
}
