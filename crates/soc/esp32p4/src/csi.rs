//! The ESP32-P4's camera path: the MIPI-CSI host (Synopsys DesignWare CSI-2 host, 0x5009_F000)
//! with Espressif's bridge (0x5009_F800), whose received pixels the DW_GDMA reads from the bridge's
//! FIFO window (`MIPI_CSI_BRG_MEM_BASE` 0x5010_4000) into memory, and the ISP (0x500A_1000) between
//! them that turns the sensor's RAW Bayer pixels into RGB or YUV.
//!
//! Sources: `register/hw_ver1/soc/mipi_csi_bridge_reg.h`, `isp_reg.h`, `reg_base.h` (ESP-IDF v5.5 and
//! f0114250), how ESP-IDF drives them: `hal/mipi_csi_hal.c`, `mipi_csi_brg_ll.h`, `isp_ll.h`,
//! `esp_driver_cam/csi/src/esp_cam_ctlr_csi.c` (a DW_GDMA channel in contiguous mode from the bridge,
//! the bridge as flow controller, re-armed in its full-transfer-done callback).
//!
//! What the model does: the D-PHY and the host need nothing (ESP-IDF configures them open loop);
//! when the bridge is enabled (`CSI_EN` 0x004 bit 0) and a DW_GDMA channel reads from the bridge's
//! window, the next frame of the board's camera arrives a frame time after the channel starts
//! (30 frames a second) and goes through the ISP as its `CNTL` (0x008) says: input RAW8/10/12
//! (`ISP_DATA_TYPE` [26:25]) in the Bayer order of `FRAME_CFG.BAYER_MODE` (0x010 [28:27]: BGGR, GBRG,
//! GRBG, RGGB), demosaiced (bilinear within each 2 × 2 cell) when `DEMOSAIC_EN`, then put out as
//! `ISP_OUT_TYPE` [31:29] says (RAW8, YUV422, RGB888, YUV420, RGB565). With the ISP disabled the RAW
//! bytes pass as they are. Guesses: the frame time; demosaicing by 2 × 2 cells; the colour
//! pipeline blocks (CCM, gamma, sharpen, AWB, AE ...) leave the picture unchanged; YUV420 is laid
//! out as ESP-IDF's `YUV420` (Y Y U / Y Y V lines are not modelled: the Y plane only).
use esp_periph::{Device, RegRam, WriteEffect};

/// Where the DW_GDMA reads the bridge's pixels.
pub const CSI_BRIDGE_MEM: u32 = 0x5010_4000;
const BRG: u32 = 0x800;
const BRG_CSI_EN: u32 = BRG + 0x004;

