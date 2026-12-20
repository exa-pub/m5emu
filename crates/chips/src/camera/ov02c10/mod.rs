//! OmniVision OV02C10, 2 MP (1928 × 1092 readout), RAW10 Bayer over MIPI-CSI with one or two data
//! lanes, SCCB address 0x36 with 16-bit register addresses. No datasheet is at hand; the facts are
//! from the two drivers (pinned in the README): Espressif's esp_cam_sensor `ov02c10` as Guition
//! ships it with its JC4880P443 demos (`ov02c10.c`, `ov02c10_regs.h` and its three mode tables),
//! and Linux's `drivers/media/i2c/ov02c10.c`.
//!
//! Modelled:
//! - chip ID 0x300A/0x300B/0x300C = 0x56/0x02/0x43, read-only (Linux reads the three as
//!   0x560243, esp_cam_sensor the first two as PID 0x5602);
//! - software reset: 0x0103 bit 0 puts every register back to its power-on value (each mode table
//!   starts with it);
//! - streaming: 0x0100 bit 0 (`OV02C10_REG_SLEEP_MODE`; 0 is standby);
//! - the readout window: X/Y address start and end {0x3800..0x3807} (inclusive, of the 1936 × 1096
//!   array the Linux mode spans) and the output size {0x3808, 0x3809} × {0x380A, 0x380B}; the
//!   frame is the window's part of the scene, scaled to the output size;
//! - mirror and flip as Linux drives them: 0x3820 bit 3 *clear* is a mirrored readout, bit 4 set
//!   a flipped one;
//! - the Bayer order: GRBG (Linux's `MEDIA_BUS_FMT_SGRBG10_1X10`) with odd ISP window offsets
//!   0x3811/0x3813 (Linux writes 1) and neither mirror nor flip; an even X offset or a mirror
//!   moves the cell by a column, an even Y offset or a flip by a row (Linux moves the offset to 2
//!   when it mirrors or flips, to keep GRBG). esp_cam_sensor's tables (X offset 7, Y offset 4,
//!   0x3820 = 0xA0) so come out GBRG, which is what its `isp_info` says;
//! - the number of MIPI data lanes: 0x3016 = 0x12 for one lane, 0x32 for two (Linux's lane
//!   settings; esp_cam_sensor's one- and two-lane tables write the same), reported by `lanes`;
//! - the colour-bar test pattern: 0x4503 bit 7 (bits 1:0 choose among four bar patterns: all
//!   are drawn as plain colour bars).
//!
//! Every mode either driver has is RAW10; no source names a register that switches to RAW8, so
//! the output is always RAW10. Guesses (README): the power-on readout window and output size
//! (Linux's 1928 × 1092 mode) and mirror/flip register (0xA8, Linux's value); that the window is
//! the scene stretched over the 1936 × 1096 array. esp_cam_sensor's own mirror and flip bits
//! (0x3821 bit 1, 0x3820 bit 1) are stored but change nothing: Linux, which documents its
//! controls, uses bits 3 and 4 of 0x3820.
use crate::camera::{Bayer, CameraSensor, Output, PixelFormat, RegPtr16, TestPattern};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x36;
pub const CHIP_ID: u16 = 0x300a;
pub const CHIP_ID_VALUE: [u8; 3] = [0x56, 0x02, 0x43];
pub const STREAM: u16 = 0x0100;
pub const SOFT_RESET: u16 = 0x0103;
pub const LANES: u16 = 0x3016;
pub const X_START: u16 = 0x3800;
pub const Y_START: u16 = 0x3802;
pub const X_END: u16 = 0x3804;
pub const Y_END: u16 = 0x3806;
pub const OUT_WIDTH: u16 = 0x3808;
pub const OUT_HEIGHT: u16 = 0x380a;
pub const X_OFFSET: u16 = 0x3810;
pub const Y_OFFSET: u16 = 0x3812;
pub const ROTATE: u16 = 0x3820;
pub const TEST_PATTERN: u16 = 0x4503;
/// The pixel array the readout window addresses: Linux's mode spans X 0..=0x78F, Y 0..=0x447.
pub const ARRAY: (u32, u32) = (1936, 1096);

#[derive(emu_snap::Snap)]
pub struct Ov02c10 {
    regs: Box<[u8; 0x10000]>,
    p: RegPtr16,
    reset: bool,
    power_down: bool,
}

impl Default for Ov02c10 { fn default() -> Self { Self::new() } }

