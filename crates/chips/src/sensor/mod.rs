//! Environment and light sensors: temperature, humidity and pressure (SHTC3, SHT3x, SHT4x, AHT20, BME280), ambient
//! light and proximity (LTR-553ALS, LTR-303ALS). Each chip implements the host-facing trait of
//! what it measures — `EnvironmentSensor` or `LightSensor` — through which the host (the page,
//! or the world's surroundings: `world ambient`) sets the quantities the chip reads.
pub mod aht20;
pub mod aht30;
pub mod bme280;
pub mod gxhtc3;
pub mod ltr553;
pub mod ltr_303als;
pub mod sht30;
pub mod sht40;
pub mod shtc3;

/// The air at the sensor.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Environment {
    /// °C
    pub temperature: f32,
    /// relative humidity, %
    pub humidity: f32,
    /// hPa
    pub pressure: f32,
    /// resistance of a metal-oxide gas sensor's hot plate, kΩ (falls as VOCs rise)
    pub gas: f32,
}
impl Default for Environment { fn default() -> Self { Environment { temperature: 23.0, humidity: 45.0, pressure: 1013.25, gas: 50.0 } } }

/// The host-facing side of a temperature / humidity / pressure / gas sensor.
pub trait EnvironmentSensor: emu_snap::Snap {
    fn set_environment(&mut self, e: Environment);
    fn environment(&self) -> Environment;
    /// Emulated time, ns, for sensors whose conversions take time.
    fn advance(&mut self, _now: u64) {}
}
emu_snap::snap_dyn!(dyn EnvironmentSensor, dyn EnvironmentSensor + Send);

/// The light at a light sensor, and what is in front of its proximity LED.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Light {
    /// illuminance, lux
    pub lux: f32,
    /// infrared share of the light the visible+IR photodiode sees (sunlight about 0.3,
    /// white LEDs about 0.05)
    pub infrared: f32,
    /// how much of the proximity LED's light comes back, 0 (nothing in front) .. 1 (covered)
    pub proximity: f32,
}
impl Default for Light { fn default() -> Self { Light { lux: 300.0, infrared: 0.2, proximity: 0.0 } } }

/// The host-facing side of an ambient-light / proximity sensor.
pub trait LightSensor: emu_snap::Snap {
    fn set_light(&mut self, l: Light);
    fn light(&self) -> Light;
    /// Emulated time, ns, for sensors that integrate.
    fn advance(&mut self, _now: u64) {}
}
emu_snap::snap_dyn!(dyn LightSensor, dyn LightSensor + Send);

/// Sensirion's (and Aosong's) CRC-8: polynomial 0x31, initial value 0xFF, no final XOR.
pub(crate) fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0xffu8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 { crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x31 } else { crc << 1 }; }
    }
    crc
}
/// A 16-bit word followed by its CRC, as Sensirion sensors send them.
pub(crate) fn word(v: u16) -> [u8; 3] { let b = v.to_be_bytes(); [b[0], b[1], crc8(&b)] }

#[cfg(test)]
mod tests {
    #[test]
    fn a_frame_with_its_crc_leaves_no_remainder() {
        // linux aht10.c crc8_check: the CRC over the frame including its CRC byte is zero
        for v in [0x0000u16, 0xbeef, 0x6666, 0xffff] { assert_eq!(super::crc8(&super::word(v)), 0); }
    }
}
