//! Espressif's SDIO slave (HINF + SLC + SLCHOST, as on the ESP32, ESP32-C6 and ESP32-C5) and the
//! card an SD host sees when it is wired to one: the two ends of one SDIO bus between two chips.
//!
//! Sources: the C6 registers (`soc/esp32c6/register/soc/sdio_slc_reg.h`, `sdio_slc_host_struct.h`,
//! `sdio_hinf_reg.h`, ESP-IDF 2ef4b3a9), the slave driver that uses them (`hal/sdio_slave_ll.h`,
//! `sdio_slave_hal.c`), and the host side of the protocol as ESP-Hosted speaks it
//! (`port/os/include/eh_host_port_sdio_reg.h`, `eh_host_bus_sdio.c`, esp-hosted-mcu 2e3f6c8b =
//! v3.0.10): function-1 registers are the SLCHOST registers at their offsets, data moves with CMD53
//! to addresses that end at 0x1F800, the slave counts receive buffers in TOKEN1 and bytes to
//! send in PKT_LEN, and interrupts go both ways through SLCINTVEC_TOHOST and CONF_W7.
//!
//! The slave's DMA (SLC0) moves data at once: a started send link is read into the bus FIFO and
//! raises RX_DONE; the host's reads drain it and raise RX_EOF when they reach a descriptor with
//! EOF; a packet the host writes fills the loaded receive descriptors and raises TX_DONE and
//! TX_SUC_EOF. The card's function 0 (CCCR, FBR) answers as an SDIO 2.0 card with two functions,
//! high speed and 4-bit support, in the bus states of the SDIO Simplified Specification 2.00
//! (<https://archive.org/download/manualsonline-id-db7ae2b7-cafc-4490-a31c-2c66dd2be587/db7ae2b7-cafc-4490-a31c-2c66dd2be587.pdf>,
//! figure 6-2 and sections 3.1.2, 4.4): a card that was reset takes nothing but CMD5, so the
//! registers and data of a host that does not know about the reset time out. Guesses: the CCCR
//! values beyond what drivers check, that RX_NEW_PACKET rises once a send link has started and its
//! length is written, whichever comes last (the driver starts the link first, and a host that came
//! between would find no length), and that a function-0 CIS
//! read returns an empty tuple chain.

use crate::sdmmc::{DmaMemory, Response, SdCard};
use crate::{Device, WriteEffect};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Where function-1 data transfers end (`ESP_SLAVE_CMD53_END_ADDR`): a transfer of `n` bytes
/// starts at 0x1F800 - n, and one that reaches it ends the packet.
pub const CMD53_END: u32 = 0x1F800;

// SLCHOST offsets (host_dev_t)
const H_TOKEN_RDATA: u32 = 0x44; const H_INT_RAW: u32 = 0x50; const H_INT_ST: u32 = 0x58; const H_PKT_LEN: u32 = 0x60;
const H_CONF_W7: u32 = 0x8c; const H_INT_CLR: u32 = 0xd4; const H_FUNC1_INT_ENA: u32 = 0xdc;
/// SLC0HOST interrupt: the slave has a new packet for the host
pub const HOST_RX_NEW_PACKET: u32 = 1 << 23;

// SLC offsets (slc_dev_t)
const S_CONF0: u32 = 0x00; const S_INT_RAW: u32 = 0x04; const S_INT_ST: u32 = 0x08; const S_INT_ENA: u32 = 0x0c;
const S_INT_CLR: u32 = 0x10; const S_RX_LINK: u32 = 0x3c; const S_RX_LINK_ADDR: u32 = 0x40; const S_TX_LINK: u32 = 0x44;
const S_TX_LINK_ADDR: u32 = 0x48; const S_INTVEC_TOHOST: u32 = 0x5c; const S_TOKEN1: u32 = 0x64; const S_LEN_CONF: u32 = 0xf4;
const S_TX_EOF_DES_ADDR: u32 = 0x8c;
// SLC0 interrupt bits
const TX_DONE: u32 = 1 << 14; const TX_SUC_EOF: u32 = 1 << 15; const RX_DONE: u32 = 1 << 16; const RX_EOF: u32 = 1 << 17;
const LINK_STOP: u32 = 1 << 28; const LINK_START: u32 = 1 << 29; const LINK_RESTART: u32 = 1 << 30;

/// The card's bus state (`BusState::accepts`): what it answers follows from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
enum BusState {
    /// after a reset: nothing but CMD5
    #[default]
    Reset,
    /// after CMD5 ("Initialization State")
    Initialization,
    /// it has an address, and is not selected
    Standby,
    /// selected
    Command,
}

