//! I2S0/1 through the AHB DMA, as on the P4 (`esp32p4/src/i2s.rs`): the S3's I2S model paces the
//! frames, its clock dividers mirrored in from HP_SYS_CLKRST (`periph::Peripherals::write32`);
//! this moves them between the DMA descriptors and the board. Port n is the model's AHB DMA
//! peripheral `S31AhbDma::i2s_peri(n)` (the S31's ids 1..4 and 5..8); its data line is matrix
//! signal 28 or 34 (`I2Sn_O_SD_PAD_OUT_IDX` / `I2Sn_I_SD_PAD_IN_IDX`, `include/soc/gpio_sig_map.h`),
//! routed through the S31's own matrix registers (out-select at 0xAF4 + 4n, in-select at
//! 0x2F4 + 4 × signal), which reach the pins above 48 the board's codec sits on.
use crate::bus::SocBus;
use esp_periph::read_desc;
use esp_periph::sdmmc::DmaMemory;

const SIG_SD: [u32; 2] = [28, 34];
/// GPIO pads of the S31 (`SOC_GPIO_PIN_COUNT`).
const PADS: u8 = 63;

impl SocBus {
    fn peek32(&mut self, a: u32) -> u32 { let mut b = [0u8; 4]; DmaMemory::read(self, a, &mut b); u32::from_le_bytes(b) }

    /// The pad the GPIO matrix routes output `signal` to (`GPIO_FUNCn_OUT_SEL_CFG` at 0x558 + 4n).
    fn pad_for_output(&mut self, signal: u32) -> Option<u8> { (0..PADS).find(|&n| esp_periph::Device::read(&mut self.periph.gpio_s31, 0xaf4 + 4 * n as u32) & 0x1ff == signal) }
    /// The pad input `signal` takes (`GPIO_FUNCm_IN_SEL_CFG` at 0x2F4 + 4m, pad in bits 5:0).
    fn pad_for_input(&mut self, signal: u32) -> Option<u8> { let v = esp_periph::Device::read(&mut self.periph.gpio_s31, 0x2f4 + 4 * signal) & 0x3f; (v < PADS as u32).then_some(v as u8) }

    pub(crate) fn i2s_step(&mut self, cycles: u64) {
        for port in 0..2 {
            self.i2s_tx(port, cycles);
            self.i2s_rx(port, cycles);
        }
    }

    fn i2s_tx(&mut self, port: usize, cycles: u64) {
        let i2s = &mut self.periph.i2s[port].i2s;
        let (frames, bpf, sample_bytes) = (i2s.frames_due(cycles), i2s.bytes_per_frame as usize, i2s.sample_bytes());
        if frames == 0 || bpf == 0 { return; }
        let Some(ch) = self.periph.ahb_dma.dma.inner.gdma.out_channel_for(crate::periph::S31AhbDma::i2s_peri(port)) else { return };
        let mut need = frames as usize * bpf;
        let mut samples: Vec<i16> = Vec::new();
        for _ in 0..4096 {
            if need == 0 { break; }
            let c = self.periph.ahb_dma.dma.inner.gdma.out[ch];
            if !c.running || c.desc == 0 { break; }
            let words = [self.peek32(c.desc), self.peek32(c.desc + 4), self.peek32(c.desc + 8)];
            let d = read_desc(&|a| words[((a - c.desc) / 4) as usize], c.desc);
            let remaining = d.length.saturating_sub(c.buf_pos) as usize;
            if remaining == 0 {
                let dw0 = self.peek32(d.addr) & !(1 << 31);                 // owner back to the CPU
                DmaMemory::write(self, d.addr, &dw0.to_le_bytes());
                let o = &mut self.periph.ahb_dma.dma.inner.gdma.out[ch];
                o.int_raw |= 1 << 0;                                          // OUT_DONE
                if d.eof { o.int_raw |= 1 << 1; o.eof_desc = d.addr; }       // OUT_EOF
                if d.next == 0 { o.running = false; o.desc = 0; o.int_raw |= 1 << 3; break; }   // OUT_TOTAL_EOF
                o.desc = d.next; o.buf_pos = 0;
                self.irq_dirty = true;
                continue;
            }
            let take = remaining.min(need);
            let start = d.buf.wrapping_add(c.buf_pos);
            let mut buf = vec![0u8; take];
            DmaMemory::read(self, start, &mut buf);
            let mut i = 0;
            while i + bpf <= take {
                let s = if sample_bytes == 1 { (buf[i] as i8 as i16) << 8 } else { i16::from_le_bytes([buf[i + sample_bytes - 2], buf[i + sample_bytes - 1]]) };
                samples.push(s);
                i += bpf;
            }
            self.periph.ahb_dma.dma.inner.gdma.out[ch].buf_pos += take as u32;
            need -= take;
        }
        if !samples.is_empty() {
            if let Some(pin) = self.pad_for_output(SIG_SD[port]) {
                let rate = self.periph.i2s[port].i2s.sample_rate;
                self.board.i2s_output(pin, rate, 1, &mut samples);
            }
            let i2s = &mut self.periph.i2s[port].i2s;
            i2s.frames_out += samples.len() as u64;
        }
    }

