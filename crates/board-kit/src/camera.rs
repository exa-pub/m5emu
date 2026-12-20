//! A camera sensor on the board's DVP port, and what it looks at. The SoC's camera interface
//! (LCD_CAM on the S3, I2S0 in camera mode on the ESP32) asks the board for a frame at every
//! VSYNC; the port answers with what the sensor's registers say it streams, made from the scene
//! the host chose (`chips::camera::CameraSource`). PWDN and RESET follow the SoC pins they hang
//! on, when the device names them.
use crate::{Lines, Shared};
use chips::camera::{self, CameraSensor, CameraSource, Image, Output, Picture, TestCard, TestPattern};
use std::sync::Arc;

#[derive(emu_snap::Snap)]
pub struct CameraPort {
    pub chip: Shared<dyn CameraSensor>,
    pub source: Box<dyn CameraSource>,
    /// PWDN, active high
    pub pwdn_pin: Option<u8>,
    /// RESETB, active low
    pub reset_pin: Option<u8>,
    /// the SoC pins of its DVP port, where the device names them
    #[snap(skip)] pub dvp: Option<esp_soc::board::DvpPins>,
    /// frames put on the bus (one per VSYNC the SoC asked for)
    pub frames: u64,
    /// the last frame, with what it was made of: re-encoding is skipped while neither changed
    cache: Option<(Output, u64, Arc<Vec<u8>>)>,
    /// bumped when the source is replaced
    epoch: u64,
    last: Option<Output>,
    pins: (bool, bool),
}

impl CameraPort {
    pub fn new(chip: Shared<dyn CameraSensor>, pwdn_pin: Option<u8>, reset_pin: Option<u8>) -> Self {
        CameraPort { chip, source: Box::new(TestCard::new()), pwdn_pin, reset_pin, dvp: None, frames: 0, cache: None, epoch: 0, last: None, pins: (false, false) }
    }
    /// PWDN and reset as the sensor last got them (`crate::probe`).
    pub(crate) fn lines(&self) -> (bool, bool) { self.pins }
    pub fn pin_mask(&self) -> u64 { [self.pwdn_pin, self.reset_pin].iter().flatten().fold(0, |m, &p| m | 1u64 << p) }
    /// Follow PWDN and RESETB. A pin the SoC does not drive is taken as inactive (the boards
    /// pull them so); the board's supply going away holds the sensor in reset. `other` is
    /// `(power_down, reset)` as other parts of the board drive them (`Wiring::camera_lines`).
    pub fn follow(&mut self, lines: &Lines, powered: bool, other: Option<(bool, bool)>) {
        let (other_pwdn, other_reset) = other.unwrap_or((false, false));
        let pwdn = other_pwdn || self.pwdn_pin.and_then(|p| lines.driven(p)).unwrap_or(false);
        let reset = !powered || other_reset || self.reset_pin.and_then(|p| lines.driven(p)).map(|level| !level).unwrap_or(false);
        if (pwdn, reset) != self.pins {
            self.pins = (pwdn, reset);
            let mut c = self.chip.lock().unwrap();
            c.set_power_down(pwdn);
            c.set_reset(reset);
        }
    }
    /// The next frame as the sensor puts it on the bus: (width, height, bytes).
    pub fn frame(&mut self) -> Option<(u32, u32, Arc<Vec<u8>>)> {
        let out = self.chip.lock().unwrap().output();
        self.last = out;
        let out = out?;
        let (scene, version) = self.source.scene();
        let version = version ^ (self.epoch << 32);
        let fresh = !matches!(out.pattern, Some(TestPattern::Noise));
        let data = match &self.cache {
            Some((o, v, data)) if fresh && *o == out && *v == version => data.clone(),
            _ => {
                let data = Arc::new(camera::frame(&out, scene, self.frames));
                self.cache = Some((out, version, data.clone()));
                data
            }
        };
        self.frames += 1;
        Some((out.width, out.height, data))
    }
    pub fn set_test_card(&mut self) { self.epoch += 1; self.source = Box::new(TestCard::new()); }
    /// A still picture, or the next frame of a live source (`live`).
    pub fn show(&mut self, image: Image, live: bool) {
        self.epoch += 1;
        self.source = Box::new(if live { Picture::live(image) } else { Picture::still(image) });
    }
    /// What the scene looks like, `w` × `h`, RGB.
    pub fn preview(&self, w: u32, h: u32) -> Vec<u8> {
        let (scene, _) = self.source.scene();
        let mut out = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h { for x in 0..w { out.extend_from_slice(&scene.pixel(x * scene.width / w.max(1), y * scene.height / h.max(1))); } }
        out
    }
    /// Members of the state object's `camera`.
    pub fn state(&self) -> String {
        let chip = self.chip.lock().unwrap().chip();
        let mut s = format!("\"chip\":\"{chip}\",\"source\":\"{}\",\"frames\":{}", self.source.name(), self.frames);
        match self.last.or_else(|| self.chip.lock().unwrap().output()) {
            Some(o) => s += &format!(",\"streaming\":true,\"width\":{},\"height\":{},\"format\":\"{}\"{}", o.width, o.height, o.format.name(), if o.pattern.is_some() { ",\"pattern\":true" } else { "" }),
            None => s += ",\"streaming\":false",
        }
        s
    }
}

