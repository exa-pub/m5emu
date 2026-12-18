//! A chain of SK6812 / WS2812 addressable LEDs: 24 bits per LED, green first, most significant
//! bit first; the first LED keeps the first 24 bits and passes the rest on.
#[derive(emu_snap::Snap)]
pub struct Strip {
    pub leds: Vec<[u8; 3]>,
    /// bumped on every refresh that changed a colour
    pub updates: u64,
    pub frames: u64,
}
impl Strip {
    pub fn new(count: usize) -> Self { Strip { leds: vec![[0; 3]; count], updates: 0, frames: 0 } }
    /// One refresh, as bits in the order they were sent. LEDs past the end of the data keep their colour.
    pub fn frame(&mut self, bits: &[bool]) {
        self.frames += 1;
        let mut changed = false;
        for (i, led) in self.leds.iter_mut().enumerate() {
            let Some(chunk) = bits.get(i * 24..i * 24 + 24) else { break };
            let byte = |n: usize| chunk[n * 8..n * 8 + 8].iter().fold(0u8, |v, &b| (v << 1) | b as u8);
            let rgb = [byte(1), byte(0), byte(2)];
            if *led != rgb { *led = rgb; changed = true; }
        }
        if changed { self.updates += 1; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn green_comes_first_and_short_frames_leave_the_tail() {
        let mut s = Strip::new(3);
        let bits = |bytes: &[u8]| -> Vec<bool> { bytes.iter().flat_map(|b| (0..8).map(move |i| b & (0x80 >> i) != 0)).collect() };
        s.frame(&bits(&[0x10, 0x20, 0x30, 0, 0xff, 0, 1, 2, 3]));
        assert_eq!(s.leds, [[0x20, 0x10, 0x30], [0xff, 0, 0], [2, 1, 3]]);
        s.frame(&bits(&[0, 0, 0]));
        assert_eq!(s.leds, [[0, 0, 0], [0xff, 0, 0], [2, 1, 3]]);
        assert_eq!(s.updates, 2);
    }
}