impl BusState {
    fn accepts(self, index: u8) -> bool {
        match self {
            BusState::Reset => index == 5,
            BusState::Initialization => matches!(index, 3 | 5),
            BusState::Standby => matches!(index, 3 | 7),
            BusState::Command => matches!(index, 7 | 52 | 53),
        }
    }
}

/// What both chips see of the bus between them.
#[derive(Default, emu_snap::Snap)]
pub struct Bus {
    /// SLCHOST registers as the slave set them (conf_w*, interrupt enables)
    host_regs: Vec<u32>,
    token1: u32,
    pkt_len: u32,
    host_int_raw: u32,
    /// CONF_W7 writes from the host: the slave's SLC0 interrupt bits 0..7
    frhost: u32,
    ioready: bool,
    /// function 0: CCCR and FBR bytes the host wrote
    cccr: Vec<u8>,
    rca: u16,
    state: BusState,
    /// packets from the host, whole
    to_slave: VecDeque<Vec<u8>>,
    partial: Vec<u8>,
    /// bytes the slave's send link loaded, not yet read by the host
    to_host: VecDeque<u8>,
    /// the host read this many bytes since the send link was last reset
    host_read: u64,
    /// the chip with the slave is in reset (enable low): the card does not answer
    pub in_reset: bool,
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

/// Both ends hold this.
pub type Link = Arc<Mutex<Bus>>;

pub fn link() -> Link {
    let mut b = Bus { host_regs: vec![0; 0x80], cccr: vec![0; 0x200], ..Default::default() };
    b.reset_function0();
    Arc::new(Mutex::new(b))
}

impl Bus {
    /// The chip with the slave was reset: the card starts over as at power-on (the host must
    /// initialise it again), on the same lines to the host.
    pub fn reset_card(&mut self) {
        let in_reset = self.in_reset;
        *self = Bus { host_regs: vec![0; 0x80], cccr: vec![0; 0x200], ..Default::default() };
        self.reset_function0();
        self.in_reset = in_reset;
    }
    fn reset_function0(&mut self) {
        self.cccr.iter_mut().for_each(|b| *b = 0);
        self.cccr[0x00] = 0x32;   // SDIO spec 2.00 (bits 7:4 = 3), CCCR format 2.00 (bits 3:0 = 2)
        self.cccr[0x01] = 0x02;   // SD physical spec 2.00
        self.cccr[0x08] = 0x13;   // card capability: SDC (direct commands), SMB, S4MI
        self.cccr[0x13] = 0x01;   // SHS: high speed supported
        self.cccr[0x100] = 0x00;  // function 1: no standard interface
        self.rca = 0;
        self.state = BusState::Reset;
    }
    /// The host's view of function 1's register at `off`, a word.
    fn host_reg(&self, off: u32) -> u32 {
        match off & !3 {
            H_TOKEN_RDATA => (self.token1 & 0xfff) << 16,
            H_INT_RAW => self.host_int_raw,
            H_INT_ST => self.host_int_raw & self.host_regs[(H_FUNC1_INT_ENA / 4) as usize],
            H_PKT_LEN => self.pkt_len & 0xfffff,
            o if (o as usize / 4) < self.host_regs.len() => self.host_regs[(o / 4) as usize],
            _ => 0,
        }
    }
    fn host_reg_write_byte(&mut self, addr: u32, v: u8) {
        let (w, sh) = (addr & !3, (addr & 3) * 8);
        let word = (v as u32) << sh;
        match w {
            H_CONF_W7 if sh == 0 => self.frhost |= v as u32,
            H_INT_CLR => self.host_int_raw &= !word,
            o if (o as usize / 4) < self.host_regs.len() => { let r = &mut self.host_regs[(o / 4) as usize]; *r = (*r & !(0xff << sh)) | word; }
            _ => {}
        }
    }
    /// Whether the card holds its interrupt line (DAT1) low: function 1 has an enabled interrupt
    /// and the host enabled it in the CCCR (IENM and IEN1).
    pub fn irq(&self) -> bool {
        !self.in_reset && self.cccr[0x04] & 0b11 == 0b11 && self.host_reg(H_INT_ST) != 0
    }
}

// ---------------------------------------------------------------- the host's card

/// The slave as an SD host sees it in its slot.
#[derive(emu_snap::Snap)]
pub struct HostCard { link: Link, data: Option<(bool, u8, u32, u32)>, debug: bool }

impl HostCard {
    pub fn new(link: Link) -> Self { HostCard { link, data: None, debug: std::env::var("ESP_EMU_DEBUG").is_ok_and(|v| v.contains("sdio")) } }
}

/// R5 flags: the card is in the transfer state (bits 13:12 = 2) once selected.
const R5_TRN: u32 = 0x2000;

impl SdCard for HostCard {
    fn command(&mut self, index: u8, arg: u32) -> Option<Response> {
        let mut b = self.link.lock().unwrap();
        if b.in_reset { return None; }
        // CMD0 does not reset an I/O card (section 4.4), and it answers none of it
        if !b.state.accepts(index) { return None; }
        let r = match index {
            // IO_SEND_OP_COND: ready, two functions, no memory, 2.7-3.6 V
            5 => { b.state = BusState::Initialization; Response::Short(0x8000_0000 | 2 << 28 | 0x00ff_8000) }
            3 => { b.rca = 1; b.state = BusState::Standby; Response::Short((b.rca as u32) << 16) }
            // another card's address deselects this one, which then does not answer
            7 if arg >> 16 != b.rca as u32 => { b.state = BusState::Standby; return None; }
            7 => { b.state = BusState::Command; Response::Short(0) }
            52 => {
                let (write, func, raw, addr, val) = (arg >> 31 != 0, (arg >> 28) & 7, arg >> 27 & 1 != 0, (arg >> 9) & 0x1ffff, arg as u8);
                let read = |b: &Bus| -> u8 {
                    match func {
                        0 => match addr {
                            // IO ready follows the slave's HINF IOREADY1 and the host's enable
                            0x03 => if b.ioready { b.cccr[0x02] & 0b10 } else { 0 },
                            // interrupt pending: function 1
                            0x05 => (b.irq() as u8) << 1,
                            a if (a as usize) < b.cccr.len() => b.cccr[a as usize],
                            _ => 0xff,
                        },
                        1 => (b.host_reg(addr & 0x3ff) >> ((addr & 3) * 8)) as u8,
                        _ => 0,
                    }
                };
                if write {
                    match func {
                        0 if (addr as usize) < b.cccr.len() => b.cccr[addr as usize] = val,
                        1 => b.host_reg_write_byte(addr & 0x3ff, val),
                        _ => {}
                    }
                }
                let out = if !write || raw { read(&b) } else { 0 };
                // RES: the I/O card starts over
                if write && func == 0 && addr == 0x06 && val & 0x08 != 0 { b.reset_function0(); }
                if self.debug { eprintln!("[sdio] CMD52 {} f{} {:#x} {:#04x} -> {:#04x}", if write { "W" } else { "R" }, func, addr, val, out); }
                Response::Short(R5_TRN | out as u32)
            }
            53 => {
                let (write, func, block, addr, count) = (arg >> 31 != 0, ((arg >> 28) & 7) as u8, arg >> 27 & 1 != 0, (arg >> 9) & 0x1ffff, arg & 0x1ff);
                let bs = if func == 0 { b.cccr[0x10] as u32 | (b.cccr[0x11] as u32) << 8 } else { let f = 0x100 * func as usize; b.cccr[f + 0x10] as u32 | (b.cccr[f + 0x11] as u32) << 8 };
                let len = if block { (if count == 0 { 512 } else { count }) * bs.max(1) } else if count == 0 { 512 } else { count };
                self.data = Some((write, func, addr, len));
                Response::Short(R5_TRN)
            }
            _ => return None,
        };
        Some(r)
    }

