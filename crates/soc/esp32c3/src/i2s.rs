//! I2S of the ESP32-C3 through its GDMA (peripheral 3, `SOC_GDMA_TRIG_PERIPH_I2S0`). The C3's I2S
//! is the S3's block (`soc/esp32c3/register/soc/i2s_reg.h` has the S3's layout: TX/RX_CONF with
//! the self-clearing UPDATE bits the driver polls, the clock dividers in TX/RX_CLKM_CONF and
//! CLKM_DIV_CONF, the TDM control), so `esp_periph::I2s` paces the frames; this moves them between
//! the descriptors in internal SRAM and the board, as the C5's and the S3's DMA pumps do: TX
//! frames to whatever hangs on the pin of `I2SO_SD_OUT` (signal 15), RX frames from the pin of
//! `I2SI_SD_IN` (signal 15; `soc/esp32c3/include/soc/gpio_sig_map.h`).
use crate::bus::SocBus;
use esp_periph::read_desc;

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
        let mut need = frames as usize * bpf;
        let mut samples: Vec<i16> = Vec::new();
        for _ in 0..4096 {
            if need == 0 { break; }
            let c = self.periph.gdma.state.out[ch];
            if !c.running || c.desc == 0 { break; }
            let d = read_desc(&|a| self.sram32(a), c.desc);
            let remaining = d.length.saturating_sub(c.buf_pos) as usize;
            if remaining == 0 {
                let dw0 = self.sram32(d.addr) & !(1 << 31);                  // owner back to the CPU
                self.sram_store(d.addr, &dw0.to_le_bytes());
                let o = &mut self.periph.gdma.state.out[ch];
                o.int_raw |= 1 << 0;                                          // OUT_DONE
                if d.eof { o.int_raw |= 1 << 1; o.eof_desc = d.addr; }       // OUT_EOF
                if d.next == 0 { o.running = false; o.desc = 0; o.int_raw |= 1 << 3; break; }   // OUT_TOTAL_EOF
                o.desc = d.next; o.buf_pos = 0;
                self.irq_dirty = true;
                continue;
            }
            let take = remaining.min(need);
            let start = d.buf.wrapping_add(c.buf_pos);
            let mut i = 0;
            while i + bpf <= take {
                let a = start.wrapping_add(i as u32);
                let s = if sample_bytes == 1 { (self.sram_bytes(a, 1).map_or(0, |b| b[0]) as i8 as i16) << 8 }
                        else { self.sram_bytes(a.wrapping_add(sample_bytes as u32 - 2), 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]])) };
                samples.push(s);
                i += bpf;
            }
            self.periph.gdma.state.out[ch].buf_pos += take as u32;
            need -= take;
        }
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

    /// Received bytes into the IN chain: each descriptor filled to its size, or closed with
    /// SUC_EOF after `eof` bytes (RXEOF_NUM), written back with its length and handed to the CPU.
    fn scatter_in(&mut self, ch: usize, data: &[u8], eof: u32) {
        let mut pos = 0;
        while pos < data.len() {
            let mut r = self.periph.gdma.state.inp[ch];
            if !r.running || r.desc == 0 { self.periph.gdma.state.inp[ch].int_raw |= 1 << 4; return; }   // IN_DSCR_EMPTY
            let d = read_desc(&|a| self.sram32(a), r.desc);
            if d.size == 0 || r.buf_pos > d.size { return; }
            let until_eof = if eof != 0 { eof.saturating_sub(r.rx_eof_pos).max(1) } else { u32::MAX };
            let n = ((d.size - r.buf_pos).min(until_eof) as usize).min(data.len() - pos);
            if !self.sram_store(d.buf.wrapping_add(r.buf_pos), &data[pos..pos + n]) { return; }
            pos += n; r.buf_pos += n as u32; r.rx_eof_pos += n as u32;
            let at_eof = eof != 0 && r.rx_eof_pos >= eof;
            if at_eof || r.buf_pos == d.size {
                let dw0 = (self.sram32(d.addr) & !(0xfff << 12) & !(3 << 30)) | (r.buf_pos & 0xfff) << 12 | if at_eof { 1 << 30 } else { 0 };
                self.sram_store(d.addr, &dw0.to_le_bytes());
                r.int_raw |= 1 << 0;                                          // IN_DONE
                if at_eof { r.int_raw |= 1 << 1; r.eof_desc = d.addr; r.rx_eof_pos = 0; }   // IN_SUC_EOF
                r.desc = d.next; r.buf_pos = 0;
                if r.desc == 0 { r.running = false; }
            }
            self.periph.gdma.state.inp[ch] = r;
        }
    }
}
