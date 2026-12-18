//! The physical world at the device (docs/world.md, "Physical world for sensors", step 12): air
//! temperature, humidity and pressure, illuminance, a sound source, the device's orientation and
//! its battery, each a value that steps or ramps linearly in emulated time. The machine samples
//! it while something changes and hands each quantity to the board as the page's commands for
//! that kind of part (`env`, `light`, `imu`, `battery`, the microphones' sound), so any device
//! with such a part follows, and the world knows no chip.
//!
//! Commands (`world ambient ...`, `world pose ...`, `world battery ...`):
//! - `ambient temperature|humidity|pressure|light VALUE [over T]`: °C, %RH, hPa, lux; with
//!   `over`, a ramp from the present value (T in s or ms);
//! - `ambient sound DB [tone HZ] [at X,Y]`, `ambient sound off`: a tone source with its level in
//!   dB SPL at 1 m, `at` metres from the device (1 m east by default), -6 dB per doubling of the
//!   distance; the microphones hear it;
//! - `pose roll|pitch|yaw DEGREES [over T]`: the device's orientation, rotations about its x, y
//!   and z axes applied yaw, then pitch, then roll; the accelerometer reads the reaction to
//!   gravity in the device's axes (+1 g on z lying flat, face up) and the gyroscope the rate of
//!   turn while a ramp runs;
//! - `battery PERCENT [over T]`.

/// A value that steps, or ramps linearly from `from` at `t0` to `to` at `t1`.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Ramp { from: f64, to: f64, t0_us: u64, t1_us: u64 }

impl Ramp {
    pub const fn constant(v: f64) -> Self { Ramp { from: v, to: v, t0_us: 0, t1_us: 0 } }
    pub fn at(&self, t: u64) -> f64 {
        if t >= self.t1_us || self.t1_us <= self.t0_us { return self.to; }
        if t <= self.t0_us { return self.from; }
        self.from + (self.to - self.from) * (t - self.t0_us) as f64 / (self.t1_us - self.t0_us) as f64
    }
    /// Its rate of change at `t`, per second.
    pub fn rate(&self, t: u64) -> f64 {
        if t < self.t0_us || t >= self.t1_us || self.t1_us <= self.t0_us { 0.0 } else { (self.to - self.from) * 1e6 / (self.t1_us - self.t0_us) as f64 }
    }
    /// Go to `v` from wherever it is at `now`, in `over_us` (0: at once).
    pub fn set(&mut self, v: f64, over_us: u64, now: u64) { *self = Ramp { from: self.at(now), to: v, t0_us: now, t1_us: now + over_us }; }
    fn running(&self, t: u64) -> bool { t < self.t1_us }
}

/// The quantities, as the board's commands carry them.
#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub struct Sample {
    pub temperature: f64, pub humidity: f64, pub pressure: f64, pub lux: f64,
    /// accelerometer (g) and gyroscope (°/s) in the device's axes
    pub accel_g: [f64; 3], pub gyro_dps: [f64; 3],
    pub battery: f64,
    /// the sound at the device: level in dB SPL and frequency, if a source plays
    pub sound: Option<(f64, f64)>,
}