    fn read_data(&mut self, len: usize) -> Vec<u8> {
        let Some((false, func, addr, _)) = self.data.take() else { return vec![0; len] };
        let mut b = self.link.lock().unwrap();
        if func == 1 && addr < 0x400 {
            let out: Vec<u8> = (0..len as u32).map(|i| (b.host_reg((addr + i) & 0x3ff) >> (((addr + i) & 3) * 8)) as u8).collect();
            if self.debug { eprintln!("[sdio] host read registers at {:#x}: {}", addr, hex(&out)); }
            return out;
        }
        if func == 0 {
            return (0..len).map(|i| b.cccr.get(addr as usize + i).copied().unwrap_or(0xff)).collect();
        }
        let n = len.min(b.to_host.len());
        let mut out: Vec<u8> = b.to_host.drain(..n).collect();
        b.host_read += n as u64;
        out.resize(len, 0);
        if self.debug { eprintln!("[sdio] host read {} bytes at {:#x} ({} left)", len, addr, b.to_host.len()); }
        out
    }

    fn write_data(&mut self, data: &[u8]) {
        let Some((true, func, addr, _)) = self.data.take() else { return };
        let mut b = self.link.lock().unwrap();
        if func == 1 && addr < 0x400 {
            if self.debug { eprintln!("[sdio] host wrote registers at {:#x}: {}", addr, hex(data)); }
            for (i, &v) in data.iter().enumerate() { b.host_reg_write_byte((addr + i as u32) & 0x3ff, v); }
            return;
        }
        if func != 1 { return; }
        b.partial.extend_from_slice(data);
        if addr + data.len() as u32 >= CMD53_END {
            let p = std::mem::take(&mut b.partial);
            if self.debug { eprintln!("[sdio] host wrote a packet of {} bytes: {}", p.len(), hex(&p[..p.len().min(96)])); }
            b.to_slave.push_back(p);
        }
    }

