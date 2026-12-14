//! Real-time clocks. Each chip implements `RealTimeClock`, through which the host sets the time.
pub mod bm8563;

/// The host-facing side of a real-time clock.
pub trait RealTimeClock {
    fn set_unix(&mut self, unix: i64);
    fn unix(&self) -> i64;
    fn advance(&mut self, now: u64);
}
