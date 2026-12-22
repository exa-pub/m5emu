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
//! does, and reports the command done (`CD`) only after the response timeout: the databook has
//! CMD_DONE follow an error interrupt (ESP-IDF 20a8c331, "Host datasheet states that CMD_DONE is
//! sent after an RTO"), and ESP-IDF before v5.0 waits for it as a second interrupt (`process_events`
//! breaks out after RTO; 67829713 made later versions accept both in one event): a CMD_DONE in the
//! same interrupt as RTO leaves that driver waiting a second for an event that never comes. A
//! chip without cards need not call `run` at all.
//!
//! Cards come two ways: put into a slot for good (`cards`, a co-processor's SDIO slave wired to
//! one), or sitting on board pins (`board_cards`), where the chip's bus says which slot's
//! signals reach those pins (`route`) before each command. The data bus is as wide as `CTYPE`
//! says; a card that drives another width, or whose extra lines are not wired, hands the host
//! data whose CRC does not check (`DCRC`).

use crate::{Device, WriteEffect};
use emu_core::ClockDomain;

/// Ticks of the clock the done bit of a timed-out command waits in (the Systimer domain, 16 MHz).
const TIME_BASE_HZ: u64 = 16_000_000;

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
    /// Whether a card is in the slot (a socket can be empty).
    fn present(&self) -> bool { true }
    /// The data lines the card drives, 1, 4 or 8, where the host should check them against its
    /// own width; 0 when the lines it would drive are not all wired to the host. `None`: not checked.
    fn data_width(&self) -> Option<u8> { None }
}
emu_snap::snap_dyn!(dyn SdCard, dyn SdCard + Send);

/// The pins a card sits on: CLK, CMD and DAT0..3, `NC` where a line is not wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct SdPins { pub clk: u8, pub cmd: u8, pub data: [u8; 4] }
/// A line of `SdPins` that is not wired.
pub const NC: u8 = u8::MAX;
impl SdPins {
    /// Whether DAT1..3 are wired, so that the card can use four data lines.
    pub fn four_lines(&self) -> bool { self.data[1..].iter().all(|&p| p != NC) }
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
pub const INT_DCRC: u32 = 1 << 7;
pub const INT_RTO: u32 = 1 << 8;
pub const INT_DRTO: u32 = 1 << 9;
/// auto command done: the CMD12 the host sent after a multi-block transfer
pub const INT_ACD: u32 = 1 << 14;
pub const INT_SDIO0: u32 = 1 << 16;
// IDSTS
const ID_TI: u32 = 1 << 0; const ID_RI: u32 = 1 << 1; const ID_FBE: u32 = 1 << 2; const ID_DU: u32 = 1 << 4;
const ID_NIS: u32 = 1 << 8; const ID_AIS: u32 = 1 << 9;
// CMD
const CMD_START: u32 = 1 << 31; const CMD_UPDATE_CLK: u32 = 1 << 21; const CMD_RESP_EXPECT: u32 = 1 << 6;
const CMD_RESP_LONG: u32 = 1 << 7; const CMD_DATA: u32 = 1 << 9; const CMD_WRITE: u32 = 1 << 10;
const CMD_AUTO_STOP: u32 = 1 << 12;
// CTRL
const CTRL_RESETS: u32 = 0b111; const CTRL_INT_ENABLE: u32 = 1 << 4;
// BMOD
const BMOD_SWR: u32 = 1 << 0; const BMOD_DE: u32 = 1 << 7;

/// A data transfer the IDMAC has not finished: it stopped at a descriptor the CPU did not hand
/// over yet (`DU`) and goes on at the next poll demand.
#[derive(emu_snap::Snap)]
struct Transfer {
    write: bool,
    /// BYTCNT: the bytes the command moves
    len: usize,
    /// bytes moved between memory and `buf`
    pos: usize,
    /// read: bytes taken from the card so far, the last piece in `buf` from `buf_pos` on;
    /// write: bytes not yet handed to the card
    buf: Vec<u8>,
    buf_pos: usize,
    fetched: usize,
    slot: usize,
    crc_ok: bool,
    auto_stop: bool,
}

/// The most data the host holds for a card at a time: a longer transfer reaches the card or
/// memory in pieces of this size (a multiple of the 512-byte block), so that a guest's BYTCNT
/// (up to 4 GiB) never becomes one allocation. Transfers up to it reach the card in one piece.
const PIECE: usize = 4 << 20;
/// The most descriptors the IDMAC goes through in one `run` (256 MiB in ESP-IDF's 4 KiB
/// buffers); it goes on at the next (the transfer stays pending, `pending`), so that no list
/// holds the emulator in one step.
const DESCRIPTORS_PER_RUN: usize = 1 << 16;
/// DES0 bits (`sdmmc_desc_t` in ESP-IDF's `soc/esp32/register/soc/sdmmc_struct.h`, 2ef4b3a9)
const DES0_DIC: u32 = 1 << 1; const DES0_LD: u32 = 1 << 2; const DES0_CH: u32 = 1 << 4; const DES0_ER: u32 = 1 << 5; const DES0_OWN: u32 = 1 << 31;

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
    /// cards on the board's pins, each answering in the slot `route` found for it
    pub board_cards: Vec<(SdPins, Box<dyn SdCard + Send>)>,
    routed: [Option<usize>; 2],
    /// each slot's card detect input (low: a card is in), where something drives it; else a
    /// card in the slot pulls it low
    pub card_detect_n: [Option<bool>; 2],
    /// each slot's write protect input, as the SoC routes it
    pub write_protect: [bool; 2],
    /// a command is waiting for its turn on the bus (`run`)
    pending: bool,
    /// a poll demand asks the IDMAC to look at its descriptors again
    resume: bool,
    transfer: Option<Transfer>,
    /// each slot's DAT1 as last sampled (low: the card interrupts)
    dat1_low: [bool; 2],
    /// ticks of `TIME_BASE_HZ` until a timed-out command reports CMD_DONE
    done_in: Option<u64>,
    debug: bool,
}