    fn irq(&self) -> bool { self.link.lock().unwrap().irq() }
}

// ---------------------------------------------------------------- the slave's peripheral

/// HINF at offset 0, SLC at 0x1000, SLCHOST at 0x2000 (the C6's and C5's 0x6001_6000..0x6001_8FFF).
#[derive(emu_snap::Snap)]
pub struct SdioSlave {
    pub link: Link,
    hinf: Vec<u32>,
    slc: Vec<u32>,
    int_raw: u32,
    /// receive: the descriptor the DMA fills next, and the last one it filled
    rx_cur: Option<u32>,
    rx_last: Option<u32>,
    /// RESTART came while the DMA had run off the end of its list: `service` looks at the last
    /// descriptor's next pointer again, before the CPU goes on. ESP-IDF's driver may take that
    /// descriptor back and append it anew right after, which clears the pointer
    /// ([sdio_slave_hal_load_buf](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/esp_hal_sd/sdio_slave_hal.c#L656-L680)).
    rx_resume: bool,
    /// send: descriptors loaded into the bus FIFO with the byte count up to their end
    sent: VecDeque<(u32, u64, bool)>,
    sent_total: u64,
    /// a send link was started: its descriptors go into the bus FIFO at the next `service`
    send_start: bool,
    /// a send link was loaded, a length written, since RX_NEW_PACKET last rose
    loaded: bool, length: bool,
    debug: bool,
}

const SLC: u32 = 0x1000; const SLCHOST: u32 = 0x2000;
/// The most descriptors one packet from the host or one send link spans (`load_send` has
/// always stopped at 1024).
const MAX_DESCRIPTORS: usize = 1024;

impl SdioSlave {
    pub fn new(link: Link) -> Self {
        let mut hinf = vec![0; 0x400];
        hinf[1] = 562 << 12; // cfg_data1: SDIO_VER reset value
        SdioSlave { link, hinf, slc: vec![0; 0x400], int_raw: 0, rx_cur: None, rx_last: None, rx_resume: false, sent: VecDeque::new(), sent_total: 0, send_start: false, loaded: false, length: false, debug: false }
    }
    fn s(&self, off: u32) -> u32 { self.slc[(off / 4) as usize] }
    fn raw(&self) -> u32 { self.int_raw | self.link.lock().unwrap().frhost & 0xff }
    pub fn irq(&self) -> bool { self.raw() & self.s(S_INT_ENA) != 0 }

    /// Whether `pump` has work.
    pub fn busy(&self) -> bool {
        let b = self.link.lock().unwrap();
        self.rx_resume || (!b.to_slave.is_empty() && self.rx_cur.is_some()) || self.sent.front().is_some_and(|s| s.1 <= b.host_read)
    }