#[derive(Clone, Debug, emu_snap::Snap)]
pub struct Ambient {
    pub temperature: Ramp, pub humidity: Ramp, pub pressure: Ramp, pub lux: Ramp,
    pub roll: Ramp, pub pitch: Ramp, pub yaw: Ramp,
    pub battery: Ramp,
    /// a tone source: level at 1 m (dB SPL), frequency, position (metres)
    pub sound: Option<(f64, f64, (f64, f64))>,
    /// which quantities a command touched: only those go to the board, so a device's page
    /// controls stay in charge of the rest
    touched: Touched,
    /// when the machine should sample next; None while nothing changes
    pub next_us: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
pub struct Touched { pub env: bool, pub light: bool, pub imu: bool, pub battery: bool }

/// How often the machine samples while a ramp runs (**guess**: fast enough for sensors polled at
/// 1-10 Hz and for a pose ramp's gyroscope).
pub const SAMPLE_US: u64 = 50_000;

impl Default for Ambient {
    fn default() -> Self {
        Ambient { temperature: Ramp::constant(23.0), humidity: Ramp::constant(45.0), pressure: Ramp::constant(1013.25), lux: Ramp::constant(300.0),
                  roll: Ramp::constant(0.0), pitch: Ramp::constant(0.0), yaw: Ramp::constant(0.0), battery: Ramp::constant(100.0),
                  sound: None, touched: Touched::default(), next_us: None }
    }
}

fn duration_us(s: &str) -> Result<u64, String> {
    let v = if let Some(ms) = s.strip_suffix("ms") { ms.parse::<f64>().map(|x| x * 1e3) } else { s.trim_end_matches('s').parse::<f64>().map(|x| x * 1e6) };
    v.map(|x| x.max(0.0) as u64).map_err(|_| format!("{s}: a duration (s or ms)"))
}

impl Ambient {
    /// Whether `cmd` is one of the ambient commands.
    pub fn handles(cmd: &str) -> bool { matches!(cmd.split_whitespace().next(), Some("ambient" | "pose" | "battery")) }
    pub fn touched(&self) -> Touched { self.touched }

    pub fn command(&mut self, cmd: &str, now_us: u64) -> Result<String, String> {
        let w: Vec<&str> = cmd.split_whitespace().collect();
        let over = |rest: &[&str]| -> Result<u64, String> { match rest { ["over", t, ..] => duration_us(t), [] => Ok(0), r => Err(format!("{}: over T", r.join(" "))) } };
        let num = |s: &str| s.parse::<f64>().map_err(|_| format!("{s}: not a number"));
        let msg = match w.as_slice() {
            ["ambient", "sound", "off"] => { self.sound = None; "silence".to_string() }
            ["ambient", "sound", db, rest @ ..] => {
                let (mut hz, mut at) = (1000.0, (1.0, 0.0));
                let mut it = rest.iter();
                while let Some(a) = it.next() {
                    match *a {
                        "tone" => hz = num(it.next().ok_or("tone HZ")?)?,
                        "at" => { let p = it.next().ok_or("at X,Y")?; let (x, y) = p.split_once(',').ok_or("at X,Y")?; at = (num(x)?, num(y)?); }
                        _ => return Err(format!("ambient sound: {a}?")),
                    }
                }
                self.sound = Some((num(db.trim_end_matches("dB"))?, hz, at));
                format!("a {hz} Hz tone of {db} dB SPL at 1 m from {},{}", at.0, at.1)
            }
            ["ambient", what, v, rest @ ..] => {
                let (v, t) = (num(v)?, over(rest)?);
                let r = match *what {
                    "temperature" => { self.touched.env = true; &mut self.temperature }
                    "humidity" => { self.touched.env = true; &mut self.humidity }
                    "pressure" => { self.touched.env = true; &mut self.pressure }
                    "light" | "lux" => { self.touched.light = true; &mut self.lux }
                    _ => return Err(format!("ambient {what}: temperature, humidity, pressure, light or sound")),
                };
                r.set(v, t, now_us);
                format!("{what} to {v} over {} s", t as f64 / 1e6)
            }
            ["pose", axis, deg, rest @ ..] => {
                let (v, t) = (num(deg)?, over(rest)?);
                self.touched.imu = true;
                match *axis { "roll" => self.roll.set(v, t, now_us), "pitch" => self.pitch.set(v, t, now_us), "yaw" => self.yaw.set(v, t, now_us), a => return Err(format!("pose {a}: roll, pitch or yaw")) }
                format!("{axis} to {v}° over {} s", t as f64 / 1e6)
            }
            ["battery", pct, rest @ ..] => {
                let (v, t) = (num(pct.trim_end_matches('%'))?, over(rest)?);
                self.touched.battery = true;
                self.battery.set(v.clamp(0.0, 100.0), t, now_us);
                format!("battery to {v} % over {} s", t as f64 / 1e6)
            }
            _ => return Err("ambient temperature|humidity|pressure|light V [over T], ambient sound DB [tone HZ] [at X,Y], pose roll|pitch|yaw DEG [over T], battery PCT [over T]".into()),
        };
        self.next_us = Some(now_us);
        Ok(msg)
    }