impl Ov02c10 {
    pub fn new() -> Self {
        let mut c = Ov02c10 { regs: Box::new([0; 0x10000]), p: RegPtr16::default(), reset: false, power_down: false };
        c.defaults();
        c
    }
    /// The power-on values: the chip ID, and (a guess) Linux's 1928 × 1092 one-lane mode's window,
    /// offsets and orientation.
    fn defaults(&mut self) {
        self.regs.fill(0);
        for (i, v) in CHIP_ID_VALUE.into_iter().enumerate() { self.regs[CHIP_ID as usize + i] = v; }
        for (r, v) in [(LANES, 0x12), (X_END, 0x07), (X_END + 1, 0x8f), (Y_END, 0x04), (Y_END + 1, 0x47), (OUT_WIDTH, 0x07), (OUT_WIDTH + 1, 0x88),
                       (OUT_HEIGHT, 0x04), (OUT_HEIGHT + 1, 0x44), (X_OFFSET + 1, 0x01), (Y_OFFSET + 1, 0x01), (ROTATE, 0xa8)] {
            self.regs[r as usize] = v;
        }
    }
    pub fn reg(&self, r: u16) -> u8 { self.regs[r as usize] }
    fn write_reg(&mut self, r: u16, v: u8) {
        if (CHIP_ID..CHIP_ID + 3).contains(&r) { return; }
        if r == SOFT_RESET && v & 1 != 0 { self.defaults(); return; }
        self.regs[r as usize] = v;
    }
    fn word(&self, r: u16) -> u32 { (self.reg(r) as u32) << 8 | self.reg(r + 1) as u32 }
    pub fn output_size(&self) -> (u32, u32) { (self.word(OUT_WIDTH), self.word(OUT_HEIGHT)) }
    /// MIPI data lanes in use, as 0x3016 says (one unless it is Linux's two-lane value).
    pub fn lanes(&self) -> u8 { if self.reg(LANES) == 0x32 { 2 } else { 1 } }
    fn mirrored(&self) -> bool { self.reg(ROTATE) & 0x08 == 0 }
    fn flipped(&self) -> bool { self.reg(ROTATE) & 0x10 != 0 }
    /// The colour order of the first cell, from GRBG moved by the offsets' parity and the flips.
    pub fn bayer(&self) -> Bayer {
        let column = (self.word(X_OFFSET) & 1 == 0) ^ self.mirrored();
        let row = (self.word(Y_OFFSET) & 1 == 0) ^ self.flipped();
        match (row, column) { (false, false) => Bayer::Grbg, (false, true) => Bayer::Rggb, (true, false) => Bayer::Bggr, (true, true) => Bayer::Gbrg }
    }
    /// The readout window as fractions of the array: [left, top, right, bottom].
    fn window(&self) -> [f32; 4] {
        let (w, h) = (ARRAY.0 as f32, ARRAY.1 as f32);
        let (x0, x1) = (self.word(X_START) as f32, self.word(X_END) as f32 + 1.0);
        let (y0, y1) = (self.word(Y_START) as f32, self.word(Y_END) as f32 + 1.0);
        let c = |v: f32, m: f32| (v / m).clamp(0.0, 1.0);
        if x1 <= x0 || y1 <= y0 { return crate::camera::FULL; }
        [c(x0, w), c(y0, h), c(x1, w), c(y1, h)]
    }
}

impl I2cDevice for Ov02c10 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); } true }
    fn read(&mut self) -> u8 { let r = self.p.read(); self.reg(r) }
}

