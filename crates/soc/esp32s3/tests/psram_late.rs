//! `--mutate psram-late` on the bus. A process of its own: a mutation stays on for the process.
use emu_core::Bus;
use esp_periph::audit::{mutate, Mutation};
use esp_soc::board::BoardModel;
use std::sync::{Arc, Mutex};

const SPI2: u32 = 0x6002_4000;
const DESC: u32 = 0x3fc9_0100;
const SRAM: u32 = 0x3fc9_1000;
const PSRAM: u32 = 0x3c00_0000;
const LEN: u32 = 256;

#[derive(emu_snap::Snap)]
struct Panel(#[snap(skip)] Arc<Mutex<Vec<Vec<u8>>>>);
impl BoardModel for Panel {
    fn name(&self) -> &'static str { "panel" }
    fn spi_transfer(&mut self, _: u8, tx: &[u8], _: usize) -> Vec<u8> { self.0.lock().unwrap().push(tx.to_vec()); Vec::new() }
}

/// Send the `LEN` bytes at `from`; SPI_DMA_INT_RAW afterwards.
fn send(bus: &mut esp32s3::bus::SocBus, from: u32) -> u32 {
    for (at, v) in [(DESC, LEN | LEN << 12 | 1 << 30 | 1 << 31), (DESC + 4, from), (DESC + 8, 0)] { bus.write32(at, v).unwrap(); }
    let out = &mut bus.periph.gdma.out[0];
    (out.peri_sel, out.desc, out.buf_pos, out.running) = (0, DESC, 0, true);
    for (off, v) in [(0x38, u32::MAX), (0x30, 1 << 28), (0x10, 1 << 27), (0x1c, LEN * 8 - 1), (0, 1 << 24)] { bus.write32(SPI2 + off, v).unwrap(); }
    bus.tick(1_000_000);
    bus.flush_ticks();
    bus.read32(SPI2 + 0x3c).unwrap()
}

/// Of 16 transfers one goes wrong, and only from PSRAM; it ends like the others but for its flag.
#[test]
fn a_transfer_from_psram_underflows_and_one_from_sram_never() {
    mutate(Mutation::PsramLate);
    let mut m = esp32s3::machine_at_240([0; 6]);
    let seen = Arc::new(Mutex::new(Vec::new()));
    m.bus.board = Box::new(Panel(seen.clone()));
    m.bus.mmu[0] = 1 << 15;                                     // PSRAM page 0
    for at in [SRAM, PSRAM] { for i in 0..LEN / 2 + 8 { m.bus.write16(at + 2 * i, 0x8210).unwrap(); } }
    let picture: Vec<u8> = [0x10, 0x82].repeat(LEN as usize / 2);
    for (from, fed) in [(SRAM + 8, None), (PSRAM + 8, Some(8)), (PSRAM, Some(64))] {
        seen.lock().unwrap().clear();
        let flags: Vec<u32> = (0..16).map(|_| send(&mut m.bus, from)).collect();
        let sent = seen.lock().unwrap().clone();
        assert_eq!(sent.len(), 16);
        assert!(flags.iter().all(|f| f & (1 << 12) != 0), "TRANS_DONE");
        assert!(sent[..15].iter().all(|tx| *tx == picture) && flags[..15].iter().all(|f| f & 2 == 0));
        let Some(fed) = fed else { assert_eq!((&sent[15], flags[15] & 2), (&picture, 0)); continue };
        let mut want = picture[..fed].to_vec();
        want.extend([0; 3]);
        want.resize(LEN as usize, 0x10);
        assert_eq!((&sent[15], flags[15] & 2), (&want, 2), "from {from:#x}");
    }
}
