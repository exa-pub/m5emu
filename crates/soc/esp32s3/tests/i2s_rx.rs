//! I2S receive: what the board drives on the data input reaches memory through GDMA, and what
//! the SoC transmits passes through whatever is on the data output.
use emu_core::Bus;
use std::sync::{Arc, Mutex};

/// A board with a stereo source on GPIO14 and an amplifier at half volume on GPIO13.
#[derive(emu_snap::Snap)]
struct Codec(Arc<Mutex<Vec<(u8, u32, u8, usize)>>>);
impl esp_soc::BoardModel for Codec {
    fn name(&self) -> &'static str { "codec" }
    fn i2s_input(&mut self, pin: u8, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>> {
        self.0.lock().unwrap().push((pin, rate, slots, frames));
        (pin == 14).then(|| (0..frames).flat_map(|_| [1000, -1000]).collect())
    }
    fn i2s_output(&mut self, pin: u8, _rate: u32, _channels: u8, samples: &mut [i16]) {
        if pin == 13 { for s in samples { *s /= 2; } }
    }
}

const I2S1: u32 = 0x6002_d000;
const GDMA: u32 = 0x6003_f000;
const DESC: u32 = 0x3fc9_0000;
const BUF: u32 = 0x3fc9_0100;

#[test]
fn received_frames_reach_memory_in_the_programmed_layout() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut m = esp32s3::machine_at_240([0; 6]);
    m.bus.board = Box::new(Codec(asked.clone()));
    let b = &mut m.bus;
    // I2S1 data in from GPIO14 through the matrix
    b.write32(0x6000_4154 + 30 * 4, 0x80 | 14).unwrap();
    // 160 MHz / 40 / 8 = 500 kHz BCK, 16-bit slots, two of them: 15625 frames a second
    for (off, v) in [(0x30, (1 << 26) | (2 << 27) | 40), (0x28, (7 << 7) | (15 << 13) | (15 << 18) | (15 << 24)), (0x50, (1 << 16) | 0b11), (0x64, 64)] {
        b.write32(I2S1 + off, v).unwrap();
    }
    // one 64-byte descriptor owned by the DMA
    b.write32(DESC, (1 << 31) | 64).unwrap();
    b.write32(DESC + 4, BUF).unwrap();
    b.write32(DESC + 8, 0).unwrap();
    b.write32(GDMA + 0x48, 4).unwrap();                         // IN channel 0 on I2S1
    b.write32(GDMA + 0x20, (1 << 22) | (DESC & 0xf_ffff)).unwrap();
    b.write32(I2S1 + 0x20, 1 << 2).unwrap();                    // RX_START
    assert_eq!(b.periph.i2s1.rx_rate(), 15_625);
    b.tick(240_000);                                            // 1 ms: 15 frames
    b.flush_ticks();
    let (pin, rate, slots, _) = asked.lock().unwrap()[0];
    assert_eq!((pin, rate, slots), (14, 15_625, 2));
    assert_eq!(b.read32(BUF).unwrap(), (1000u32) | ((-1000i16 as u16 as u32) << 16), "left then right, 16 bits each");
    b.tick(240_000);
    b.flush_ticks();
    let ch = &b.periph.gdma.inp[0];
    assert_ne!(ch.int_raw & 0b10, 0, "IN_SUC_EOF after RXEOF_NUM bytes");
    assert_eq!(b.read32(DESC).unwrap() & (1 << 31), 0, "the descriptor is handed back");
    // mono: only the first slot goes to memory
    b.write32(I2S1 + 0x20, (1 << 2) | (1 << 5)).unwrap();
    assert_eq!(b.periph.i2s1.rx_pack(&[7, 8, 9, 10]), [7i16, 9].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
}

/// What esp-hal's driver polls (e985953b, src/i2s/master/mod.rs `I2sRxDmaTransfer::is_done`): RX_DONE
/// stays 0 through a stream whose ring the firmware empties, whatever EOFs it has, and comes when a
/// one-shot read's list has ended and the FIFO behind it is full.
#[test]
fn rx_done_ends_a_one_shot_read_and_not_a_stream() {
    for next in [DESC, 0] {
        let mut m = esp32s3::machine_at_240([0; 6]);
        m.bus.board = Box::new(Codec(Arc::new(Mutex::new(Vec::new()))));
        let b = &mut m.bus;
        b.write32(0x6000_4154 + 30 * 4, 0x80 | 14).unwrap();
        for (off, v) in [(0x30, (1 << 26) | (2 << 27) | 40), (0x28, (7 << 7) | (15 << 13) | (15 << 18) | (15 << 24)), (0x50, (1 << 16) | 0b11), (0x64, 0xffff_fffe)] {
            b.write32(I2S1 + off, v).unwrap();
        }
        // one descriptor, looped to itself or the last
        for (off, v) in [(0, (1 << 31) | 1024), (4, BUF), (8, next)] { b.write32(DESC + off, v).unwrap(); }
        b.write32(GDMA + 0x48, 4).unwrap();
        b.write32(GDMA + 0x20, (1 << 22) | (DESC & 0xf_ffff)).unwrap();
        b.write32(I2S1 + 0x20, 2 << 13 | 1 << 2).unwrap();
        // 62.5 bytes a millisecond: the list ends after 16.4 ms, 256 more bytes take 4.1
        let mut done = None;
        for ms in 1..=200 {
            b.tick(240_000);
            b.flush_ticks();
            if done.is_none() && b.read32(I2S1 + 0xc).unwrap() & 1 != 0 { done = Some(ms); }
        }
        let ch = b.periph.gdma.inp[0].int_raw;
        if next == 0 { assert_eq!((done, ch >> 4 & 1), (Some(21), 1), "the list ended: IN_DSCR_EMPTY"); }
        else { assert_eq!((done, ch >> 1 & 1), (None, 1), "three EOFs"); }
    }
}