impl CameraSensor for Ov02c10 {
    fn chip(&self) -> &'static str { "OV02C10" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.reg(STREAM) & 1 == 0 { return None; }
        // the output window is read out of the pixel array: a size register beyond it gives
        // the whole array (**guess**: no datasheet says what a larger size does; the frame must
        // not grow with a raw 16-bit register)
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let (width, height) = (width.min(ARRAY.0), height.min(ARRAY.1));
        Some(Output { width, height, format: PixelFormat::Raw { bits: 10, order: self.bayer() }, hmirror: self.mirrored(), vflip: self.flipped(),
                      pattern: (self.reg(TEST_PATTERN) & 0x80 != 0).then_some(TestPattern::ColorBars), jpeg_quality: 0, window: self.window() })
    }
    fn set_reset(&mut self, asserted: bool) {
        if self.reset && !asserted { self.defaults(); }
        self.reset = asserted;
    }
    fn set_power_down(&mut self, on: bool) { self.power_down = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::tests::*;

    /// The registers of esp_cam_sensor's `ov02c10_mipi_1lane_24Minput_1288x728_raw10_30fps.h`
    /// (Guition's copy) that the model reads.
    const MODE_1288X728: [(u16, u8); 22] = [
        (0x0103, 0x01), (0x0100, 0x00), (0x3016, 0x12), (0x3800, 0x01), (0x3801, 0x40), (0x3802, 0x00), (0x3803, 0xb4), (0x3804, 0x06),
        (0x3805, 0x4f), (0x3806, 0x03), (0x3807, 0x8f), (0x3808, 0x05), (0x3809, 0x08), (0x380a, 0x02), (0x380b, 0xd8), (0x3810, 0x00),
        (0x3811, 0x07), (0x3812, 0x00), (0x3813, 0x04), (0x3820, 0xa0), (0x3821, 0x00), (0x4503, 0x00),
    ];

    #[test]
    fn esp_cam_sensor_detects_it_and_streams_raw10_1288x728_gbrg() {
        let mut c = Ov02c10::new();
        let pid = (sccb_read16(&mut c, 0x300a).unwrap() as u16) << 8 | sccb_read16(&mut c, 0x300b).unwrap() as u16;
        assert_eq!(pid, 0x5602, "OV02C10_PID");
        assert_eq!(sccb_read16(&mut c, 0x300c), Some(0x43), "Linux's 24-bit 0x560243");
        assert!(c.output().is_none(), "in standby until 0x0100 bit 0");
        for (r, v) in MODE_1288X728 { sccb_write16(&mut c, r, v); }
        assert!(c.output().is_none());
        // ov02c10_set_stream(1)
        sccb_write16(&mut c, 0x4800, 0x64);
        sccb_write16(&mut c, STREAM, 1);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (1288, 728, PixelFormat::Raw { bits: 10, order: Bayer::Gbrg }), "the isp_info's GBRG");
        assert_eq!(c.lanes(), 1);
        let w = o.window;
        assert!((w[0] - 320.0 / 1936.0).abs() < 1e-6 && (w[3] - 912.0 / 1096.0).abs() < 1e-6, "{w:?}");
        let card = crate::camera::TestCard::new();
        let f = crate::camera::frame(&o, crate::camera::CameraSource::scene(&card).0, 0);
        assert_eq!(f.len(), 1288 * 728 * 2, "two bytes a RAW10 pixel");
    }

    #[test]
    fn linux_orientation_keeps_grbg_and_lanes_follow_0x3016() {
        let mut c = Ov02c10::new();
        // the power-on values are Linux's: GRBG, neither mirrored nor flipped
        assert_eq!(c.bayer(), Bayer::Grbg);
        // V4L2_CID_HFLIP and _VFLIP as Linux writes them: offsets 2, bit 3 cleared, bit 4 set
        for (r, v) in [(0x3810, 0x00), (0x3811, 0x02), (0x3812, 0x00), (0x3813, 0x02), (0x3820, 0xb0), (0x3016, 0x32)] { sccb_write16(&mut c, r, v); }
        sccb_write16(&mut c, STREAM, 1);
        let o = c.output().unwrap();
        assert!(o.hmirror && o.vflip);
        assert_eq!(o.format, PixelFormat::Raw { bits: 10, order: Bayer::Grbg });
        assert_eq!(c.lanes(), 2);
        set_bits16(&mut c, TEST_PATTERN, 7, 1, 1);
        assert_eq!(c.output().unwrap().pattern, Some(TestPattern::ColorBars));
    }

    #[test]
    fn an_output_size_beyond_the_array_reads_out_the_array() {
        let mut c = Ov02c10::new();
        for (r, v) in [(OUT_WIDTH, 0xff), (OUT_WIDTH + 1, 0xff), (OUT_HEIGHT, 0xff), (OUT_HEIGHT + 1, 0xff)] { sccb_write16(&mut c, r, v); }
        sccb_write16(&mut c, STREAM, 1);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height), ARRAY);
    }

    #[test]
    fn id_is_read_only_and_soft_reset_restores_power_on() {
        let mut c = Ov02c10::new();
        sccb_write16(&mut c, 0x300a, 0);
        assert_eq!(sccb_read16(&mut c, 0x300a), Some(0x56));
        sccb_write16(&mut c, OUT_WIDTH, 0x01);
        sccb_write16(&mut c, STREAM, 1);
        sccb_write16(&mut c, SOFT_RESET, 1);
        assert_eq!((c.output_size(), c.reg(STREAM), c.reg(SOFT_RESET)), ((1928, 1092), 0, 0));
        c.set_power_down(true);
        assert!(!sccb_write16(&mut c, STREAM, 1), "no answer while powered down");
    }
}