impl Default for Sdmmc { fn default() -> Self { Self::new() } }

impl Sdmmc {
    pub fn new() -> Self {
        let mut s = Sdmmc { regs: [0; 0x40], ext: [0; 0x40], rintsts: 0, idsts: 0, commands: 0, resp: [0; 4], cards: [None, None], board_cards: Vec::new(), routed: [None; 2], card_detect_n: [None; 2], write_protect: [false; 2], pending: false, resume: false, transfer: None, dat1_low: [false; 2], done_in: None, debug: false };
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

    /// No card answered a command that expects a response: RTO now, CMD_DONE once the response
    /// timeout (TMOUT bits 7:0, in card clocks) has run out. The card clock is taken to be the
    /// 400 kHz of card identification, when slots are probed (a guess: CLKDIV and the clock
    /// source are not followed).
    fn time_out(&mut self) {
        self.rintsts |= INT_RTO;
        let cycles = (self.r(TMOUT) & 0xff).max(1) as u64;
        self.done_in = Some(cycles * TIME_BASE_HZ / 400_000);
    }

    /// The card that answers in `slot`: one put there, else the board card routed to it.
    fn card(&mut self, slot: usize) -> Option<&mut (dyn SdCard + Send + 'static)> {
        if let Some(Some(c)) = self.cards.get_mut(slot) { return Some(c.as_mut()); }
        let i = (*self.routed.get(slot)?)?;
        Some(self.board_cards[i].1.as_mut())
    }
    fn present(&mut self, slot: usize) -> bool { self.card(slot).is_some_and(|c| c.present()) }

    /// Which slot each board card answers in: `slot_of` tells from the card's pins which slot's
    /// CLK and CMD reach them (the GPIO matrix, IO MUX), if one does. A slot that holds a card
    /// for good keeps it.
    pub fn route(&mut self, slot_of: impl Fn(&SdPins) -> Option<usize>) {
        self.routed = [None; 2];
        for (i, (pins, _)) in self.board_cards.iter().enumerate() {
            if let Some(s) = slot_of(pins).filter(|&s| s < 2) { if self.routed[s].is_none() { self.routed[s] = Some(i); } }
        }
    }

    /// The width of slot `slot`'s data bus as CTYPE sets it.
    fn host_width(&self, slot: usize) -> u8 {
        let ctype = self.r(CTYPE);
        if ctype & (1 << (16 + slot)) != 0 { 8 } else if ctype & (1 << slot) != 0 { 4 } else { 1 }
    }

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
            let resp = self.card(slot).filter(|c| c.present()).and_then(|c| c.command(index, arg));
            if self.debug { eprintln!("[sdmmc] slot {} CMD{} {:#010x} -> {:x?}", slot, index, arg, resp); }
            match resp {
                None if cmd & CMD_RESP_EXPECT != 0 || cmd & CMD_DATA != 0 => { self.time_out(); return; }
                None => { self.rintsts |= INT_CD; return; }
                Some(Response::Short(v)) => self.resp = [v, 0, 0, 0],
                Some(Response::Long(v)) => self.resp = if cmd & CMD_RESP_LONG != 0 { v } else { [v[0], 0, 0, 0] },
            }
            self.rintsts |= INT_CD;
            if cmd & CMD_DATA != 0 {
                let len = self.r(BYTCNT) as usize;
                let write = cmd & CMD_WRITE != 0;
                let width = self.host_width(slot);
                let crc_ok = self.card(slot).and_then(|c| c.data_width()).is_none_or(|w| w == width);
                let mut t = Transfer { write, len, pos: 0, buf: Vec::new(), buf_pos: 0, fetched: 0, slot, crc_ok, auto_stop: cmd & CMD_AUTO_STOP != 0 };
                // the card's data phase begins with the command: its first piece now
                if !write { self.fetch(&mut t); }
                self.transfer = Some(t);
                self.regs[(DSCADDR / 4) as usize] = self.r(DBADDR);
            }
        }
        self.resume = false;
        self.pump(mem);
    }

    /// The next piece of a read's data from the card (zeros without a card).
    fn fetch(&mut self, t: &mut Transfer) {
        let n = (t.len - t.fetched).min(PIECE);
        t.buf = self.card(t.slot).map_or_else(|| vec![0; n], |c| c.read_data(n));
        t.buf.resize(n, 0);
        t.buf_pos = 0;
        t.fetched += n;
    }
    /// Hand what a write has gathered to the card, when its CRC checks: data the card could
    /// not take or drive at the host's width does not.
    fn flush(&mut self, t: &mut Transfer) {
        let data = std::mem::take(&mut t.buf);
        if t.crc_ok && !data.is_empty() { if let Some(c) = self.card(t.slot) { c.write_data(&data); } }
    }

    /// Move data through the descriptors the CPU owns over to the IDMAC.
    fn pump(&mut self, mem: &mut dyn DmaMemory) {
        let Some(mut t) = self.transfer.take() else { return };
        if self.r(BMOD) & BMOD_DE == 0 { self.transfer = Some(t); return; }
        let mut addr = self.r(DSCADDR);
        let mut steps = 0;
        loop {
            if steps == DESCRIPTORS_PER_RUN {
                // go on at the next run
                self.regs[(DSCADDR / 4) as usize] = addr;
                self.transfer = Some(t);
                self.resume = true;
                return;
            }
            steps += 1;
            let mut d = [0u8; 16];
            if !mem.read(addr, &mut d) { self.idsts |= ID_FBE | ID_AIS; return; }
            let w = |i: usize| u32::from_le_bytes(d[4 * i..4 * i + 4].try_into().unwrap());
            let (des0, des1, buf1, next) = (w(0), w(1), w(2), w(3));
            if des0 & DES0_OWN == 0 {
                // not ours: suspend until a poll demand
                self.idsts |= ID_DU | ID_AIS;
                self.regs[(DSCADDR / 4) as usize] = addr;
                self.transfer = Some(t);
                return;
            }
            let size = ((des1 & 0x1fff) as usize).min(t.len - t.pos);
            let ok = if t.write {
                let mut buf = vec![0; size];
                let ok = mem.read(buf1, &mut buf);
                t.buf.extend_from_slice(&buf);
                if t.buf.len() >= PIECE {
                    let rest = t.buf.split_off(PIECE);
                    self.flush(&mut t);
                    t.buf = rest;
                }
                ok
            } else {
                let mut out = Vec::with_capacity(size);
                while out.len() < size {
                    if t.buf_pos == t.buf.len() { self.fetch(&mut t); }
                    let k = (size - out.len()).min(t.buf.len() - t.buf_pos);
                    out.extend_from_slice(&t.buf[t.buf_pos..t.buf_pos + k]);
                    t.buf_pos += k;
                }
                mem.write(buf1, &out)
            };
            if !ok { self.idsts |= ID_FBE | ID_AIS; return; }
            t.pos += size;
            // hand the descriptor back; a descriptor the IDMAC cannot write is a bus error
            // like one it cannot read (else it would find it its own again on the next lap)
            if !mem.write(addr, &(des0 & !DES0_OWN).to_le_bytes()) { self.idsts |= ID_FBE | ID_AIS; return; }
            self.regs[(BUFADDR / 4) as usize] = buf1.wrapping_add(size as u32);
            // each finished descriptor is an interrupt unless it says not to (DIC): that is when
            // ESP-IDF's driver hands over more of a transfer longer than its list (`sdmmc_isr`)
            if des0 & DES0_DIC == 0 { self.idsts |= (if t.write { ID_TI } else { ID_RI }) | ID_NIS; }
            let last = des0 & DES0_LD != 0 || t.pos >= t.len;
            // chained (CH) follows des3; a ring steps over the descriptor and the skip length,
            // and back to the list's base after the one marked end of ring (ER)
            addr = if des0 & DES0_CH != 0 { next }
                   else if des0 & DES0_ER != 0 { self.r(DBADDR) }
                   else { addr.wrapping_add(16 + 4 * ((self.r(BMOD) >> 2) & 0x1f)) };
            if last { break; }
        }
        self.regs[(DSCADDR / 4) as usize] = addr;
        if t.write {
            // a list that ended before BYTCNT: the rest of the piece goes to the card as zeros
            let piece_end = ((t.pos / PIECE + 1) * PIECE).min(t.len);
            t.buf.resize(t.buf.len() + (piece_end - t.pos), 0);
            self.flush(&mut t);
        }
        // the host ends a multi-block transfer with CMD12 itself; its answer goes to RESP1
        if t.auto_stop { if let Some(Response::Short(v)) = self.card(t.slot).and_then(|c| c.command(12, 0)) { self.resp[1] = v; } self.rintsts |= INT_ACD; }
        self.regs[(TCBCNT / 4) as usize] = t.len as u32;
        self.regs[(TBBCNT / 4) as usize] = t.len as u32;
        self.idsts |= (if t.write { ID_TI } else { ID_RI }) | ID_NIS;
        self.rintsts |= INT_DTO | if t.crc_ok { 0 } else { INT_DCRC };
        if self.debug { eprintln!("[sdmmc] {} {} bytes", if t.write { "wrote" } else { "read" }, t.len); }
    }

    /// STATUS: FIFO empty and below the TX watermark, DAT3 high when a card sits in slot 0, never
    /// busy (transfers complete at once).
    fn status(&mut self) -> u32 { 0b110 | (self.present(0) as u32) << 8 }
}

