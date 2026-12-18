//! The SD/MMC host controller (Synopsys DesignWare Mobile Storage Host, "SDHOST"), as on the ESP32,
//! ESP32-S3 and ESP32-P4: two card slots, commands with their responses, and data moved by the
//! internal DMA controller (IDMAC) through chained descriptors.
//!
//! Sources: the registers and reset values of `soc/esp32p4/register/hw_ver3/soc/sdmmc_reg.h` and
//! `sdmmc_struct.h` (ESP-IDF 2ef4b3a9), the ESP32-P4 TRM chapter "SD/MMC Host Controller", and
//! how ESP-IDF's `esp_driver_sdmmc` drives it (`sd_host_sdmmc.c`, `sd_trans_sdmmc.c`).
//!
//! A command completes at once: the card answers when the start bit is written, and its data
//! moves through the descriptors in the same step (the bus clock and the card's latency are not
//! modelled). A slot without a card times out (`RTO`) at once, as a host with no card behind it
//! does; a chip without cards (the ESP32-S3's) need not call `run` at all.

use crate::{Device, WriteEffect};

/// The answer to a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Response {
    /// 48-bit response: the 32 bits between the index and the CRC
    Short(u32),
    /// 136-bit response: bits 127:0 as four words, least significant first (`RESP0` = bits 31:0)
    Long([u32; 4]),
}

/// A card in a slot, as the host sees it on CMD and DAT.
pub trait SdCard: emu_snap::Snap {
    /// Command `index` with `arg`; `None` when the card does not answer.
    fn command(&mut self, index: u8, arg: u32) -> Option<Response>;
    /// The data phase of the last command, card to host: `len` bytes.
    fn read_data(&mut self, len: usize) -> Vec<u8>;
    /// The data phase of the last command, host to card.
    fn write_data(&mut self, data: &[u8]);
    /// The card signals an SDIO interrupt on DAT1.
    fn irq(&self) -> bool { false }
}

/// Memory the IDMAC reaches.
pub trait DmaMemory {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool;
    fn write(&mut self, addr: u32, data: &[u8]) -> bool;
}

// register offsets
const CTRL: u32 = 0x00; const CLKDIV: u32 = 0x08; const CLKSRC: u32 = 0x0c; const CLKENA: u32 = 0x10;
const TMOUT: u32 = 0x14; const CTYPE: u32 = 0x18; const BLKSIZ: u32 = 0x1c; const BYTCNT: u32 = 0x20;
const INTMASK: u32 = 0x24; const CMDARG: u32 = 0x28; const CMD: u32 = 0x2c; const RESP0: u32 = 0x30;
const MINTSTS: u32 = 0x40; const RINTSTS: u32 = 0x44; const STATUS: u32 = 0x48; const FIFOTH: u32 = 0x4c;
const CDETECT: u32 = 0x50; const WRTPRT: u32 = 0x54; const TCBCNT: u32 = 0x5c; const TBBCNT: u32 = 0x60;
const VERID: u32 = 0x6c; const HCON: u32 = 0x70; const RST_N: u32 = 0x78; const BMOD: u32 = 0x80;
const PLDMND: u32 = 0x84; const DBADDR: u32 = 0x88; const IDSTS: u32 = 0x8c; const IDINTEN: u32 = 0x90;
const DSCADDR: u32 = 0x94; const BUFADDR: u32 = 0x98;

// RINTSTS
pub const INT_CD: u32 = 1 << 2;
pub const INT_DTO: u32 = 1 << 3;
pub const INT_RTO: u32 = 1 << 8;
pub const INT_DRTO: u32 = 1 << 9;
pub const INT_SDIO0: u32 = 1 << 16;
// IDSTS
const ID_TI: u32 = 1 << 0; const ID_RI: u32 = 1 << 1; const ID_FBE: u32 = 1 << 2; const ID_DU: u32 = 1 << 4;
const ID_NIS: u32 = 1 << 8; const ID_AIS: u32 = 1 << 9;
// CMD
const CMD_START: u32 = 1 << 31; const CMD_UPDATE_CLK: u32 = 1 << 21; const CMD_RESP_EXPECT: u32 = 1 << 6;
const CMD_RESP_LONG: u32 = 1 << 7; const CMD_DATA: u32 = 1 << 9; const CMD_WRITE: u32 = 1 << 10;
// CTRL
const CTRL_RESETS: u32 = 0b111; const CTRL_INT_ENABLE: u32 = 1 << 4;
// BMOD
const BMOD_SWR: u32 = 1 << 0; const BMOD_DE: u32 = 1 << 7;