/// The CSI host and its bridge, one 4 KB block.
#[derive(emu_snap::Snap)]
pub struct Csi { ram: RegRam, pub debug: bool }
impl Default for Csi { fn default() -> Self { Csi { ram: RegRam::new(), debug: false } } }
impl Csi {
    /// The bridge passes received pixels on.
    pub fn enabled(&self) -> bool { self.ram.read(BRG_CSI_EN) & 1 != 0 }
}
impl Device for Csi {
    fn read(&mut self, off: u32) -> u32 { match off { BRG_CSI_EN => self.ram.read(off), _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { match off { BRG_CSI_EN => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) } WriteEffect::NONE }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

const CNTL: u32 = 0x008; const FRAME_CFG: u32 = 0x010;

/// The ISP: configuration registers with their reset values; `process` is its pixel path.
#[derive(emu_snap::Snap)]
pub struct Isp { ram: RegRam }
impl Default for Isp {
    fn default() -> Self {
        let mut ram = RegRam::new();
        // VER_DATE; CNTL: ISP_EN, DEMOSAIC_EN, RGB2YUV_EN, YUV2RGB_EN, OUT_TYPE 2 (reset values)
        ram.write(0x000, 0x2203_0300);
        ram.write(CNTL, 1 << 1 | 1 << 6 | 1 << 10 | 1 << 13 | 2 << 29);
        ram.write(FRAME_CFG, 480 | 640 << 12);
        Isp { ram }
    }
}

/// BT.601 limited range, as the ISP's RGB2YUV block does by default.
fn yuv(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
    let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
    let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
    (y.clamp(0, 255) as u8, u.clamp(0, 255) as u8, v.clamp(0, 255) as u8)
}

impl Isp {
    /// The frame the ISP gives the bridge for `raw` (`w` × `h` pixels as the sensor sent them:
    /// a byte a pixel for RAW8, two little-endian bytes for RAW10/12).
    pub fn process(&self, raw: &[u8], w: usize, h: usize) -> Vec<u8> {
        let cntl = self.ram.read(CNTL);
        if cntl & 2 == 0 { return raw.to_vec(); }
        let bits = match (cntl >> 25) & 3 { 0 => 8, 1 => 10, _ => 12 };
        let px = |x: usize, y: usize| -> u8 {
            let i = y.min(h - 1) * w + x.min(w - 1);
            if bits == 8 { raw.get(i).copied().unwrap_or(0) } else {
                let v = u16::from_le_bytes([raw.get(2 * i).copied().unwrap_or(0), raw.get(2 * i + 1).copied().unwrap_or(0)]);
                (v >> (bits - 8)) as u8
            }
        };
        let out_type = cntl >> 29;
        if out_type == 0 || cntl & 1 << 6 == 0 { return (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| px(x, y)).collect(); }
        // the colour of each 2 × 2 cell: BAYER_MODE 0 BG/GR, 1 GB/RG, 2 GR/BG, 3 RG/GB
        let mode = (self.ram.read(FRAME_CFG) >> 27) & 3;
        let (rx, ry) = match mode { 0 => (1, 1), 1 => (0, 1), 2 => (1, 0), _ => (0, 0) };
        let rgb = |x: usize, y: usize| -> [u8; 3] {
            let (cx, cy) = (x & !1, y & !1);
            let r = px(cx + rx, cy + ry);
            let b = px(cx + 1 - rx, cy + 1 - ry);
            let g = ((px(cx + 1 - rx, cy + ry) as u16 + px(cx + rx, cy + 1 - ry) as u16) / 2) as u8;
            [r, g, b]
        };
        let mut out = Vec::with_capacity(w * h * 3);
        match out_type {
            2 => for y in 0..h { for x in 0..w { let [r, g, b] = rgb(x, y); out.extend_from_slice(&[b, g, r]); } },
            4 => for y in 0..h { for x in 0..w {
                let [r, g, b] = rgb(x, y);
                out.extend_from_slice(&((r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3).to_le_bytes());
            } },
            1 => for y in 0..h { for x in (0..w).step_by(2) {
                let [r0, g0, b0] = rgb(x, y); let [r1, g1, b1] = rgb(x + 1, y);
                let ((y0, u0, v0), (y1, u1, v1)) = (yuv(r0, g0, b0), yuv(r1, g1, b1));
                // YUYV
                out.extend_from_slice(&[y0, ((u0 as u16 + u1 as u16) / 2) as u8, y1, ((v0 as u16 + v1 as u16) / 2) as u8]);
            } },
            _ => for y in 0..h { for x in 0..w { let [r, g, b] = rgb(x, y); out.push(yuv(r, g, b).0); } },
        }
        out
    }
}
/// `GAMMA_CTRL` (0x074) bit 0 `GAMMA_UPDATE` and `CAM_CNTL` (0x114) bit 1 `CAM_UPDATE_REG`: ESP-IDF
/// sets each and spins until the ISP clears it (`isp_ll_gamma_set_correction_curve`,
/// `isp_ll_cam_enable` in v5.5.4's `hal/esp32p4/include/hal/isp_ll.h`). The model takes the new
/// configuration at once; when silicon clears them is not documented (a guess).
const GAMMA_CTRL: u32 = 0x074; const CAM_CNTL: u32 = 0x114;
impl Device for Isp {
    fn read(&mut self, off: u32) -> u32 { match off { 0x000 | CNTL | FRAME_CFG | GAMMA_CTRL | CAM_CNTL => self.ram.read(off), _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { GAMMA_CTRL => self.ram.write(off, v & !1), CAM_CNTL => self.ram.write(off, v & !2), CNTL | FRAME_CFG => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_strobes_clear_once_taken() {
        let mut isp = Isp::default();
        isp.write(GAMMA_CTRL, 0b11);
        isp.write(CAM_CNTL, 0b11);
        assert_eq!((isp.read(GAMMA_CTRL), isp.read(CAM_CNTL)), (0b10, 0b01));
    }
    #[test]
    fn raw8_bggr_becomes_rgb565() {
        let mut isp = Isp::default();
        isp.write(CNTL, 1 << 1 | 1 << 6 | 4 << 29); // RAW8 in, RGB565 out
        // one BGGR cell: B G / G R with blue 0, green 255, red 255 -> yellow
        let out = isp.process(&[0, 255, 255, 255], 2, 2);
        assert_eq!(out.len(), 8);
        assert_eq!(u16::from_le_bytes([out[0], out[1]]), 0xffe0);
    }
}
