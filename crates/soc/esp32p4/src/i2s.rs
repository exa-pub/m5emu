//! I2S0..2 through the AHB DMA: the S3's I2S model (`esp_periph::I2s`, in the P4's moved
//! layout, `I2sLayout::Moved`; the clock dividers live in HP_SYS_CLKRST here and are mirrored
//! into it, `periph::Peripherals::write32`) paces the frames; this moves them between the DMA
//! descriptors and the board, as the C5's pump does. Port n is AHB DMA peripheral 3 + n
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

    /// Tell the board which side of port `port` moves data and which I2S clocks the GPIO matrix
    /// puts on the pads (`esp_soc::board::I2sPins`): I2Sn_O_BCK 25 + 6n, I2Sn_O_WS 27 + 6n,
    /// I2Sn_I_BCK 29 + 6n, I2Sn_I_WS 30 + 6n ([gpio_sig_map.h](https://github.com/espressif/esp-idf/blob/67c1de1eebe095d554d281952fde63c16ee2dca0/components/soc/esp32p4/include/soc/gpio_sig_map.h#L57-L92)).
    fn i2s_pins(&mut self, port: usize, tx: bool) {
        use esp_soc::board::I2sClockKind::{Bck, Ws};
        const SIGNALS: [(u32, u8, bool, esp_soc::board::I2sClockKind); 12] = [(25, 0, true, Bck), (27, 0, true, Ws), (29, 0, false, Bck), (30, 0, false, Ws), (31, 1, true, Bck), (33, 1, true, Ws), (35, 1, false, Bck), (36, 1, false, Ws), (37, 2, true, Bck), (39, 2, true, Ws), (41, 2, false, Bck), (42, 2, false, Ws)];
        let sel: Vec<u32> = (0..57).map(|n: u8| self.periph.gpio.read(0x558 + 4 * n as u32) & 0x1ff).collect();
        let pins = esp_soc::board::I2sPins::of(port as u8, tx, sel.len() as u8, |p| sel[p as usize], &SIGNALS, |u, t| self.periph.i2s[u as usize].side(t));
        self.board.i2s_pins(&pins);
    }

    pub(crate) fn i2s_step(&mut self, cycles: u64) {
        for port in 0..3 {
            self.i2s_tx(port, cycles);
            self.i2s_rx(port, cycles);
        }
    }

    fn i2s_tx(&mut self, port: usize, cycles: u64) {
        let i2s = &mut self.periph.i2s[port];
        let (frames, bpf) = (i2s.frames_due(cycles), i2s.bytes_per_frame as usize);
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.ahb_dma.inner.gdma.out_channel_for(3 + port as u32) else { return };
        let mut c = self.periph.ahb_dma.inner.gdma.out[ch];
        let int_before = c.int_raw;
        let bytes = c.pull(self, frames as usize * bpf, false);
        self.periph.ahb_dma.inner.gdma.out[ch] = c;
        if c.int_raw != int_before { self.irq_dirty = true; }
        let pin = self.pad_for_output(SIG_SD[port]);
        if pin.is_some() { self.i2s_pins(port, true); }
        for to in 0..3 {
            if !self.periph.gpio.loops(SIG_SD[to], SIG_SD[port]) { continue; }
            let r = &self.periph.i2s[to];
            let want = if r.rx_running() { r.rx_slots() as usize } else { 0 };
            self.i2s_loop.send(&self.periph.i2s[port], &bytes, to, want);
        }
        esp_soc::audio::i2s_transmit(&mut self.periph.i2s[port], &bytes, pin, &mut *self.board, &mut self.pwm.speaker, self.cycles);
    }

    fn i2s_rx(&mut self, port: usize, cycles: u64) {
        let frames = self.periph.i2s[port].rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (self.periph.i2s[port].rx_rate(), self.periph.i2s[port].rx_slots(), self.periph.i2s[port].rx_eof_bytes());
        let Some(ch) = self.periph.ahb_dma.inner.gdma.in_channel_for(3 + port as u32) else { self.irq_dirty |= self.periph.i2s[port].rx_untaken(frames); return };
        let pin = self.pad_for_input(SIG_SD[port]);
        if pin.is_some() { self.i2s_pins(port, false); }
        let looped = (0..3).any(|from| self.periph.gpio.loops(SIG_SD[port], SIG_SD[from]));
        let wire = if looped { self.i2s_loop.receive(port, frames * slots as usize) } else { pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]) };
        let data = self.periph.i2s[port].rx_pack(&wire);
        let taken = self.scatter_in(ch, &data, eof);
        self.periph.i2s[port].rx_taken(data.len(), taken);
        self.irq_dirty = true;
    }

    /// Received bytes into the IN chain (`GdmaInCh::push`): each descriptor filled to its size,
    /// or closed with SUC_EOF after `eof` bytes (RXEOF_NUM). The bytes the chain took.
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) -> usize {
        let mut r = self.periph.ahb_dma.inner.gdma.inp[ch];
        let taken = r.push(self, data, eof, false);
        self.periph.ahb_dma.inner.gdma.inp[ch] = r;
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
        let mut bus = crate::bus::SocBus::new(4 << 20, 0, [0; 6], (1, 0));
        bus.board = Box::new(HalfVolume { pin: 9, played: played.clone() });
        let (desc, buf) = (crate::bus::L2MEM_LOW + 0x1000, crate::bus::L2MEM_LOW + 0x1000 + 0x100);
        for (k, b) in frame_bytes().chunks(4).enumerate() { emu_core::Bus::write32(&mut bus, buf + 4 * k as u32, u32::from_le_bytes(b.try_into().unwrap())).unwrap(); }
        for (o, v) in [(0, (1 << 31) | (1 << 30) | (16 << 12) | 16), (4, buf), (8, 0)] { emu_core::Bus::write32(&mut bus, desc + o, v).unwrap(); }
        esp_periph::Device::write(&mut bus.periph.gpio, 0x558 + 4 * 9, super::SIG_SD[1]);
        let ch = &mut bus.periph.ahb_dma.inner.gdma.out[0];
        ch.running = true; ch.peri_sel = 3 + 1; ch.desc = desc;
        start_16k_stereo(&mut bus.periph.i2s[1]);
        bus.i2s_step(crate::periph::CPU_HZ * 4 / 16_000);
        assert_eq!(played.lock().unwrap().as_slice(), [(9, 16_000, 2, FRAMES.to_vec())], "every slot of each frame");
        assert_eq!(esp_soc::SocBus::take_audio(&mut bus), Some((FRAMES.map(|v| v / 2).to_vec(), 16_000, 2)), "the host hears the amplifier");
        assert_eq!(esp_soc::SocBus::take_audio(&mut bus), None, "once");
    }
}