/// A data transfer the IDMAC has not finished: it stopped at a descriptor the CPU did not hand
/// over yet (`DU`) and goes on at the next poll demand.
#[derive(emu_snap::Snap)]
struct Transfer { write: bool, data: Vec<u8>, pos: usize, slot: usize }

#[derive(emu_snap::Snap)]
pub struct Sdmmc {
    regs: [u32; 0x40],
    /// the CLK_EDGE_SEL and other registers past the DesignWare block (0x800..)
    ext: [u32; 0x40],
    rintsts: u32,
    idsts: u32,
    commands: u64,
    resp: [u32; 4],
    pub cards: [Option<Box<dyn SdCard + Send>>; 2],
    /// a command is waiting for its turn on the bus (`run`)
    pending: bool,
    /// a poll demand asks the IDMAC to look at its descriptors again
    resume: bool,
    transfer: Option<Transfer>,
    /// each slot's DAT1 as last sampled (low: the card interrupts)
    dat1_low: [bool; 2],
    debug: bool,
}

impl Default for Sdmmc { fn default() -> Self { Self::new() } }

impl Sdmmc {
    pub fn new() -> Self {
        let mut s = Sdmmc { regs: [0; 0x40], ext: [0; 0x40], rintsts: 0, idsts: 0, commands: 0, resp: [0; 4], cards: [None, None], pending: false, resume: false, transfer: None, dat1_low: [false; 2], debug: false };
        s.reset_regs();
        s
    }

