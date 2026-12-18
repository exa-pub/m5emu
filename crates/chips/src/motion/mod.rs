//! Accelerometers, gyroscopes and magnetometers. Each chip implements `MotionSensor` or
//! `Magnetometer`, through which the host tilts and turns the board and sets the field around it.
pub mod bmi270;
pub mod bmm150;
pub mod icm_42607_p;
pub mod lis2dh12;
pub mod lsm6ds3tr_c;
pub mod mpu6886;
pub mod qma6100p;
pub mod sc7a20;
pub mod qmi8658;

/// What a motion sensor is held in: acceleration in g, rotation in degrees per second.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Motion { pub accel_g: [f32; 3], pub gyro_dps: [f32; 3], pub temperature: f32 }
impl Default for Motion { fn default() -> Self { Motion { accel_g: [0.0, 0.0, 1.0], gyro_dps: [0.0; 3], temperature: 28.0 } } }

/// The host-facing side of an accelerometer / gyroscope.
pub trait MotionSensor: emu_snap::Snap {
    fn set_motion(&mut self, m: Motion);
    fn motion(&self) -> Motion;
    /// Emulated time, ns, for sensors that keep a sample clock.
    fn advance(&mut self, _now: u64) {}
}
emu_snap::snap_dyn!(dyn MotionSensor, dyn MotionSensor + Send);

/// The host-facing side of a magnetometer: the magnetic field at the chip, µT, in its own axes.
pub trait Magnetometer: emu_snap::Snap {
    fn set_field(&mut self, ut: [f32; 3]);
    fn field(&self) -> [f32; 3];
    /// Emulated time, ns, for sensors that sample at a rate.
    fn advance(&mut self, _now: u64) {}
}
emu_snap::snap_dyn!(dyn Magnetometer, dyn Magnetometer + Send);