    /// Move data between the bus and memory: packets the host wrote into loaded receive buffers,
    /// and send descriptors the host has read back to the CPU.
    pub fn pump(&mut self, mem: &mut dyn DmaMemory) -> bool {
        let mut changed = false;
        if self.rx_cur.is_none() && std::mem::take(&mut self.rx_resume) {
            if let Some(last) = self.rx_last {
                let mut d = [0u8; 12];
                if mem.read(last, &mut d) {
                    let next = u32::from_le_bytes(d[8..12].try_into().unwrap());
                    if next != 0 { self.rx_cur = Some(next); }
                }
            }
        }
        // receive
        loop {
            let Some(cur) = self.rx_cur else { break };
            let packet = { let mut b = self.link.lock().unwrap(); if b.to_slave.is_empty() { break } b.to_slave.pop_front().unwrap() };
            let mut pos = 0;
            let mut at = Some(cur);
            let mut steps = 0;
            while let Some(a) = at {
                // a packet spans at most this many descriptors (**guess**: the hardware's bound
                // is the packet; a list of empty buffers that loops would never end)
                steps += 1;
                if steps > MAX_DESCRIPTORS { break; }
                let mut d = [0u8; 12];
                if !mem.read(a, &mut d) { break; }
                let w0 = u32::from_le_bytes(d[0..4].try_into().unwrap());
                let (buf, next) = (u32::from_le_bytes(d[4..8].try_into().unwrap()), u32::from_le_bytes(d[8..12].try_into().unwrap()));
                if w0 & 1 << 31 == 0 { break; } // not loaded: the host overran its tokens
                let size = (w0 & 0x3fff) as usize;
                let n = size.min(packet.len() - pos);
                mem.write(buf, &packet[pos..pos + n]);
                pos += n;
                let eof = pos >= packet.len();
                let w0 = (w0 & 0x3fff) | (n as u32) << 14 | (eof as u32) << 30; // owner back to the CPU
                // a descriptor the DMA cannot hand back ends the list (it would be its own again)
                if !mem.write(a, &w0.to_le_bytes()) { at = None; break; }
                self.int_raw |= TX_DONE;
                self.rx_last = Some(a);
                at = if next == 0 { None } else { Some(next) };
                if eof { self.int_raw |= TX_SUC_EOF; self.slc[(S_TX_EOF_DES_ADDR / 4) as usize] = a; break; }
            }
            self.rx_cur = at;
            changed = true;
            if self.debug { eprintln!("[sdio] slave received {} bytes", packet.len()); }
        }
        // send: descriptors whose bytes the host has read go back to the CPU
        let read = self.link.lock().unwrap().host_read;
        while let Some(&(a, end, eof)) = self.sent.front() {
            if end > read { break; }
            self.sent.pop_front();
            let mut w = [0u8; 4];
            if mem.read(a, &mut w) { mem.write(a, &(u32::from_le_bytes(w) & !(1 << 31)).to_le_bytes()); }
            if eof { self.int_raw |= RX_EOF; }
            changed = true;
        }
        changed
    }

    /// A started send link: its descriptors' data goes into the bus FIFO at once.
    fn load_send(&mut self, mem: &mut dyn DmaMemory) {
        let mut at = self.s(S_RX_LINK_ADDR);
        let mut bytes = Vec::new();
        for _ in 0..MAX_DESCRIPTORS {
            if at == 0 { break; }
            let mut d = [0u8; 12];
            if !mem.read(at, &mut d) { break; }
            let w0 = u32::from_le_bytes(d[0..4].try_into().unwrap());
            if w0 & 1 << 31 == 0 { break; }
            let (buf, next) = (u32::from_le_bytes(d[4..8].try_into().unwrap()), u32::from_le_bytes(d[8..12].try_into().unwrap()));
            let len = ((w0 >> 14) & 0x3fff) as usize;
            let mut data = vec![0; len];
            mem.read(buf, &mut data); // an unreadable buffer (the driver's ISR invoker) gives zeros
            bytes.extend_from_slice(&data);
            self.sent_total += len as u64;
            let eof = w0 & 1 << 30 != 0;
            self.sent.push_back((at, self.sent_total, eof));
            self.int_raw |= RX_DONE;
            if eof { break; }
            at = next;
        }
        let mut b = self.link.lock().unwrap();
        b.to_host.extend(bytes.iter().copied());
        if self.debug { eprintln!("[sdio] slave queued a send ({} bytes waiting): {}", b.to_host.len(), hex(&bytes[..bytes.len().min(96)])); }
        drop(b);
        self.loaded = true;
        self.announce();
    }

    fn announce(&mut self) {
        if self.loaded && self.length {
            (self.loaded, self.length) = (false, false);
            self.link.lock().unwrap().host_int_raw |= HOST_RX_NEW_PACKET;
        }
    }

    fn reset_send(&mut self) {
        let mut b = self.link.lock().unwrap();
        b.to_host.clear();
        b.host_read = 0;
        self.sent.clear();
        self.sent_total = 0;
        self.loaded = false;
    }

    /// Whether `service` has work: a send link was started, or `pump` has a restart to act on or
    /// data to move.
    pub fn needs_service(&self) -> bool { self.send_start || self.busy() }