impl Device for Sdmmc {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            RESP0..=0x3c => self.resp[((off - RESP0) / 4) as usize],
            MINTSTS => self.mintsts(),
            RINTSTS => self.rintsts,
            STATUS => self.status(),
            // card present: the bit is low. The detect input as the SoC routes it, where it is
            // routed; ESP-IDF ties it to the constant zero without a detect switch, so an empty
            // slot shows a card there and its commands time out (`time_out`)
            CDETECT => (0..2).fold(0, |v, s| v | (self.card_detect_n[s].unwrap_or_else(|| !self.present(s)) as u32) << s),
            WRTPRT => (0..2).fold(0, |v, s| v | (self.write_protect[s] as u32) << s),
            VERID => 0x5432_270a,
            HCON => 0x0344_4cc3,
            IDSTS => self.idsts,
            0x800..=0x8fc => self.ext[((off - 0x800) / 4) as usize],
            _ if off < 0x100 => self.r(off),
            _ => { crate::mmio::unmodelled(); 0 }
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
                    else if !self.present(slot) {
                        self.regs[(CMD / 4) as usize] &= !CMD_START;
                        self.commands += 1;
                        if v & (CMD_RESP_EXPECT | CMD_DATA) != 0 { self.time_out(); } else { self.rintsts |= INT_CD; }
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
            _ => crate::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }

    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.debug = on; }
    fn clock(&self) -> Option<ClockDomain> { self.done_in.is_some().then_some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) {
        if let Some(left) = &mut self.done_in {
            *left = left.saturating_sub(ticks);
            if *left == 0 { self.done_in = None; self.rintsts |= INT_CD; }
        }
    }
    fn has_deadline(&self) -> bool { self.done_in.is_some() }
    fn next_deadline(&self) -> Option<u64> { self.done_in }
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

    /// Memory whose first `ro` bytes the DMA cannot write (a descriptor in flash, say).
    struct ReadOnlyLow(Ram, usize);
    impl DmaMemory for ReadOnlyLow {
        fn read(&mut self, a: u32, b: &mut [u8]) -> bool { self.0.read(a, b) }
        fn write(&mut self, a: u32, d: &[u8]) -> bool { (a as usize) >= self.1 && self.0.write(a, d) }
    }

    fn data_command(h: &mut Sdmmc, mem: &mut dyn DmaMemory, write: bool, bytes: u32) {
        h.write(RINTSTS, !0); h.write(IDSTS, !0);
        h.write(BMOD, BMOD_DE); h.write(DBADDR, 0x100); h.write(BYTCNT, bytes);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | CMD_DATA | if write { CMD_WRITE } else { 0 } | 1 << 16 | 53);
        h.run(mem);
    }

    /// BYTCNT is the guest's 32-bit word: a list that ends long before it costs no more than
    /// the list (the data is held a piece at a time).
    #[test]
    fn a_huge_byte_count_is_not_one_allocation() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x1000]);
        h.cards[1] = Some(Box::new(Echo(vec![9, 8, 7])));
        desc(&mut ram, 0x100, 0x400, 4, true, 0);
        data_command(&mut h, &mut ram, false, 0xffff_fff0);
        assert_eq!(&ram.0[0x400..0x404], &[9, 8, 7, 9]);
        assert_eq!(h.read(RINTSTS) & INT_DTO, INT_DTO);
        desc(&mut ram, 0x100, 0x400, 4, true, 0);
        data_command(&mut h, &mut ram, true, 0xffff_fff0);
        assert_eq!(h.read(IDSTS) & ID_TI, ID_TI);
        let Some(echo) = h.cards[1].as_mut() else { unreachable!() };
        assert_eq!(echo.read_data(4), [9, 8, 7, 9], "the card got its first 4 MiB piece: the data, then zeros");
    }

    /// A descriptor that cannot be handed back would be the IDMAC's again on the next lap of a
    /// list that loops: a fatal bus error, not a hang.
    #[test]
    fn a_descriptor_that_cannot_be_written_back_is_a_bus_error() {
        let mut h = Sdmmc::new();
        let mut mem = ReadOnlyLow(Ram(vec![0; 0x1000]), 0x200);
        h.cards[1] = Some(Box::new(Echo(vec![1])));
        desc(&mut mem.0, 0x100, 0x400, 0, false, 0x100);
        data_command(&mut h, &mut mem, false, 16);
        assert_eq!(h.read(IDSTS) & (ID_FBE | ID_AIS), ID_FBE | ID_AIS);
        assert!(!h.pending());
    }

    /// A ring (no CH) goes back to DBADDR after the descriptor marked end of ring.
    #[test]
    fn a_ring_wraps_at_end_of_ring() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x1000]);
        h.cards[1] = Some(Box::new(Echo(vec![5])));
        let ring = |ram: &mut Ram, at: u32, buf: u32, er: bool| {
            let des0 = DES0_OWN | if er { DES0_ER } else { 0 };
            for (i, w) in [des0, 2, buf, 0].iter().enumerate() { ram.0[at as usize + 4 * i..at as usize + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
        };
        ring(&mut ram, 0x100, 0x400, false);
        ring(&mut ram, 0x110, 0x402, true);
        data_command(&mut h, &mut ram, false, 6);
        assert_eq!(h.read(IDSTS) & ID_DU, ID_DU, "back at the base, which the CPU owns again");
        assert_eq!(h.read(DSCADDR), 0x100);
        ring(&mut ram, 0x100, 0x404, false);
        h.write(PLDMND, 1);
        h.run(&mut ram);
        assert_eq!(&ram.0[0x400..0x406], &[5; 6]);
        assert_eq!(h.read(RINTSTS) & INT_DTO, INT_DTO);
    }

    /// A long list takes several runs; the transfer stays pending in between.
    #[test]
    fn a_long_list_goes_on_at_the_next_run() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x130000]);
        h.cards[1] = Some(Box::new(Echo(vec![3])));
        let n = DESCRIPTORS_PER_RUN as u32 + 100;
        for i in 0..n { desc(&mut ram, 0x100 + 16 * i, 0x110000 + i, 1, i + 1 == n, 0x100 + 16 * (i + 1)); }
        data_command(&mut h, &mut ram, false, n);
        assert_eq!(h.read(RINTSTS) & INT_DTO, 0);
        assert!(h.pending());
        h.run(&mut ram);
        assert_eq!(h.read(RINTSTS) & INT_DTO, INT_DTO);
        assert!(ram.0[0x110000..0x110000 + n as usize].iter().all(|&b| b == 3));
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
        assert_eq!(h.read(RINTSTS) & (INT_RTO | INT_CD), INT_RTO, "the timeout first");
        assert_eq!(h.read(CMD) & CMD_START, 0, "command taken");
        assert!(h.irq());
        let t = h.next_deadline().unwrap();
        assert_eq!(t, 64 * 40, "64 card clocks at 400 kHz");
        h.tick(t - 1);
        assert_eq!(h.read(RINTSTS) & INT_CD, 0);
        h.tick(1);
        assert_eq!(h.read(RINTSTS) & (INT_RTO | INT_CD), INT_RTO | INT_CD, "then the command done");
        assert!(!h.has_deadline());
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
        assert_eq!(h.read(IDSTS) & (ID_RI | ID_NIS), ID_RI | ID_NIS, "the first one is done");
        assert_eq!(h.read(RINTSTS) & INT_DTO, 0);
        desc(&mut ram, 0x140, 0x504, 4, true, 0);
        h.write(PLDMND, 1);
        assert!(h.pending());
        h.run(&mut ram);
        assert_eq!(&ram.0[0x500..0x508], &[1, 2, 3, 4, 5, 6, 1, 2]);
        assert_eq!(h.read(RINTSTS) & INT_DTO, INT_DTO);
    }

    /// A board card that answers what `Echo` does and drives `width` data lines.
    #[derive(emu_snap::Snap)]
    struct Wide(Echo, u8);
    impl SdCard for Wide {
        fn command(&mut self, i: u8, a: u32) -> Option<Response> { self.0.command(i, a) }
        fn read_data(&mut self, len: usize) -> Vec<u8> { self.0.read_data(len) }
        fn write_data(&mut self, d: &[u8]) { self.0.write_data(d) }
        fn data_width(&self) -> Option<u8> { Some(self.1) }
    }

    #[test]
    fn a_board_card_answers_in_the_slot_routed_to_its_pins_at_the_width_it_drives() {
        let mut h = Sdmmc::new();
        let mut ram = Ram(vec![0; 0x1000]);
        let pins = SdPins { clk: 16, cmd: 15, data: [17, 18, 13, 14] };
        assert!(pins.four_lines());
        h.board_cards.push((pins, Box::new(Wide(Echo(vec![9; 4]), 4))));
        h.route(|_| None);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | 1 << 16 | 52);
        assert_eq!(h.read(RINTSTS) & INT_RTO, INT_RTO, "not routed: nobody answers");
        h.tick(u64::MAX);
        h.write(RINTSTS, !0);
        h.route(|p| (p.clk == 16).then_some(1));
        assert_eq!(h.read(CDETECT), 1, "slot 1 holds the card");
        desc(&mut ram, 0x100, 0x400, 4, true, 0);
        h.write(BMOD, BMOD_DE); h.write(DBADDR, 0x100); h.write(BYTCNT, 4);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | CMD_DATA | 1 << 16 | 53);
        h.run(&mut ram);
        assert_eq!(h.read(RINTSTS) & (INT_DTO | INT_DCRC), INT_DTO | INT_DCRC, "a 1-bit host and a 4-bit card");
        h.write(RINTSTS, !0);
        h.write(CTYPE, 1 << 1);
        desc(&mut ram, 0x100, 0x400, 4, true, 0);
        h.write(DBADDR, 0x100);
        h.write(CMD, CMD_START | CMD_RESP_EXPECT | CMD_DATA | 1 << 16 | 53);
        h.run(&mut ram);
        assert_eq!(h.read(RINTSTS) & (INT_DTO | INT_DCRC), INT_DTO);
        assert_eq!(&ram.0[0x400..0x404], &[9; 4]);
        // the detect input, where something drives it, is what CDETECT shows
        h.card_detect_n = [Some(false), Some(true)];
        assert_eq!(h.read(CDETECT), 2);
    }
}

