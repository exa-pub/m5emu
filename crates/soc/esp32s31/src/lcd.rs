//! LCD_CAM's LCD in RGB mode (`periph::S31LcdCam`): the panel takes the frame from the AXI DMA
//! out-channel bound to LCD0 at its pixel clock, as on the S3 (`esp32s3::bus::dma_lcd_step`): a
//! FIFO of `FIFO_BYTES` is kept full ahead of the pixel clock, so a link restart mid-frame (ESP-IDF's
//! bounce-buffer mode restarts it at every VSYNC) behaves as on silicon; each descriptor the FIFO
//! empties completes (OUT_DONE, OUT_EOF, OUT_TOTAL_EOF at the end of a link), and each frame the
//! panel has taken goes to the board and raises VSYNC_END. The panel takes `CHUNK` bytes at a time
//! (at most a few µs of pixels), at the deadline `S31LcdCam::cycles_until_chunk` names.
use crate::bus::SocBus;
use esp_periph::sdmmc::DmaMemory;

/// The LCD's async FIFO (16 words of 32 bits, as on the S3).
const FIFO_BYTES: usize = 64;
/// SOC_GDMA_TRIG_PERIPH_LCD0 on the AXI DMA (`hal/gdma_channel.h`)
const LCD_PERI: u32 = 0;

impl SocBus {

    pub(crate) fn lcd_step(&mut self, cycles: u64) {
        let lcd_hz = self.periph.lcd_clock_hz();
        let lcd = &mut self.periph.lcd_cam;
        if !lcd.rgb_running() { return; }
        let Some((ha, va, bpp, frame_cycles)) = lcd.geometry(lcd_hz) else { return };
        let frame_bytes = (ha * va * bpp) as usize;
        let due = lcd.take_due(cycles, frame_bytes as u64, frame_cycles) as usize;
        if due == 0 { return; }
        // 1) top the FIFO up from the DMA so that it holds `due` + lookahead bytes
        if let Some(ch) = self.periph.axi_dma.dma.inner.gdma.out_channel_for(LCD_PERI) {
            let want = (due + FIFO_BYTES).saturating_sub(self.periph.lcd_cam.fifo.len());
            let mut c = self.periph.axi_dma.dma.inner.gdma.out[ch];
            let int_before = c.int_raw;
            let bytes = c.pull(self, want, false);
            self.periph.axi_dma.dma.inner.gdma.out[ch] = c;
            if c.int_raw != int_before { self.irq_dirty = true; }
            self.periph.lcd_cam.fifo.extend(bytes.iter().copied());
        }
        // 2) the panel takes `due` bytes from the FIFO; a frame it completed goes to the board
        let lcd = &mut self.periph.lcd_cam;
        let n = due.min(lcd.fifo.len());
        lcd.line.extend(lcd.fifo.drain(..n));
        while self.periph.lcd_cam.line.len() >= frame_bytes {
            let rest = self.periph.lcd_cam.line.split_off(frame_bytes);
            let frame = std::mem::replace(&mut self.periph.lcd_cam.line, rest);
            let px = if bpp == 2 { frame } else { to_rgb565(&frame, bpp as usize) };
            self.board.lcd_frame(ha, va, &px);
            self.periph.lcd_cam.frames += 1;
            self.periph.lcd_cam.int_raw |= 1 << 0;                           // VSYNC_END
            self.irq_dirty = true;
        }
    }
}

/// Pixels of `bpp` bytes (RGB888 as B, G, R in memory, the order ESP-IDF's RGB888 frame buffer
/// has; a fourth byte is padding) as RGB565.
fn to_rgb565(frame: &[u8], bpp: usize) -> Vec<u8> {
    frame.chunks_exact(bpp).flat_map(|p| {
        let v = if bpp == 1 { let g = p[0] as u16; (g >> 3) << 11 | (g >> 2) << 5 | g >> 3 }
                else { (p[2] as u16 >> 3) << 11 | (p[1] as u16 >> 2) << 5 | p[0] as u16 >> 3 };
        v.to_le_bytes()
    }).collect()
}