    /// Run what register writes started and move data, with memory. True if an interrupt may
    /// have changed.
    pub fn service(&mut self, mem: &mut dyn DmaMemory) -> bool {
        let start = std::mem::take(&mut self.send_start);
        if start { self.load_send(mem); }
        self.pump(mem) || start
    }
}

impl Device for SdioSlave {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            o if o < SLC => { crate::mmio::unmodelled(); self.hinf[(o / 4) as usize & 0x3ff] }
            o if o < SLCHOST => match o - SLC {
                S_INT_RAW => self.raw(),
                S_INT_ST => self.raw() & self.s(S_INT_ENA),
                r => { crate::mmio::unmodelled(); self.slc[(r / 4) as usize & 0x3ff] }
            },
            o => self.link.lock().unwrap().host_reg(o - SLCHOST),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            o if o < SLC => {
                self.hinf[(o / 4) as usize & 0x3ff] = v;
                if o == 0x4 { self.link.lock().unwrap().ioready = v & 0b10 != 0; } else { crate::mmio::unmodelled(); }
            }
            o if o < SLCHOST => {
                let r = o - SLC;
                match r {
                    S_INT_CLR => { self.int_raw &= !v; self.link.lock().unwrap().frhost &= !(v & 0xff); }
                    S_CONF0 => {
                        self.slc[0] = v & !0b11;
                        if v & 0b01 != 0 { self.rx_cur = None; self.rx_last = None; } // SLC0_TX_RST: receive side
                        if v & 0b10 != 0 { self.reset_send(); }                        // SLC0_RX_RST: send side
                    }
                    S_TX_LINK => {
                        if v & LINK_START != 0 { self.rx_cur = Some(self.s(S_TX_LINK_ADDR)); }
                        if v & LINK_RESTART != 0 && self.rx_cur.is_none() { self.rx_resume = true; }
                        if v & LINK_STOP != 0 { self.rx_cur = None; self.rx_resume = false; }
                    }
                    S_RX_LINK => { if v & LINK_START != 0 { self.send_start = true; } if v & LINK_STOP != 0 { self.send_start = false; } }
                    S_INTVEC_TOHOST => self.link.lock().unwrap().host_int_raw |= v & 0xff,
                    S_TOKEN1 => {
                        let mut b = self.link.lock().unwrap();
                        let w = v & 0xfff;
                        if v & 1 << 12 != 0 { b.token1 = w; }
                        if v & 1 << 13 != 0 { b.token1 = b.token1.wrapping_add(1) & 0xfff; }
                        if v & 1 << 14 != 0 { b.token1 = b.token1.wrapping_add(w) & 0xfff; }
                    }
                    S_LEN_CONF => {
                        let mut b = self.link.lock().unwrap();
                        let w = v & 0xfffff;
                        if v & 1 << 20 != 0 { b.pkt_len = w; }
                        if v & 1 << 21 != 0 { b.pkt_len = (b.pkt_len + 1) & 0xfffff; }
                        if v & 1 << 22 != 0 { b.pkt_len = (b.pkt_len + w) & 0xfffff; }
                        drop(b);
                        if v & 7 << 20 != 0 { self.length = true; self.announce(); }
                    }
                    _ => crate::mmio::unmodelled(),
                }
                // the link registers' start/stop/restart bits clear themselves
                let keep = if matches!(r, S_RX_LINK | S_TX_LINK) { v & !(LINK_START | LINK_STOP | LINK_RESTART) } else { v };
                if !matches!(r, S_INT_CLR | S_CONF0) { self.slc[(r / 4) as usize & 0x3ff] = keep; }
            }
            o => {
                let r = o - SLCHOST;
                let mut b = self.link.lock().unwrap();
                match r {
                    H_INT_CLR => b.host_int_raw &= !v,
                    _ if (r as usize / 4) < b.host_regs.len() => b.host_regs[(r / 4) as usize] = v,
                    _ => {}
                }
            }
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
        fn write(&mut self, a: u32, d: &[u8]) -> bool { let a = a as usize; self.0[a..a + d.len()].copy_from_slice(d); true }
    }
    fn desc(m: &mut Ram, at: u32, w0: u32, buf: u32, next: u32) { for (i, w) in [w0, buf, next].iter().enumerate() { m.0[at as usize + 4 * i..at as usize + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); } }
    fn cmd52(c: &mut HostCard, write: bool, func: u32, addr: u32, v: u8) -> u8 {
        match c.command(52, (write as u32) << 31 | func << 28 | addr << 9 | v as u32) { Some(Response::Short(r)) => r as u8, _ => panic!("no answer") }
    }

    /// The host finds the card and selects it, as `sdmmc_card_init` does.
    fn select(c: &mut HostCard) {
        for (index, arg) in [(5, 0), (5, 0x00ff_8000), (3, 0), (7, 1 << 16)] { assert!(c.command(index, arg).is_some(), "CMD{index}"); }
    }