/// A camera picture from the host, as the page and the API send it: `width` and `height`
/// (little-endian u32 each), a flag byte (1 = a frame of a live stream), then RGBA pixels; or a
/// zero size and an image file (binary PPM or 24/32-bit BMP).
pub fn parse_picture(data: &[u8]) -> Result<(Image, bool), String> {
    if data.len() < 9 { return Err("camera: a picture starts with its width, height and a flag".into()); }
    let (w, h) = (u32::from_le_bytes(data[0..4].try_into().unwrap()), u32::from_le_bytes(data[4..8].try_into().unwrap()));
    let live = data[8] & 1 != 0;
    let body = &data[9..];
    if w == 0 && h == 0 {
        let p = esp_soc::picture::parse(body)?;
        return Image::new(p.w, p.h, p.rgb).map(|i| (i, live)).ok_or_else(|| "camera: bad picture".into());
    }
    if w > 4096 || h > 4096 { return Err(format!("camera: {w}x{h} is larger than 4096x4096")); }
    Image::from_rgba(w, h, body).map(|i| (i, live)).ok_or_else(|| format!("camera: {} bytes are not {w}x{h} RGBA", body.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{shared, AlwaysOn, Board, DeviceInfo, I2cBus};
    use chips::camera::ov2640::{self, Ov2640};
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    fn device() -> &'static DeviceInfo {
        let toml = r##"
            [[device]]
            id = "cam-test"
            title = "camera test"
            summary = "a sensor on pins"
            chip = { soc = "esp32s3", package = "ESP32-S3", flash_mb = 8 }
            parts = ["camera"]
            [device.look]
            width = 40.0
            height = 40.0
            corner = 2.0
            color = "#222"
            screen = [0.0, 0.0, 1.0, 1.0]
            pixels = [1, 1]
        "##;
        Box::leak(Box::new(crate::Family::parse(toml).unwrap())).device("cam-test")
    }
    fn board() -> (Board, Shared<Ov2640>) {
        let cam = shared(Ov2640::new());
        let b = Board::new(device(), AlwaysOn).with_i2c(I2cBus::new(4, 5).chip(0x30, &cam)).with_camera(&cam, Some(32), None).ready();
        (b, cam)
    }

    #[test]
    fn frames_follow_the_sensor_and_the_source() {
        let (mut b, cam) = board();
        let (w, h, f) = b.camera_frame().unwrap();
        assert_eq!((w, h, f.len()), (1600, 1200, 1600 * 1200 * 2), "power-on: UXGA YUYV");
        let again = b.camera_frame().unwrap().2;
        assert!(Arc::ptr_eq(&f, &again), "an unchanged frame is not encoded again");
        {
            let mut c = cam.lock().unwrap();
            c.dsp[ov2640::IMAGE_MODE as usize] = 0x08;             // RGB565
            c.dsp[ov2640::ZMOW as usize] = 80; c.dsp[ov2640::ZMOH as usize] = 60; c.dsp[ov2640::ZMHH as usize] = 0;
        }
        // a red picture from the page, 2 x 1 RGBA
        let mut blob = vec![2, 0, 0, 0, 1, 0, 0, 0, 0];
        blob.extend_from_slice(&[255, 0, 0, 255, 255, 0, 0, 255]);
        b.host_blob("camera", blob).unwrap();
        let (w, h, f) = b.camera_frame().unwrap();
        assert_eq!((w, h), (320, 240));
        assert_eq!(f[..2], [0xf8, 0x00]);
        assert!(b.host_state().contains("\"camera\":{\"chip\":\"OV2640\",\"source\":\"image\""), "{}", b.host_state());
        b.host_command(&parse_json(r#"{"t":"camera","source":"test"}"#).unwrap()).unwrap();
        assert!(b.host_state().contains("\"source\":\"test\""));
        assert!(b.host_state().contains("\"format\":\"rgb565\""));
    }

    #[test]
    fn pwdn_pin_stops_the_sensor() {
        let (mut b, _) = board();
        b.gpio_output_at(0, &[(32, true)], 1 << 32, 1 << 32);
        assert!(b.camera_frame().is_none(), "PWDN high");
        let mut d = b.i2c_devices().into_iter().find(|(_, a, _)| *a == 0x30).unwrap().2;
        assert!(!d.start(false), "and it does not answer");
        b.gpio_output_at(1, &[(32, false)], 1 << 32, 0);
        assert!(b.camera_frame().is_some());
    }

    #[test]
    fn pictures_from_the_host_are_checked() {
        assert!(parse_picture(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2, 3, 4]).unwrap().1, "live flag");
        assert!(parse_picture(&[2, 0, 0, 0, 1, 0, 0, 0, 0, 1, 2, 3, 4]).is_err(), "too few pixels");
        let mut ppm = vec![0u8; 9];
        ppm.extend_from_slice(b"P6 1 1 255\n\x01\x02\x03");
        assert_eq!(parse_picture(&ppm).unwrap().0.rgb, [1, 2, 3]);
    }
}
