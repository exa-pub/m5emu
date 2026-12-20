//! What a part on an I2S data line makes of the clocks on its pins. A part takes its clocks from
//! the pins of its bus: a standard part (an amplifier, a codec, an I2S microphone) BCLK and WS,
//! a PDM microphone its clock from the bus's WS pin. Which signal is on those pins is what the
//! GPIO matrix routes there (`esp_soc::board::I2sPins`), so boards whose parts share a pin
//! (M5Stack Core2: GPIO0 is the speaker's LRCK and the microphone's PDM clock) hear what the
//! hardware does: the microphone runs only while its pin carries a PDM clock, the amplifier only
//! while it carries a word clock, and a firmware that switches the pin between them gets each
//! part in turn.
//!
//! A PDM microphone's clock limits are the SPM1423's (Knowles SPM1423HM4H-B, Rev A, sheet 3,
//! section 6: active from 1.0 to 3.25 MHz, asleep with no output below 1 kHz,
//! [datasheet](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/SPM1423HM4H-B_datasheet_en.pdf)).
//!
//! Known discrepancies (guesses):
//! - The SPM1423's limits stand for every PDM microphone.
//! - Between 1 kHz and 1 MHz, and above 3.25 MHz, the datasheet specifies nothing: the
//!   microphone is taken to run and put out a bit stream that does not follow the sound.
//! - A standard part whose WS or BCLK carries no clock, or a clock of the other kind or a PDM
//!   clock, puts out nothing (a microphone) or plays nothing (an amplifier).
//! - What a receiver makes of data in the other format is approximated: a PDM bit stream read
//!   as words by a first-order sigma-delta of the sound, 16 bits a word; words read by the PDM
//!   filter as the density of ones in each 64 bits. Garbled playback is silence.
//! - A master side's clocks are on every pin the matrix routes them to, whether the side runs or
//!   not; the SoC reports them only at a transfer.
//! - A side in slave mode takes its clocks from the pins, which a part drives: nothing is
//!   checked then (unless it takes them from its own unit, loopback), nor for a part whose bus
//!   names no clock pin.
use esp_soc::board::{I2sClockKind, I2sPins};

/// Below this the SPM1423 sleeps and drives nothing.
pub const PDM_SLEEP_HZ: u32 = 1_000;
/// The SPM1423's clock range in operation.
pub const PDM_MIN_HZ: u32 = 1_000_000;
pub const PDM_MAX_HZ: u32 = 3_250_000;

/// The clock pins a part on an I2S data line takes its clocks from (from its bus), and whether
/// it is a PDM microphone, whose clock is the WS pin. No pins: not checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortClock { pub ws: Option<u8>, pub bclk: Option<u8>, pub pdm: bool }

/// What a part does with the clocks it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// it runs in step with the side that moves the data
    Clocked,
    /// no clock it can run on: it drives nothing (an input) or plays nothing (an output)
    Silent,
    /// it runs, but what reaches the other end does not follow the sound
    Garbled,
}

impl PortClock {
    /// A slave side takes its clocks from the pins, which a part drives, unless it takes them
    /// from its own unit's master side (loopback): then they are the master's on the pins.
    fn checked(&self, pins: &I2sPins) -> bool { (self.ws.is_some() || self.bclk.is_some()) && (!pins.side.slave || pins.side.loopback) }

    /// A standard part: its named pins carry a bit and a word clock of a master side not in PDM;
    /// framed by another unit at another rate, its frames do not follow the transfer's.
    fn standard(&self, pins: &I2sPins) -> Heard {
        let mut out = Heard::Clocked;
        for (pin, kind) in [(self.bclk, I2sClockKind::Bck), (self.ws, I2sClockKind::Ws)] {
            let Some(pin) = pin else { continue };
            match pins.on(pin) {
                Some(c) if c.kind == kind && !c.pdm => if c.unit != pins.unit && c.rate != pins.side.rate { out = Heard::Garbled; },
                _ => return Heard::Silent,
            }
        }
        out
    }

    /// What a part on a data input puts on it for the receiving side `pins`.
    pub fn input(&self, pins: &I2sPins) -> Heard {
        if !self.checked(pins) { return Heard::Clocked; }
        if !self.pdm {
            return match self.standard(pins) { Heard::Clocked if pins.side.pdm => Heard::Garbled, h => h };
        }
        let Some(c) = self.ws.and_then(|p| pins.on(p)) else { return Heard::Silent };
        if c.hz < PDM_SLEEP_HZ { return Heard::Silent; }
        let own = c.kind == I2sClockKind::Ws && c.pdm && c.unit == pins.unit;
        if own && pins.side.pdm && (PDM_MIN_HZ..=PDM_MAX_HZ).contains(&c.hz) { Heard::Clocked } else { Heard::Garbled }
    }

    /// What a part on a data output makes of the transmitting side `pins`.
    pub fn output(&self, pins: &I2sPins) -> Heard {
        if !self.checked(pins) { return Heard::Clocked; }
        if pins.side.pdm { return Heard::Garbled; }
        self.standard(pins)
    }
}

/// A PDM bit stream read as words by a standard receiver: each sample becomes 16 bits of a
/// first-order sigma-delta modulator, the first bit in the word's top.
pub fn pdm_as_words(samples: &[i16]) -> Vec<i16> {
    let mut acc = 0i32;
    samples.iter().map(|&s| {
        let mut w = 0u16;
        for _ in 0..16 {
            acc += s as i32;
            let bit = acc >= 0;
            acc -= if bit { 32767 } else { -32768 };
            w = w << 1 | bit as u16;
        }
        w as i16
    }).collect()
}