    /// A card that was reset under a host that goes on: its registers and data time out until the
    /// host finds and selects it again, and it does not interrupt.
    #[test]
    fn a_reset_card_answers_nothing_until_it_is_initialised_again() {
        let l = link();
        let mut host = HostCard::new(l.clone());
        let mut slave = SdioSlave::new(l.clone());
        let read = |h: &mut HostCard| (h.command(52, 0).is_some(), h.command(53, 1 << 28 | H_TOKEN_RDATA << 9 | 4).is_some());
        let interrupt = |s: &mut SdioSlave| { s.write(SLCHOST + H_FUNC1_INT_ENA, 1); s.write(SLC + S_INTVEC_TOHOST, 1); };
        assert_eq!(read(&mut host), (false, false), "not found yet");
        assert!(host.command(3, 0).is_none() && host.command(7, 1 << 16).is_none(), "CMD5 comes first");
        select(&mut host);
        assert_eq!(read(&mut host), (true, true));
        cmd52(&mut host, true, 0, 0x04, 0b11);
        interrupt(&mut slave);
        assert!(host.irq());
        // the slave's chip restarts by itself: it talks again, the host has not noticed
        l.lock().unwrap().reset_card();
        interrupt(&mut slave);
        assert_eq!(read(&mut host), (false, false));
        assert!(!host.irq(), "its interrupts are off");
        select(&mut host);
        assert_eq!(read(&mut host), (true, true));
        // CMD0 does not reset an I/O card, RES in the CCCR does
        cmd52(&mut host, true, 0, 0x04, 0b11);
        assert!(host.command(0, 0).is_none());
        assert_eq!(cmd52(&mut host, false, 0, 0x04, 0), 0b11);
        cmd52(&mut host, true, 0, 0x06, 0x08);
        assert_eq!(read(&mut host), (false, false));
        select(&mut host);
        assert_eq!(cmd52(&mut host, false, 0, 0x04, 0), 0);
        // another card's address deselects it
        assert!(host.command(7, 2 << 16).is_none());
        assert_eq!(read(&mut host), (false, false));
        // held in reset, not even CMD5
        l.lock().unwrap().in_reset = true;
        assert!(host.command(5, 0).is_none());
    }

    #[test]
    fn packets_cross_the_bus_both_ways() {
        let l = link();
        let mut host = HostCard::new(l.clone());
        let mut slave = SdioSlave::new(l.clone());
        let mut m = Ram(vec![0; 0x2000]);
        assert!(matches!(host.command(5, 0), Some(Response::Short(r)) if r >> 31 == 1));
        select(&mut host);
        // the slave says it is ready and loads two 64-byte receive buffers, counting them in TOKEN1
        slave.write(0x4, 0b10);
        cmd52(&mut host, true, 0, 0x02, 0b10);
        assert_eq!(cmd52(&mut host, false, 0, 0x03, 0), 0b10, "function 1 ready");
        desc(&mut m, 0x100, 1 << 31 | 64, 0x400, 0x110);
        desc(&mut m, 0x110, 1 << 31 | 64, 0x500, 0);
        slave.write(SLC + S_TX_LINK_ADDR, 0x100);
        slave.write(SLC + S_TX_LINK, LINK_START);
        slave.write(SLC + S_TOKEN1, 2 | 1 << 14);
        assert_eq!(cmd52(&mut host, false, 1, H_TOKEN_RDATA + 2, 0), 2, "two buffers");
        // the host writes a 100-byte packet ending at 0x1F800
        host.command(53, 1 << 31 | 1 << 28 | (CMD53_END - 100) << 9 | 100);
        host.write_data(&[7u8; 100]);
        assert!(slave.pump(&mut m));
        assert_eq!(&m.0[0x400..0x402], &[7, 7]);
        let w1 = u32::from_le_bytes(m.0[0x110..0x114].try_into().unwrap());
        assert_eq!((w1 >> 14 & 0x3fff, w1 >> 30 & 3), (36, 1), "36 bytes in the second, EOF, owner back");
        slave.write(SLC + S_INT_ENA, TX_SUC_EOF);
        assert!(slave.irq());
        // the slave sends 10 bytes: the host sees PKT_LEN and RX_NEW_PACKET, reads them, RX_EOF follows
        for i in 0..10 { m.0[0x600 + i] = i as u8; }
        desc(&mut m, 0x200, 1 << 31 | 1 << 30 | 10 << 14 | 16, 0x600, 0);
        slave.write(SLC + S_RX_LINK_ADDR, 0x200);
        slave.write(SLC + S_RX_LINK, LINK_START);
        assert!(slave.needs_service());
        slave.service(&mut m);
        slave.write(SLCHOST + H_FUNC1_INT_ENA, HOST_RX_NEW_PACKET);
        cmd52(&mut host, true, 0, 0x04, 0b11);
        assert!(!host.irq(), "the length is not there yet");
        slave.write(SLC + S_LEN_CONF, 10 | 1 << 20);
        assert!(host.irq());
        assert_eq!(cmd52(&mut host, false, 1, H_PKT_LEN, 0), 10);
        host.command(53, 1 << 28 | (CMD53_END - 10) << 9 | 10);
        assert_eq!(host.read_data(10), (0..10).collect::<Vec<u8>>());
        slave.pump(&mut m);
        assert_eq!(slave.read(SLC + S_INT_RAW) & RX_EOF, RX_EOF);
        assert_eq!(m.0[0x203] & 0x80, 0, "send descriptor back to the CPU");
        // the host interrupts the slave through CONF_W7
        cmd52(&mut host, true, 1, H_CONF_W7, 0b100);
        assert_eq!(slave.read(SLC + S_INT_RAW) & 0xff, 0b100);
    }

