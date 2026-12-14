//! OmniVision OV3660, 3 MP with a JPEG compressor, SCCB address 0x3C: the OV5640 model with
//! the OV3660's chip ID (0x300A/0x300B = 0x36/0x60, esp32-camera `ov3660_detect`) and its
//! 2080 × 1548 pixel array. esp32-camera configures it through the same registers with the same
//! values as the OV5640 (see `camera::ov5640`); the guesses listed there hold here.
use crate::camera::ov5640::{Ov5640, Variant};

pub const ADDRESS: u8 = 0x3c;

pub type Ov3660 = Ov5640;

pub fn new() -> Ov3660 { Ov5640::new(Variant::Ov3660) }

#[cfg(test)]
mod tests {
    use crate::camera::ov5640::tests::*;
    use crate::camera::tests::*;
    use crate::camera::{frame, CameraSensor, Image, PixelFormat};

    #[test]
    fn esp32_camera_brings_up_qxga_jpeg_and_svga_yuv() {
        let mut c = super::new();
        assert_eq!(c.chip(), "OV3660");
        // ov3660_detect at 0x3C after ov3640_detect has read the same ID and found no 0x364x
        probe(&mut c, 0x3660);
        set_pixformat(&mut c, 0x00, 0x30);
        set_framesize(&mut c, 2048, 1536, OV3660_4X3, true);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (2048, 1536, PixelFormat::Jpeg));
        assert_eq!(o.window, crate::camera::FULL);
        set_framesize(&mut c, 800, 600, OV3660_4X3, false);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height), (800, 600));
        assert_eq!(frame(&o, &Image::new(1, 1, vec![0, 0, 0]).unwrap(), 0).len(), 800 * 600 * 2);
        assert_eq!(sccb_read16(&mut c, 0x300a), Some(0x36));
    }
}