    fn i2s_rx(&mut self, port: usize, cycles: u64) {
        let frames = self.periph.i2s[port].i2s.rx_frames_due(cycles) as usize;
        if frames == 0 { return; }
        let (rate, slots, eof) = (self.periph.i2s[port].i2s.rx_rate(), self.periph.i2s[port].i2s.rx_slots(), self.periph.i2s[port].i2s.rx_eof_bytes());
        let Some(ch) = self.periph.ahb_dma.dma.inner.gdma.in_channel_for(crate::periph::S31AhbDma::i2s_peri(port)) else { return };
        let pin = self.pad_for_input(SIG_SD[port]);
        let wire = pin.and_then(|pin| self.board.i2s_input(pin, rate, slots, frames)).unwrap_or_else(|| vec![0; frames * slots as usize]);
        let data = self.periph.i2s[port].i2s.rx_pack(&wire);
        self.scatter_in(ch, &data, eof);
        self.irq_dirty = true;
    }

    /// Received bytes into the IN chain: each descriptor filled to its size, or closed with
    /// SUC_EOF after `eof` bytes (RXEOF_NUM), written back with its length and handed to the CPU.
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) {
        let mut pos = 0;
        while pos < data.len() {
            let mut r = self.periph.ahb_dma.dma.inner.gdma.inp[ch];
            if !r.running || r.desc == 0 { self.periph.ahb_dma.dma.inner.gdma.inp[ch].int_raw |= 1 << 4; return; }   // IN_DSCR_EMPTY
            let words = [self.peek32(r.desc), self.peek32(r.desc + 4), self.peek32(r.desc + 8)];
            let d = read_desc(&|a| words[((a - r.desc) / 4) as usize], r.desc);
            if d.size == 0 || r.buf_pos > d.size { return; }
            let until_eof = if eof != 0 { eof.saturating_sub(r.rx_eof_pos).max(1) } else { u32::MAX };
            let n = ((d.size - r.buf_pos).min(until_eof) as usize).min(data.len() - pos);
            DmaMemory::write(self, d.buf.wrapping_add(r.buf_pos), &data[pos..pos + n]);
            pos += n; r.buf_pos += n as u32; r.rx_eof_pos += n as u32;
            let at_eof = eof != 0 && r.rx_eof_pos >= eof;
            if at_eof || r.buf_pos == d.size {
                let dw0 = (self.peek32(d.addr) & !(0xfff << 12) & !(3 << 30)) | (r.buf_pos & 0xfff) << 12 | if at_eof { 1 << 30 } else { 0 };
                DmaMemory::write(self, d.addr, &dw0.to_le_bytes());
                r.int_raw |= 1 << 0;                                          // IN_DONE
                if at_eof { r.int_raw |= 1 << 1; r.eof_desc = d.addr; r.rx_eof_pos = 0; }   // IN_SUC_EOF
                r.desc = d.next; r.buf_pos = 0;
                if r.desc == 0 { r.running = false; }
            }
            self.periph.ahb_dma.dma.inner.gdma.inp[ch] = r;
        }
    }
}