/// Words read by a PDM receiver: the receiver's filter turns the density of ones in each 64
/// bits into a sample; `words` holds four words a sample.
pub fn words_as_pdm(words: &[i16]) -> Vec<i16> {
    words.chunks(4).map(|c| {
        let ones: u32 = c.iter().map(|w| (*w as u16).count_ones()).sum();
        let bits = 16 * c.len() as i32;
        ((ones as i32 * 2 - bits) * 32767 / bits.max(1)) as i16
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::{I2sClock, I2sSide};

    fn clock(pin: u8, unit: u8, tx: bool, kind: I2sClockKind, pdm: bool, rate: u32, hz: u32) -> (u8, I2sClock) {
        (pin, I2sClock { unit, tx, kind, pdm, rate, hz })
    }
    const CORE2_MIC: PortClock = PortClock { ws: Some(0), bclk: Some(12), pdm: true };
    const CORE2_AMP: PortClock = PortClock { ws: Some(0), bclk: Some(12), pdm: false };

    /// I2S1 transmits to the amplifier at 48 kHz, 32 bits a frame: BCLK 12, LRCK 0.
    fn speaker() -> Vec<(u8, I2sClock)> {
        vec![clock(0, 1, true, I2sClockKind::Ws, false, 48_000, 48_000), clock(12, 1, true, I2sClockKind::Bck, false, 48_000, 1_536_000)]
    }
    /// I2S0 receives PDM at 16 kHz, the PDM clock (16 kHz × 64) on GPIO0.
    fn microphone() -> Vec<(u8, I2sClock)> { vec![clock(0, 0, false, I2sClockKind::Ws, true, 16_000, 1_024_000)] }
    fn rx(pdm: bool, clocks: Vec<(u8, I2sClock)>) -> I2sPins { I2sPins { unit: 0, tx: false, side: I2sSide { pdm, slave: false, loopback: false, rate: 16_000, bck_hz: 1_024_000 }, clocks } }
    fn tx(clocks: Vec<(u8, I2sClock)>) -> I2sPins { I2sPins { unit: 1, tx: true, side: I2sSide { pdm: false, slave: false, loopback: false, rate: 48_000, bck_hz: 1_536_000 }, clocks } }

    #[test]
    fn core2_switching_gpio0_between_speaker_and_microphone_runs_each_in_turn() {
        // the microphone's turn: GPIO0 carries the PDM clock
        assert_eq!(CORE2_MIC.input(&rx(true, microphone())), Heard::Clocked);
        // the speaker's I2S1 still has BCLK on 12, but its LRCK lost GPIO0 to the PDM clock
        let mut both = microphone();
        both.push(speaker()[1]);
        assert_eq!(CORE2_AMP.output(&tx(both)), Heard::Silent, "a PDM clock is no word clock");
        // the speaker's turn: GPIO0 carries the 48 kHz LRCK
        assert_eq!(CORE2_AMP.output(&tx(speaker())), Heard::Clocked);
        // the microphone, still receiving, now clocked by a 48 kHz LRCK: out of its range
        assert_eq!(CORE2_MIC.input(&rx(true, speaker())), Heard::Garbled);
        // nothing on GPIO0: asleep
        assert_eq!(CORE2_MIC.input(&rx(true, vec![])), Heard::Silent);
    }

    #[test]
    fn a_pdm_microphone_needs_its_receivers_pdm_clock_in_range() {
        assert_eq!(CORE2_MIC.input(&rx(false, microphone())), Heard::Garbled, "a standard receiver reads the bits as words");
        let slow = vec![clock(0, 0, false, I2sClockKind::Ws, true, 8_000, 512_000)];
        assert_eq!(CORE2_MIC.input(&rx(true, slow)), Heard::Garbled, "512 kHz is below the SPM1423's range");
        let idle = vec![clock(0, 0, false, I2sClockKind::Ws, true, 8, 512)];
        assert_eq!(CORE2_MIC.input(&rx(true, idle)), Heard::Silent, "below 1 kHz it sleeps");
    }

    #[test]
    fn a_standard_part_runs_on_any_master_clocks_of_its_rate() {
        let codec = PortClock { ws: Some(0), bclk: Some(12), pdm: false };
        let mut pins = rx(false, speaker());
        pins.side.rate = 48_000;
        assert_eq!(codec.input(&pins), Heard::Clocked, "full duplex: the receiver on the transmitter's clocks");
        pins.side.rate = 16_000;
        assert_eq!(codec.input(&pins), Heard::Garbled, "another unit's clocks at another rate");
        pins.side.slave = true;
        assert_eq!(codec.input(&pins), Heard::Clocked, "a slave side: the part drives the clocks");
        pins.side.loopback = true;
        pins.clocks.clear();
        assert_eq!(codec.input(&pins), Heard::Silent, "a slave on its unit's own clocks, which are on no pin");
        assert_eq!(PortClock::default().input(&rx(false, vec![])), Heard::Clocked, "no clock pins known");
    }

    #[test]
    fn data_in_the_wrong_format() {
        assert_eq!(pdm_as_words(&[0]), [0xaaaau16 as i16], "silence is every other bit");
        assert_eq!(pdm_as_words(&[32767]), [-1], "full scale is all ones");
        assert_eq!(words_as_pdm(&[-1, -1, -1, -1]), [32767]);
        assert_eq!(words_as_pdm(&[0x5555, 0x5555, 0x5555, 0x5555]), [0]);
    }
}