    /// ESP-IDF's `sdio_slave_hal_load_buf` with two buffers in turn: each is hung behind the
    /// other, which is out of the DMA's hands and will soon be appended itself.
    #[test]
    fn a_receive_restart_takes_the_next_descriptor_at_once() {
        let l = link();
        let mut host = HostCard::new(l.clone());
        let mut slave = SdioSlave::new(l.clone());
        let mut m = Ram(vec![0; 0x2000]);
        select(&mut host);
        slave.write(0x4, 0b10);
        cmd52(&mut host, true, 0, 0x02, 0b10);
        let mut packet = |v: u8| { host.command(53, 1 << 31 | 1 << 28 | (CMD53_END - 64) << 9 | 64); host.write_data(&[v; 64]); };
        desc(&mut m, 0x100, 1 << 31 | 64, 0x400, 0);
        slave.write(SLC + S_TX_LINK_ADDR, 0x100);
        slave.write(SLC + S_TX_LINK, LINK_START);
        packet(1);
        slave.service(&mut m);
        // the second buffer behind the first, then the first behind the second: its next ends the list
        desc(&mut m, 0x110, 1 << 31 | 64, 0x500, 0);
        m.0[0x108..0x10c].copy_from_slice(&0x110u32.to_le_bytes());
        slave.write(SLC + S_TX_LINK, LINK_RESTART);
        if slave.needs_service() { slave.service(&mut m); }
        desc(&mut m, 0x100, 1 << 31 | 64, 0x400, 0);
        m.0[0x118..0x11c].copy_from_slice(&0x100u32.to_le_bytes());
        slave.write(SLC + S_TX_LINK, LINK_RESTART);
        if slave.needs_service() { slave.service(&mut m); }
        packet(2);
        slave.service(&mut m);
        assert_eq!((m.0[0x400], m.0[0x500]), (1, 2));
        packet(3);
        slave.service(&mut m);
        assert_eq!(m.0[0x400], 3);
    }

    /// A receive list of empty buffers that points at itself, in memory the DMA cannot write
    /// back: the packet is dropped after a bounded walk, not a hang.
    #[test]
    fn a_looping_receive_list_ends() {
        struct Rom(Ram);
        impl DmaMemory for Rom {
            fn read(&mut self, a: u32, b: &mut [u8]) -> bool { self.0.read(a, b) }
            fn write(&mut self, _: u32, _: &[u8]) -> bool { false }
        }
        let l = link();
        let mut host = HostCard::new(l.clone());
        let mut slave = SdioSlave::new(l.clone());
        let mut m = Rom(Ram(vec![0; 0x2000]));
        select(&mut host);
        desc(&mut m.0, 0x100, 1 << 31, 0x400, 0x100);
        slave.write(SLC + S_TX_LINK_ADDR, 0x100);
        slave.write(SLC + S_TX_LINK, LINK_START);
        host.command(53, 1 << 31 | 1 << 28 | (CMD53_END - 8) << 9 | 8);
        host.write_data(&[7u8; 8]);
        assert!(slave.pump(&mut m));
        assert!(!slave.busy(), "the list ended");
        // a list that can be written back but loops through empty buffers ends after its bound
        let mut m = Ram(vec![0; 0x2000]);
        let mut slave = SdioSlave::new(l.clone());
        for i in 0..2u32 { desc(&mut m, 0x100 + 16 * i, 1 << 31, 0x400, 0x100 + 16 * ((i + 1) % 2)); }
        slave.write(SLC + S_TX_LINK_ADDR, 0x100);
        slave.write(SLC + S_TX_LINK, LINK_START);
        host.command(53, 1 << 31 | 1 << 28 | (CMD53_END - 8) << 9 | 8);
        host.write_data(&[7u8; 8]);
        assert!(slave.pump(&mut m));
    }
}