    fn reset_regs(&mut self) {
        self.regs = [0; 0x40];
        // reset values of sdmmc_reg.h
        self.regs[(TMOUT / 4) as usize] = 0xffff_ff40;
        self.regs[(BLKSIZ / 4) as usize] = 0x200;
        self.regs[(BYTCNT / 4) as usize] = 0x200;
        self.regs[(CMD / 4) as usize] = 0x2000_0000;
        self.regs[(RST_N / 4) as usize] = 1;
        self.ext[0] = 0x0082_0200;
        self.rintsts = 0; self.idsts = 0; self.resp = [0; 4];
    }

    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }

    /// Commands the firmware sent (clock updates aside).
    pub fn commands(&self) -> u64 { self.commands }

    /// Whether a command waits for `run`.
    pub fn pending(&self) -> bool { self.pending || self.resume }

    /// The interrupt line: `MINTSTS` or an enabled IDMAC status.
    pub fn irq(&self) -> bool { self.mintsts() != 0 || self.idsts & self.r(IDINTEN) & 0x337 != 0 }

    fn mintsts(&self) -> u32 { if self.r(CTRL) & CTRL_INT_ENABLE != 0 { self.rintsts & self.r(INTMASK) } else { 0 } }

    /// Sample the cards' SDIO interrupt lines. The status bit is set on the falling edge of DAT1
    /// only, not while the card holds it low (ESP-IDF `sdmmc_host_io_int_wait`: "SDIO interrupts
    /// are negedge sensitive ones"), which is why the driver reads the pad before it waits.
    pub fn poll_cards(&mut self) -> bool {
        let before = self.rintsts;
        for (i, c) in self.cards.iter().enumerate() {
            let low = c.as_ref().is_some_and(|c| c.irq());
            if low && !self.dat1_low[i] { self.rintsts |= INT_SDIO0 << i; }
            self.dat1_low[i] = low;
        }
        self.rintsts != before
    }

    /// The interrupt line of the card in `slot`, if there is a card.
    pub fn card_irq(&self, slot: usize) -> Option<bool> { self.cards.get(slot)?.as_ref().map(|c| c.irq()) }

    /// Execute the command written last, with its data through the IDMAC.
    pub fn run(&mut self, mem: &mut dyn DmaMemory) {
        if std::mem::take(&mut self.pending) {
            let cmd = self.r(CMD);
            self.regs[(CMD / 4) as usize] &= !CMD_START;
            if cmd & CMD_UPDATE_CLK != 0 { return; }
            self.commands += 1;
            let slot = ((cmd >> 16) & 0x1f) as usize;
            let index = (cmd & 0x3f) as u8;
            let arg = self.r(CMDARG);
            let card = self.cards.get_mut(slot).and_then(|c| c.as_mut());
            let resp = card.and_then(|c| c.command(index, arg));
            if self.debug { eprintln!("[sdmmc] slot {} CMD{} {:#010x} -> {:x?}", slot, index, arg, resp); }
            match resp {
                None if cmd & CMD_RESP_EXPECT != 0 || cmd & CMD_DATA != 0 => { self.rintsts |= INT_RTO | INT_CD; return; }
                None => { self.rintsts |= INT_CD; return; }
                Some(Response::Short(v)) => self.resp = [v, 0, 0, 0],
                Some(Response::Long(v)) => self.resp = if cmd & CMD_RESP_LONG != 0 { v } else { [v[0], 0, 0, 0] },
            }
            self.rintsts |= INT_CD;
            if cmd & CMD_DATA != 0 {
                let len = self.r(BYTCNT) as usize;
                let write = cmd & CMD_WRITE != 0;
                let data = if write { vec![0; len] } else { self.cards[slot].as_mut().map_or_else(|| vec![0; len], |c| c.read_data(len)) };
                self.transfer = Some(Transfer { write, data, pos: 0, slot });
                self.regs[(DSCADDR / 4) as usize] = self.r(DBADDR);
            }
        }
        self.resume = false;
        self.pump(mem);
    }

    /// Move data through the descriptors the CPU owns over to the IDMAC.
    fn pump(&mut self, mem: &mut dyn DmaMemory) {
        let Some(mut t) = self.transfer.take() else { return };
        if self.r(BMOD) & BMOD_DE == 0 { self.transfer = Some(t); return; }
        let mut addr = self.r(DSCADDR);
        loop {
            let mut d = [0u8; 16];
            if !mem.read(addr, &mut d) { self.idsts |= ID_FBE | ID_AIS; return; }
            let w = |i: usize| u32::from_le_bytes(d[4 * i..4 * i + 4].try_into().unwrap());
            let (des0, des1, buf1, next) = (w(0), w(1), w(2), w(3));
            if des0 & (1 << 31) == 0 {
                // not ours: suspend until a poll demand
                self.idsts |= ID_DU | ID_AIS;
                self.regs[(DSCADDR / 4) as usize] = addr;
                self.transfer = Some(t);
                return;
            }
            let size = ((des1 & 0x1fff) as usize).min(t.data.len() - t.pos);
            let ok = if t.write {
                let mut buf = vec![0; size];
                let ok = mem.read(buf1, &mut buf);
                t.data[t.pos..t.pos + size].copy_from_slice(&buf);
                ok
            } else { mem.write(buf1, &t.data[t.pos..t.pos + size]) };
            if !ok { self.idsts |= ID_FBE | ID_AIS; return; }
            t.pos += size;
            // hand the descriptor back
            let back = (des0 & !(1 << 31)).to_le_bytes();
            mem.write(addr, &back);
            self.regs[(BUFADDR / 4) as usize] = buf1.wrapping_add(size as u32);
            let last = des0 & (1 << 2) != 0 || t.pos >= t.data.len();
            // chained (bit 4) follows des3; a ring steps over the descriptor and the skip length
            addr = if des0 & (1 << 4) != 0 { next } else { addr + 16 + 4 * ((self.r(BMOD) >> 2) & 0x1f) };
            if last { break; }
        }
        self.regs[(DSCADDR / 4) as usize] = addr;
        if t.write { if let Some(c) = self.cards[t.slot].as_mut() { c.write_data(&t.data); } }
        self.regs[(TCBCNT / 4) as usize] = t.data.len() as u32;
        self.regs[(TBBCNT / 4) as usize] = t.data.len() as u32;
        self.idsts |= (if t.write { ID_TI } else { ID_RI }) | ID_NIS;
        self.rintsts |= INT_DTO;
        if self.debug { eprintln!("[sdmmc] {} {} bytes", if t.write { "wrote" } else { "read" }, t.data.len()); }
    }

    /// STATUS: FIFO empty and below the TX watermark, DAT3 high when a card sits in slot 0, never
    /// busy (transfers complete at once).
    fn status(&self) -> u32 { 0b110 | (self.cards[0].is_some() as u32) << 8 }
}