    /// The quantities at `t`, the device at `device` (metres) for the sound.
    pub fn sample(&self, t: u64, device: (f64, f64)) -> Sample {
        let (r, p) = (self.roll.at(t).to_radians(), self.pitch.at(t).to_radians());
        // the reaction to gravity, (0, 0, 1 g) in the world, in the device's axes: R^T z for
        // R = Rz(yaw) Ry(pitch) Rx(roll); its third row is (-sin p, cos p sin r, cos p cos r)
        let accel_g = [-p.sin(), p.cos() * r.sin(), p.cos() * r.cos()];
        // body rates from the Euler rates (the kinematic equations for this order)
        let (dr, dp, dy) = (self.roll.rate(t), self.pitch.rate(t), self.yaw.rate(t));
        let gyro_dps = [dr - dy * p.sin(), dp * r.cos() + dy * p.cos() * r.sin(), -dp * r.sin() + dy * p.cos() * r.cos()];
        let sound = self.sound.map(|(db, hz, at)| {
            let d = ((device.0 - at.0).powi(2) + (device.1 - at.1).powi(2)).sqrt().max(0.1);
            (db - 20.0 * d.log10(), hz)
        });
        Sample { temperature: self.temperature.at(t), humidity: self.humidity.at(t).clamp(0.0, 100.0), pressure: self.pressure.at(t), lux: self.lux.at(t).max(0.0),
                 accel_g, gyro_dps, battery: self.battery.at(t), sound }
    }

    /// After sampling at `t`: when to sample again (None: nothing changes until a command).
    pub fn sampled(&mut self, t: u64) {
        let running = [self.temperature, self.humidity, self.pressure, self.lux, self.roll, self.pitch, self.yaw, self.battery].iter().any(|r| r.running(t));
        self.next_us = (running || self.sound.is_some()).then_some(t + SAMPLE_US);
    }
}

/// Samples of a tone at `db` dB SPL for a digital MEMS microphone, `n` at `rate` Hz from sample
/// `phase`: such a microphone gives -26 dBFS at 94 dB SPL (the usual datasheet sensitivity,
/// **guess** for any particular part).
pub fn tone(db: f64, hz: f64, rate: u32, phase: u64, n: usize) -> Vec<i16> {
    let amp = 32767.0 * 10f64.powf((db - 94.0 - 26.0) / 20.0) * std::f64::consts::SQRT_2;
    (0..n).map(|i| (amp.min(32767.0) * (2.0 * std::f64::consts::PI * hz * (phase + i as u64) as f64 / rate as f64).sin()) as i16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ramp_runs_from_where_it_is_and_turning_90_degrees_swaps_the_axes() {
        let mut a = Ambient::default();
        a.command("ambient temperature 30 over 10s", 1_000_000).unwrap();
        assert!((a.sample(6_000_000, (0.0, 0.0)).temperature - 26.5).abs() < 1e-9);
        assert_eq!(a.sample(20_000_000, (0.0, 0.0)).temperature, 30.0);
        a.command("pose roll 90 over 2s", 0).unwrap();
        let s = a.sample(1_000_000, (0.0, 0.0));
        assert!((s.gyro_dps[0] - 45.0).abs() < 1e-9, "45°/s about x while it turns");
        let s = a.sample(3_000_000, (0.0, 0.0));
        assert!(s.accel_g[2].abs() < 1e-9 && (s.accel_g[1] - 1.0).abs() < 1e-9 && s.gyro_dps == [0.0; 3], "on its side: gravity on y");
        a.command("pose pitch 90", 3_000_000).unwrap();
        assert!((a.sample(3_000_000, (0.0, 0.0)).accel_g[0] + 1.0).abs() < 1e-9);
        a.command("ambient sound 80 tone 1000 at 2,0", 0).unwrap();
        assert!((a.sample(0, (0.0, 0.0)).sound.unwrap().0 - (80.0 - 6.0206)).abs() < 1e-3, "-6 dB at 2 m");
        let t = tone(94.0, 1000.0, 16000, 0, 16);
        assert!((t[4] as f64 - 32767.0 * 10f64.powf(-26.0 / 20.0) * 2f64.sqrt()).abs() < 2.0, "the peak of -26 dBFS RMS");
    }
}
