//! I2S0/1 through the AHB DMA, as on the P4 (`esp32p4/src/i2s.rs`): the S3's I2S model paces the
//! frames, its clock dividers mirrored in from HP_SYS_CLKRST (`periph::Peripherals::write32`);
//! this moves them between the DMA descriptors and the board. Port n is the model's AHB DMA
//! peripheral `S31AhbDma::i2s_peri(n)` (the S31's ids 1..4 and 5..8); its data line is matrix
//! signal 28 or 34 (`I2Sn_O_SD_PAD_OUT_IDX` / `I2Sn_I_SD_PAD_IN_IDX`, `include/soc/gpio_sig_map.h`),
//! routed through the S31's own matrix registers (out-select at 0xAF4 + 4n, in-select at
//! 0x2F4 + 4 × signal), which reach the pins above 48 the board's codec sits on.
use crate::bus::SocBus;

const SIG_SD: [u32; 2] = [28, 34];
/// GPIO pads of the S31 (`SOC_GPIO_PIN_COUNT`).
const PADS: u8 = 63;

impl SocBus {

    /// The pad the GPIO matrix routes output `signal` to (`GPIO_FUNCn_OUT_SEL_CFG` at 0x558 + 4n).
    fn pad_for_output(&mut self, signal: u32) -> Option<u8> { (0..PADS).find(|&n| esp_periph::Device::read(&mut self.periph.gpio_s31, 0xaf4 + 4 * n as u32) & 0x1ff == signal) }
    /// The pad input `signal` takes (`GPIO_FUNCm_IN_SEL_CFG` at 0x2F4 + 4m, pad in bits 5:0).
    fn pad_for_input(&mut self, signal: u32) -> Option<u8> { let v = esp_periph::Device::read(&mut self.periph.gpio_s31, 0x2f4 + 4 * signal) & 0x3f; (v < PADS as u32).then_some(v as u8) }

    /// Tell the board which side of port `port` moves data and which I2S clocks the GPIO matrix
    /// puts on the pads (`esp_soc::board::I2sPins`): I2Sn_O_BCK 25 + 6n, I2Sn_O_WS 27 + 6n,
    /// I2Sn_I_BCK 29 + 6n, I2Sn_I_WS 30 + 6n ([gpio_sig_map.h](https://github.com/espressif/esp-idf/blob/910013c2c49e0c1fd10448d788b15ef71490a592/components/soc/esp32s31/include/soc/gpio_sig_map.h#L64-L87)).
    fn i2s_pins(&mut self, port: usize, tx: bool) {
        use esp_soc::board::I2sClockKind::{Bck, Ws};
        const SIGNALS: [(u32, u8, bool, esp_soc::board::I2sClockKind); 8] = [(25, 0, true, Bck), (27, 0, true, Ws), (29, 0, false, Bck), (30, 0, false, Ws), (31, 1, true, Bck), (33, 1, true, Ws), (35, 1, false, Bck), (36, 1, false, Ws)];
        let sel: Vec<u32> = (0..PADS).map(|n: u8| esp_periph::Device::read(&mut self.periph.gpio_s31, 0xaf4 + 4 * n as u32) & 0x1ff).collect();
        let pins = esp_soc::board::I2sPins::of(port as u8, tx, sel.len() as u8, |p| sel[p as usize], &SIGNALS, |u, t| self.periph.i2s[u as usize].i2s.side(t));
        self.board.i2s_pins(&pins);
    }

    pub(crate) fn i2s_step(&mut self, cycles: u64) {
        for port in 0..2 {
            self.i2s_tx(port, cycles);
            self.i2s_rx(port, cycles);
        }
    }

    fn i2s_tx(&mut self, port: usize, cycles: u64) {
        let i2s = &mut self.periph.i2s[port].i2s;
        let (frames, bpf) = (i2s.frames_due(cycles), i2s.bytes_per_frame as usize);
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.ahb_dma.dma.inner.gdma.out_channel_for(crate::periph::S31AhbDma::i2s_peri(port)) else { return };
        let mut c = self.periph.ahb_dma.dma.inner.gdma.out[ch];
        let int_before = c.int_raw;
        let bytes = c.pull(self, frames as usize * bpf, false);
        self.periph.ahb_dma.dma.inner.gdma.out[ch] = c;
        if c.int_raw != int_before { self.irq_dirty = true; }
        let pin = self.pad_for_output(SIG_SD[port]);
        if pin.is_some() { self.i2s_pins(port, true); }
        for to in 0..2 {
            if !self.periph.gpio_s31.g.loops(SIG_SD[to], SIG_SD[port]) { continue; }
            let r = &self.periph.i2s[to].i2s;
            let want = if r.rx_running() { r.rx_slots() as usize } else { 0 };
            self.i2s_loop.send(&self.periph.i2s[port].i2s, &bytes, to, want);
        }
        esp_soc::audio::i2s_transmit(&mut self.periph.i2s[port].i2s, &bytes, pin, &mut *self.board, &mut self.pwm.speaker, self.cycles);
    }