impl Device for Sdmmc {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            RESP0..=0x3c => self.resp[((off - RESP0) / 4) as usize],
            MINTSTS => self.mintsts(),
            RINTSTS => self.rintsts,
            STATUS => self.status(),
            // card present: the bit is low
            CDETECT => !(self.cards[0].is_some() as u32 | (self.cards[1].is_some() as u32) << 1) & 3,
            WRTPRT => 0,
            VERID => 0x5432_270a,
            HCON => 0x0344_4cc3,
            IDSTS => self.idsts,
            0x800..=0x8fc => self.ext[((off - 0x800) / 4) as usize],
            _ if off < 0x100 => self.r(off),
            _ => 0,
        }
    }

    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            CTRL => {
                // the reset bits clear themselves when done, which here is at once
                if v & 1 != 0 { self.rintsts = 0; self.transfer = None; }
                if v & 4 != 0 { self.transfer = None; }
                self.regs[0] = v & !CTRL_RESETS;
            }
            RINTSTS => self.rintsts &= !v,
            IDSTS => self.idsts &= !(v & 0x3ff),
            CMD => {
                self.regs[(CMD / 4) as usize] = v;
                if v & CMD_START != 0 {
                    // a clock update or a command to an empty slot needs no bus: done now, so a
                    // chip that never calls `run` still sees its commands taken
                    let slot = ((v >> 16) & 0x1f) as usize;
                    if v & CMD_UPDATE_CLK != 0 { self.regs[(CMD / 4) as usize] &= !CMD_START; }
                    else if self.cards.get(slot).is_none_or(|c| c.is_none()) {
                        self.regs[(CMD / 4) as usize] &= !CMD_START;
                        self.commands += 1;
                        self.rintsts |= INT_CD | if v & (CMD_RESP_EXPECT | CMD_DATA) != 0 { INT_RTO } else { 0 };
                    } else { self.pending = true; }
                }
            }
            BMOD => {
                if v & BMOD_SWR != 0 { self.idsts = 0; self.transfer = None; }
                self.regs[(BMOD / 4) as usize] = v & !BMOD_SWR;
            }
            // a poll demand resumes a suspended IDMAC
            PLDMND => { if self.transfer.is_some() { self.resume = true; } }
            DBADDR => { self.regs[(DBADDR / 4) as usize] = v; self.regs[(DSCADDR / 4) as usize] = v; }
            CLKDIV | CLKSRC | CLKENA | TMOUT | CTYPE | BLKSIZ | BYTCNT | INTMASK | CMDARG | FIFOTH | RST_N | IDINTEN | 0x64 | 0x68 | 0x74 | 0x100..=0x1fc => {
                if off < 0x100 { self.regs[(off / 4) as usize] = v; }
            }
            0x800..=0x8fc => self.ext[((off - 0x800) / 4) as usize] = v,
            _ => {}
        }
        WriteEffect::NONE
    }

    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ram(Vec<u8>);
    impl DmaMemory for Ram {
        fn read(&mut self, a: u32, b: &mut [u8]) -> bool { let a = a as usize; if a + b.len() > self.0.len() { return false; } b.copy_from_slice(&self.0[a..a + b.len()]); true }
        fn write(&mut self, a: u32, d: &[u8]) -> bool { let a = a as usize; if a + d.len() > self.0.len() { return false; } self.0[a..a + d.len()].copy_from_slice(d); true }
    }
    /// An SDIO function that echoes: CMD53 reads return what the last write sent.
    #[derive(emu_snap::Snap)]
    struct Echo(Vec<u8>);
    impl SdCard for Echo {
        fn command(&mut self, index: u8, arg: u32) -> Option<Response> { (index != 8).then_some(Response::Short(arg ^ 0xffff)) }
        fn read_data(&mut self, len: usize) -> Vec<u8> { self.0.iter().cycle().take(len).copied().collect() }
        fn write_data(&mut self, d: &[u8]) { self.0 = d.to_vec(); }
    }

    fn desc(ram: &mut Ram, at: u32, buf: u32, len: u32, last: bool, next: u32) {
        let des0 = (1u32 << 31) | (1 << 4) | if last { 1 << 2 } else { 0 };
        for (i, w) in [des0, len, buf, next].iter().enumerate() { ram.0[at as usize + 4 * i..at as usize + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
    }

    /// A card whose interrupt line the test drives.
    #[derive(emu_snap::Snap)]
    struct Irq(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl SdCard for Irq {
        fn command(&mut self, _: u8, _: u32) -> Option<Response> { None }
        fn read_data(&mut self, len: usize) -> Vec<u8> { vec![0; len] }
        fn write_data(&mut self, _: &[u8]) {}
        fn irq(&self) -> bool { self.0.load(std::sync::atomic::Ordering::Relaxed) }
    }

    #[test]
    fn the_sdio_interrupt_is_taken_on_the_falling_edge_of_dat1() {
        use std::sync::atomic::Ordering::Relaxed;
        let line = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut h = Sdmmc::new();
        h.cards[1] = Some(Box::new(Irq(line.clone())));
        assert!(!h.poll_cards());
        line.store(true, Relaxed);
        assert!(h.poll_cards());
        assert_eq!(h.read(RINTSTS) & (INT_SDIO0 << 1), INT_SDIO0 << 1);
        assert_eq!(h.card_irq(1), Some(true));
        h.write(RINTSTS, INT_SDIO0 << 1);
        assert!(!h.poll_cards(), "held low: no new status");
        line.store(false, Relaxed);
        h.poll_cards();
        line.store(true, Relaxed);
        assert!(h.poll_cards(), "a new falling edge");
        assert_eq!(h.card_irq(0), None);
    }

    #[test]
    fn an_empty_slot_times_out_and_a_card_answers() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x1000]);
        h.write(INTMASK, 0xffff); h.write(CTRL, CTRL_INT_ENABLE);
        h.write(CMDARG, 0x1234); h.write(CMD, CMD_START | CMD_RESP_EXPECT | 5);
        h.run(&mut ram);
        assert_eq!(h.read(RINTSTS) & (INT_RTO | INT_CD), INT_RTO | INT_CD);
        assert_eq!(h.read(CMD) & CMD_START, 0, "command taken");
        assert!(h.irq());
        h.write(RINTSTS, 0xffff_ffff);
        h.cards[1] = Some(Box::new(Echo(vec![])));
        assert_eq!(h.read(CDETECT), 1, "slot 1 occupied (low), slot 0 empty");
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | 1 << 16 | 52);
        h.run(&mut ram);
        assert_eq!((h.read(RINTSTS), h.read(RESP0)), (INT_CD, 0x1234 ^ 0xffff));
    }

    #[test]
    fn data_moves_through_chained_descriptors_and_waits_for_the_cpu() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x1000]);
        h.cards[1] = Some(Box::new(Echo(vec![])));
        for i in 0..6 { ram.0[0x400 + i] = i as u8 + 1; }
        desc(&mut ram, 0x100, 0x400, 4, false, 0x140);
        desc(&mut ram, 0x140, 0x404, 2, true, 0);
        h.write(BMOD, BMOD_DE); h.write(DBADDR, 0x100); h.write(BYTCNT, 6);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | CMD_DATA | CMD_WRITE | 1 << 16 | 53);
        h.run(&mut ram);
        assert_eq!(h.read(IDSTS) & (ID_TI | ID_NIS), ID_TI | ID_NIS);
        assert_eq!(h.read(RINTSTS) & (INT_DTO | INT_CD), INT_DTO | INT_CD);
        assert_eq!(ram.0[0x103] & 0x80, 0, "descriptor handed back");
        // read 8 bytes into one descriptor of 4, then a second one the CPU hands over later
        h.write(RINTSTS, !0); h.write(IDSTS, !0);
        desc(&mut ram, 0x100, 0x500, 4, false, 0x140);
        ram.0[0x143] = 0; // second descriptor still the CPU's
        h.write(DBADDR, 0x100); h.write(BYTCNT, 8);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | CMD_DATA | 1 << 16 | 53);
        h.run(&mut ram);
        assert_eq!(h.read(IDSTS) & ID_DU, ID_DU, "suspended at the CPU's descriptor");
        assert_eq!(h.read(RINTSTS) & INT_DTO, 0);
        desc(&mut ram, 0x140, 0x504, 4, true, 0);
        h.write(PLDMND, 1);
        assert!(h.pending());
        h.run(&mut ram);
        assert_eq!(&ram.0[0x500..0x508], &[1, 2, 3, 4, 5, 6, 1, 2]);
        assert_eq!(h.read(RINTSTS) & INT_DTO, INT_DTO);
    }
}