    fn i2s_rx(&mut self, port: usize, cycles: u64) {
        let frames = self.periph.i2s[port].i2s.rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (self.periph.i2s[port].i2s.rx_rate(), self.periph.i2s[port].i2s.rx_slots(), self.periph.i2s[port].i2s.rx_eof_bytes());
        let Some(ch) = self.periph.ahb_dma.dma.inner.gdma.in_channel_for(crate::periph::S31AhbDma::i2s_peri(port)) else { self.irq_dirty |= self.periph.i2s[port].i2s.rx_untaken(frames); return };
        let pin = self.pad_for_input(SIG_SD[port]);
        if pin.is_some() { self.i2s_pins(port, false); }
        let looped = (0..2).any(|from| self.periph.gpio_s31.g.loops(SIG_SD[port], SIG_SD[from]));
        let wire = if looped { self.i2s_loop.receive(port, frames * slots as usize) } else { pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]) };
        let data = self.periph.i2s[port].i2s.rx_pack(&wire);
        let taken = self.scatter_in(ch, &data, eof);
        self.periph.i2s[port].i2s.rx_taken(data.len(), taken);
        self.irq_dirty = true;
    }

    /// Received bytes into the IN chain (`GdmaInCh::push`): each descriptor filled to its size,
    /// or closed with SUC_EOF after `eof` bytes (RXEOF_NUM). The bytes the chain took.
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) -> usize {
        let mut r = self.periph.ahb_dma.dma.inner.gdma.inp[ch];
        let taken = r.push(self, data, eof, false);
        self.periph.ahb_dma.dma.inner.gdma.inp[ch] = r;
        taken
    }
}

#[cfg(test)]
mod tests {
    use esp_soc::audio::testing::{frame_bytes, start_16k_stereo, FRAMES, HalfVolume, Played};

    /// Frames through the AHB DMA reach the part on the pad the matrix routes I2S1's data
    /// output to, and the host hears what that part made of them.
    #[test]
    fn transmitted_frames_reach_the_amplifier_and_the_host() {
        let played = Played::default();
        let mut bus = crate::bus::SocBus::new(4 << 20, 0, [0; 6]);
        bus.board = Box::new(HalfVolume { pin: 53, played: played.clone() });
        let (desc, buf) = (crate::bus::SRAM_LOW + 0x1000, crate::bus::SRAM_LOW + 0x1000 + 0x100);
        for (k, b) in frame_bytes().chunks(4).enumerate() { emu_core::Bus::write32(&mut bus, buf + 4 * k as u32, u32::from_le_bytes(b.try_into().unwrap())).unwrap(); }
        for (o, v) in [(0, (1 << 31) | (1 << 30) | (16 << 12) | 16), (4, buf), (8, 0)] { emu_core::Bus::write32(&mut bus, desc + o, v).unwrap(); }
        esp_periph::Device::write(&mut bus.periph.gpio_s31, 0xaf4 + 4 * 53, super::SIG_SD[1]);
        let ch = &mut bus.periph.ahb_dma.dma.inner.gdma.out[0];
        ch.running = true; ch.peri_sel = crate::periph::S31AhbDma::i2s_peri(1); ch.desc = desc;
        start_16k_stereo(&mut bus.periph.i2s[1].i2s);
        bus.i2s_step(crate::periph::CPU_HZ * 4 / 16_000);
        assert_eq!(played.lock().unwrap().as_slice(), [(53, 16_000, 2, FRAMES.to_vec())], "every slot of each frame");
        assert_eq!(esp_soc::SocBus::take_audio(&mut bus), Some((FRAMES.map(|v| v / 2).to_vec(), 16_000, 2)), "the host hears the amplifier");
        assert_eq!(esp_soc::SocBus::take_audio(&mut bus), None, "once");
    }
}
