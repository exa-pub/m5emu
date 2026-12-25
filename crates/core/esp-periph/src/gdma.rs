use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

// ------------------------------------------------------------------ GDMA
pub const GDMA_CHANNELS: usize = 5;
pub const GDMA_CH_STRIDE: u32 = 0xC0;
pub const DMA_ADDR_BASE: u32 = 0x3FC0_0000;

#[derive(Clone, Copy, Default, emu_snap::Snap)]
pub struct GdmaOutCh {
    pub conf0: u32, pub conf1: u32, pub int_raw: u32, pub int_ena: u32, pub link: u32, pub peri_sel: u32, pub pri: u32,
    pub desc: u32,            // current descriptor address (0 = none)
    pub buf_pos: u32,         // bytes consumed from the current descriptor
    pub running: bool,
    pub eof_desc: u32,
    /// the last descriptor of a list that ran out (`next` 0): where a RESTART looks for more
    pub tail: u32,
}
impl GdmaOutCh {
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
}

/// GDMA receive (IN) channel: peripheral -> memory through a descriptor chain.
#[derive(Clone, Copy, Default, emu_snap::Snap)]
pub struct GdmaInCh {
    pub conf0: u32, pub conf1: u32, pub int_raw: u32, pub int_ena: u32, pub link: u32, pub peri_sel: u32, pub pri: u32,
    pub desc: u32, pub eof_desc: u32, pub running: bool,
    pub buf_pos: u32,         // bytes filled in the current descriptor
    pub rx_eof_pos: u32,      // peripheral bytes since the last receive EOF
    pub tail: u32,            // as `GdmaOutCh::tail`
    /// The list ended with the data so far; the next data finds no descriptor (`in_channel_for`).
    pub ran_out: bool,
}
/// INLINK_START / RESTART and OUTLINK_START / RESTART, shared by the layouts that keep the
/// descriptor's address elsewhere (the AHB and AXI DMA).
///
/// START loads the descriptor at the link address. RESTART goes on from where the channel stands
/// (S3 TRM: "mount a new outlink from the last address"), which ESP-IDF's `gdma_append` relies on:
/// it is a read-modify-write that leaves the address field at the list's head. A channel in the
/// middle of its list, or parked at a descriptor whose owner check failed, keeps its place: the RMT
/// driver appends to its two-descriptor ring at every EOF (`rmt_dma_tx_eof_cb`), and
/// 78/uart-uhci each buffer it hands back. A channel that ran off the end looks at the last
/// descriptor's `next` again, where software hung the new ones (`spi_slave_hd.c`, append mode).
/// Only a channel without a place (after a reset) takes the address.
macro_rules! link_control { ($ch:ty $(, $ended:ident)?) => { impl $ch {
    pub fn link_start(&mut self, addr: u32) { self.desc = addr; self.tail = 0; self.buf_pos = 0; self.running = true; $(self.$ended = false;)? }
    pub fn link_stop(&mut self) { self.running = false; $(self.$ended = false;)? }
    pub fn link_restart(&mut self, addr: u32) { if self.desc == 0 && self.tail == 0 { self.link_start(addr) } else { self.running = true; $(self.$ended = false;)? } }
    /// Take up the list again after its end, if `next` of the last descriptor now names one.
    pub fn remount(&mut self, mem: &mut dyn crate::sdmmc::DmaMemory) {
        if self.desc != 0 || self.tail == 0 || !self.running { return; }
        match load_desc(mem, self.tail) {
            Some((_, d)) if d.next != 0 => { self.desc = d.next; self.tail = 0; self.buf_pos = 0; }
            _ => self.running = false,
        }
    }
} } }
link_control!(GdmaOutCh);
link_control!(GdmaInCh, ran_out);
impl GdmaInCh {
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    /// The end of the list: `last` was its last descriptor. An EOF that closed it ends the reception,
    /// and later data raises no IN_DSCR_EMPTY: seen on the C6 and S3 by esp-hal, whose waits for it
    /// hung ([#6944](https://github.com/esp-rs/esp-hal/pull/6944)).
    pub fn list_ended(&mut self, last: u32, eof: bool) { self.running = false; self.desc = 0; self.tail = last; self.ran_out = !eof; }
    /// Data without a descriptor: IN_DSCR_EMPTY ("receiving data is not completed, but there is no
    /// more inlink", S3 TRM GDMA_IN_INT_RAW_CHn), once per list. The channel waits for software.
    pub fn no_descriptor(&mut self) { self.running = false; self.ran_out = false; self.int_raw |= IN_DSCR_EMPTY; }
}

#[derive(emu_snap::Snap)]
pub struct Gdma { pub out: [GdmaOutCh; GDMA_CHANNELS], pub inp: [GdmaInCh; GDMA_CHANNELS], ram: RegRam, pub misc: u32, pub dbg: bool,
                  /// the high bits of a descriptor address: the LINK registers carry 20 (S3 DRAM at 0x3FC0_0000, C6 SRAM at 0x4080_0000)
                  pub addr_base: u32,
                  /// INFIFO_STATUS and OUTFIFO_STATUS of a channel whose FIFO is empty (`FIFO_S3` ...)
                  pub fifo_empty: (u32, u32) }
/// The FIFO status words at reset, as every chip's `regspec.txt` has them: the levels' EMPTY bits
/// and REMAIN_UNDER_nB (the AHB DMA's INFIFO_FULL too). The S3's three levels, one level (C3, C5,
/// C6, and the AHB DMA of the P4 and S31), the AXI DMA's three.
pub const FIFO_S3: (u32, u32) = (0x0f00_003a, 0x0780_002a);
pub const FIFO_AHB: (u32, u32) = (0x0780_0003, 0x0780_0002);
pub const FIFO_AXI: (u32, u32) = (0x0000_8803, 0x7f80_8802);
impl Gdma {
    /// PERI_SEL at reset 0x3f, no peripheral (S3, C3, C6 SVDs).
    pub fn new() -> Self { Gdma { out: [GdmaOutCh { peri_sel: 0x3f, ..Default::default() }; GDMA_CHANNELS], inp: [GdmaInCh { peri_sel: 0x3f, link: 1 << 20, ..Default::default() }; GDMA_CHANNELS], ram: RegRam::new(), misc: 0, dbg: false, addr_base: DMA_ADDR_BASE, fifo_empty: FIFO_S3 } }
    pub fn read(&self, off: u32) -> u32 {
        if off < GDMA_CH_STRIDE * GDMA_CHANNELS as u32 {
            let ch = (off / GDMA_CH_STRIDE) as usize; let o = off % GDMA_CH_STRIDE; let c = &self.out[ch]; let r = &self.inp[ch];
            return match o {
                0x00 => r.conf0, 0x04 => r.conf1, 0x08 => r.int_raw, 0x0c => r.int_raw & r.int_ena, 0x10 => r.int_ena,
                0x18 => self.fifo_empty.0,                   // INFIFO_STATUS: what arrives goes to memory at once
                // INLINK_ADDR, AUTO_RET (reset 1) and PARK [24], set while the channel is idle (S3/C3/C6 SVDs)
                0x20 => (r.link & 0x1F_FFFF) | (!r.running as u32) << 24,
                0x24 => if r.running { (r.desc & 0x3ffff) | (1 << 20) } else { 0 },
                0x28 => r.eof_desc, 0x2c => r.eof_desc, 0x30 => r.desc, 0x44 => r.pri, 0x48 => r.peri_sel,
                0x60 => c.conf0, 0x64 => c.conf1, 0x68 => c.int_raw, 0x6c => c.int_raw & c.int_ena, 0x70 => c.int_ena,
                // OUTFIFO_STATUS: a started channel reads ahead into its FIFO, whether its peripheral
                // takes the data or not. esp-hal waits for that after OUTLINK_START, or for an
                // interrupt (`ChannelTx::start_transfer`,
                // <https://github.com/esp-rs/esp-hal/blob/e985953ba69e9c3f10d237aa27df217d6da9bc7b/esp-hal/src/dma/mod.rs#L1478>).
                // How much it holds is not modelled: FULL and CNT stay 0.
                0x78 => if c.running { 0 } else { self.fifo_empty.1 },
                0x80 => (c.link & 0xF_FFFF) | (!c.running as u32) << 23,     // OUTLINK_ADDR, PARK [23]
                0x84 => if c.running { (c.desc & 0x3ffff) | (1 << 20) } else { 0 },   // OUT_STATE: dscr addr + state
                0x88 => c.eof_desc, 0x8c => c.eof_desc, 0x90 => c.desc, 0xa4 => c.pri, 0xa8 => c.peri_sel,
                _ => self.ram.fallback_read(off),
            };
        }
        match off { 0x3c8 => self.misc, 0x40c => 0x2008250, _ => self.ram.fallback_read(off) }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if off < GDMA_CH_STRIDE * GDMA_CHANNELS as u32 {
            let ch = (off / GDMA_CH_STRIDE) as usize; let o = off % GDMA_CH_STRIDE;
            if o < 0x60 {
                let r = &mut self.inp[ch];
                match o {
                    0x00 => { r.conf0 = v & !1; if v & 1 != 0 { r.link_stop(); r.desc = 0; r.tail = 0; r.buf_pos = 0; r.rx_eof_pos = 0; } }   // IN_RST self-clears
                    0x04 => r.conf1 = v, 0x10 => r.int_ena = v, 0x14 => r.int_raw &= !v,
                    0x20 => {
                        r.link = v & 0x1F_FFFF;
                        let addr = self.addr_base | (v & 0xF_FFFF);
                        if v & (1 << 22) != 0 { r.rx_eof_pos = 0; r.link_start(addr); } else if v & (1 << 23) != 0 { r.link_restart(addr); }
                        if v & (1 << 21) != 0 { r.link_stop(); }                                                                 // STOP
                    }
                    0x44 => r.pri = v, 0x48 => r.peri_sel = v & 0x3f,
                    _ => self.ram.fallback_write(off, v),
                }
                return;
            }
            let c = &mut self.out[ch];
            match o {
                0x60 => { c.conf0 = v & !1; if v & 1 != 0 { c.running = false; c.desc = 0; c.tail = 0; c.buf_pos = 0; } }   // OUT_RST self-clears
                0x64 => c.conf1 = v, 0x70 => c.int_ena = v, 0x74 => c.int_raw &= !v,
                0x80 => {
                    c.link = v & 0xF_FFFF;
                    let addr = self.addr_base | (v & 0xF_FFFF);
                    if v & (1 << 21) != 0 { c.link_start(addr); } else if v & (1 << 22) != 0 { c.link_restart(addr); }
                    if v & (3 << 21) != 0 && c.peri_sel == 5 && self.dbg { eprintln!("[lcd] gdma out link {} at {:#010x}", if v & (1 << 22) != 0 { "RESTART" } else { "START" }, c.desc); }
                    if v & (1 << 20) != 0 { c.link_stop(); }                                                                                 // STOP
                }
                0xa4 => c.pri = v, 0xa8 => c.peri_sel = v & 0x3f,
                _ => self.ram.fallback_write(off, v),
            }
            return;
        }
        match off { 0x3c8 => self.misc = v, _ => self.ram.fallback_write(off, v) }
    }
    /// Find the out channel bound to peripheral `peri` (GDMA_TRIG_PERIPH_*).
    pub fn out_channel_for(&self, peri: u32) -> Option<usize> { (0..GDMA_CHANNELS).find(|&i| self.out[i].running && self.out[i].peri_sel == peri) }
    /// An armed receive channel is passive. Each producer added here must also
    /// provide an active-cadence term or a deadline in the owning SoC scheduler.
    ///
    /// A channel whose list ended with the last of the data before (a ring that ran full) is still
    /// the peripheral's: the next data raises its IN_DSCR_EMPTY.
    pub fn in_channel_for(&self, peri: u32) -> Option<usize> { (0..GDMA_CHANNELS).find(|&i| (self.inp[i].running || self.inp[i].ran_out) && self.inp[i].peri_sel == peri) }
}

impl Default for Gdma { fn default() -> Self { Self::new() } }

/// One DMA descriptor (dma_descriptor_t): dw0 = size[11:0] length[23:12] suc_eof[30] owner[31]; dw1 = buffer; dw2 = next
#[derive(emu_snap::Snap)]
pub struct DmaDesc { pub addr: u32, pub size: u32, pub length: u32, pub eof: bool, pub owner_dma: bool, pub buf: u32, pub next: u32 }
pub fn read_desc(mem: &dyn Fn(u32) -> u32, addr: u32) -> DmaDesc {
    let dw0 = mem(addr);
    DmaDesc { addr, size: dw0 & 0xfff, length: (dw0 >> 12) & 0xfff, eof: dw0 & (1 << 30) != 0, owner_dma: dw0 & (1 << 31) != 0, buf: mem(addr + 4), next: mem(addr + 8) }
}
impl Device for Gdma {
    fn read(&mut self, off: u32) -> u32 { Gdma::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Gdma::write(self, off, v); WriteEffect::NONE }
    /// bits 0..5 = out channels, bits 5..10 = in channels
    fn debug(&mut self, on: bool) { self.dbg = on; }
    fn irq_sources(&self) -> u64 { (0..GDMA_CHANNELS).fold(0, |m, i| m | ((self.out[i].irq() as u64) << i) | ((self.inp[i].irq() as u64) << (GDMA_CHANNELS + i))) }
}

// ------------------------------------------------------------------ the descriptor walk the buses share

/// Interrupt bits of a channel in the shared layout (the C6's and C5's `GDMA_*_INT_RAW`; the C3's
/// combined register is translated into it): OUT_DONE, OUT_EOF, OUT_DSCR_ERR, OUT_TOTAL_EOF;
/// IN_DONE, IN_SUC_EOF, IN_ERR_EOF, IN_DSCR_ERR, IN_DSCR_EMPTY (ESP-IDF 2ef4b3a9
/// `soc/esp32c6/register/soc/gdma_reg.h`).
pub const OUT_DONE: u32 = 1 << 0;
pub const OUT_EOF: u32 = 1 << 1;
pub const OUT_DSCR_ERR: u32 = 1 << 2;
pub const OUT_TOTAL_EOF: u32 = 1 << 3;
pub const IN_DONE: u32 = 1 << 0;
pub const IN_SUC_EOF: u32 = 1 << 1;
pub const IN_DSCR_ERR: u32 = 1 << 3;
pub const IN_DSCR_EMPTY: u32 = 1 << 4;
/// CONF0 bit 2, OUT_AUTO_WRBACK: "enable automatic outlink-writeback when all the data in TX
/// buffer has been transmitted"; CONF1 bit 12, IN/OUT_CHECK_OWNER: "enable checking the owner
/// attribute of the descriptor" (`gdma_reg.h`). Without it the owner bit is not looked at.
pub const OUT_AUTO_WRBACK: u32 = 1 << 2;
/// IN_CONF0 bit 4 (GDMA_MEM_TRANS_EN_CHn, the same place in every layout)
pub const IN_MEM_TRANS_EN: u32 = 1 << 4;
pub const CHECK_OWNER: u32 = 1 << 12;
/// The most descriptors one call of a walk goes through: a list of empty buffers that loops
/// costs this much and no more (each descriptor holds at most 4095 bytes).
pub const DESCRIPTOR_BUDGET: usize = 4096;

fn load_desc(mem: &mut dyn crate::sdmmc::DmaMemory, addr: u32) -> Option<(u32, DmaDesc)> {
    let mut w = [0u8; 12];
    if addr == 0 || !mem.read(addr, &mut w) { return None; }
    let word = |i: usize| u32::from_le_bytes(w[4 * i..4 * i + 4].try_into().unwrap());
    let dw0 = word(0);
    Some((dw0, DmaDesc { addr, size: dw0 & 0xfff, length: (dw0 >> 12) & 0xfff, eof: dw0 & (1 << 30) != 0, owner_dma: dw0 & (1 << 31) != 0, buf: word(1), next: word(2) }))
}

impl GdmaOutCh {
    /// Stop with OUT_DSCR_ERR: a descriptor the channel could not read or write back, a buffer
    /// it could not read, or one the CPU owns under OUT_CHECK_OWNER ("descriptor error,
    /// including owner error, the second and third word error"). The channel keeps the
    /// descriptor, so that a RESTART goes on there.
    fn descriptor_error(&mut self) { self.running = false; self.int_raw |= OUT_DSCR_ERR; }

    /// Up to `want` bytes from the list, from where the channel stands. Each descriptor it
    /// empties is done: OUT_DONE, its owner bit handed back to the CPU under OUT_AUTO_WRBACK,
    /// OUT_EOF (and OUT_EOF_DES_ADDR) when it is marked EOF; at the end of the list (next 0)
    /// OUT_TOTAL_EOF and the channel stops. With `until_eof` the walk ends after a descriptor
    /// marked EOF (a peripheral that takes one packet). What a broken list delivered is
    /// returned, and the channel shows the error, not a completion.
    pub fn pull(&mut self, mem: &mut dyn crate::sdmmc::DmaMemory, want: usize, until_eof: bool) -> Vec<u8> {
        self.remount(mem);
        let mut data = Vec::new();
        for _ in 0..DESCRIPTOR_BUDGET {
            if data.len() >= want || !self.running || self.desc == 0 { break; }
            let Some((dw0, d)) = load_desc(mem, self.desc) else { self.descriptor_error(); break };
            if self.conf1 & CHECK_OWNER != 0 && !d.owner_dma { self.descriptor_error(); break; }
            let take = (d.length.saturating_sub(self.buf_pos) as usize).min(want - data.len());
            if take > 0 {
                let mut b = vec![0; take];
                if !mem.read(d.buf.wrapping_add(self.buf_pos), &mut b) { self.descriptor_error(); break; }
                data.extend_from_slice(&b);
                self.buf_pos += take as u32;
            }
            if self.buf_pos < d.length { break; }
            if self.conf0 & OUT_AUTO_WRBACK != 0 && !mem.write(d.addr, &(dw0 & !(1 << 31)).to_le_bytes()) { self.descriptor_error(); break; }
            self.int_raw |= OUT_DONE;
            if d.eof { self.int_raw |= OUT_EOF; self.eof_desc = d.addr; }
            self.buf_pos = 0;
            if d.next == 0 { self.running = false; self.desc = 0; self.tail = d.addr; self.int_raw |= OUT_TOTAL_EOF; break; }
            self.desc = d.next;
            if d.eof && until_eof { break; }
        }
        data
    }
}

impl GdmaInCh {
    fn descriptor_error(&mut self) { self.running = false; self.int_raw |= IN_DSCR_ERR; }

    /// Received bytes into the list from where the channel stands: each descriptor filled to its
    /// size, or closed with SUC_EOF after `eof_every` bytes since the last EOF (0: never) or at
    /// the end of `data` with `eof_at_end`, and written back with its length, the owner handed
    /// to the CPU (the hardware clears a receive descriptor's owner bit itself). A descriptor
    /// the CPU owns under IN_CHECK_OWNER, an empty one, or one the channel cannot read or write
    /// stops it with IN_DSCR_ERR; no descriptor left raises IN_DSCR_EMPTY. Returns the bytes
    /// taken (the rest is lost, as from a full FIFO).
    pub fn push(&mut self, mem: &mut dyn crate::sdmmc::DmaMemory, data: &[u8], eof_every: u32, eof_at_end: bool) -> usize {
        self.remount(mem);
        let mut pos = 0;
        let mut steps = 0;
        while pos < data.len() || (eof_at_end && pos == data.len() && self.buf_pos > 0) {
            steps += 1;
            if steps > DESCRIPTOR_BUDGET { break; }
            if !self.running || self.desc == 0 { if pos < data.len() { self.no_descriptor(); } break; }
            let Some((dw0, d)) = load_desc(mem, self.desc) else { self.descriptor_error(); break };
            if (self.conf1 & CHECK_OWNER != 0 && !d.owner_dma) || d.size == 0 || self.buf_pos > d.size { self.descriptor_error(); break; }
            let until_eof = if eof_every != 0 { eof_every.saturating_sub(self.rx_eof_pos).max(1) } else { u32::MAX };
            let n = ((d.size - self.buf_pos).min(until_eof) as usize).min(data.len() - pos);
            if n > 0 && !mem.write(d.buf.wrapping_add(self.buf_pos), &data[pos..pos + n]) { self.descriptor_error(); break; }
            pos += n; self.buf_pos += n as u32; self.rx_eof_pos += n as u32;
            let at_eof = (eof_every != 0 && self.rx_eof_pos >= eof_every) || (eof_at_end && pos == data.len());
            if !(at_eof || self.buf_pos == d.size) { continue; }
            let v = (dw0 & !(0xfff << 12) & !(3 << 30)) | (self.buf_pos & 0xfff) << 12 | if at_eof { 1 << 30 } else { 0 };
            if !mem.write(d.addr, &v.to_le_bytes()) { self.descriptor_error(); break; }
            self.int_raw |= IN_DONE;
            if at_eof { self.int_raw |= IN_SUC_EOF; self.eof_desc = d.addr; self.rx_eof_pos = 0; }
            self.desc = d.next; self.buf_pos = 0;
            if self.desc == 0 { self.list_ended(d.addr, at_eof); }
            if at_eof && pos == data.len() { break; }
        }
        pos
    }

    /// The bytes the rest of the list has room for, at most `limit`.
    fn room(&mut self, mem: &mut dyn crate::sdmmc::DmaMemory, limit: usize) -> usize {
        self.remount(mem);
        let (mut room, mut at, mut used) = (0, self.desc, self.buf_pos);
        for _ in 0..DESCRIPTOR_BUDGET {
            if room >= limit || at == 0 { break; }
            let Some((_, d)) = load_desc(mem, at) else { break };
            if self.conf1 & CHECK_OWNER != 0 && !d.owner_dma { break; }
            room += d.size.saturating_sub(used) as usize;
            (at, used) = (d.next, 0);
            if at == self.desc { break; }
        }
        room.min(limit)
    }
}

impl Gdma {
    /// The message blocks of a SHA DMA start (`Sha::dma_pending`) from the OUT channel bound to
    /// `peri`: DMA_BLOCK_NUM blocks hashed, the first from the initial state after DMA_START. False
    /// while no channel is started for it. A list that breaks or is too short leaves the state as
    /// it was, not busy.
    pub fn sha_step(&mut self, peri: u32, sha: &mut crate::Sha, mem: &mut dyn crate::sdmmc::DmaMemory) -> bool {
        let Some(ch) = self.out_channel_for(peri) else { return false };
        sha.dma_pending = false;
        let size = sha.block_bytes();
        let want = sha.block_num as usize * size;
        let input = self.out[ch].pull(mem, want, true);
        if input.len() == want {
            let mut first = sha.dma_first;
            for block in input.chunks(size) { sha.hash_block(block, first); first = false; }
        }
        sha.busy = false;
        true
    }
    /// An AES DMA start (`Aes::dma_pending`): the OUT list is the input, the result goes into the IN
    /// list. False while its two channels are not started. A result the IN list has no room for
    /// leaves the block idle instead of done.
    pub fn aes_step(&mut self, peri: u32, aes: &mut crate::Aes, mem: &mut dyn crate::sdmmc::DmaMemory) -> bool {
        let (Some(o), Some(i)) = (self.out_channel_for(peri), self.in_channel_for(peri)) else { return false };
        aes.dma_pending = false;
        let input = self.out[o].pull(mem, usize::MAX, true);
        let output = aes.transform_blocks(&input);
        let taken = self.inp[i].push(mem, &output, 0, true);
        let done = taken == output.len() && !input.is_empty();
        aes.state = if done { 2 } else { 0 };
        if done { aes.int_raw |= 1; }
        true
    }
    /// What peripheral `peri` received in one transaction of `len` bytes (missing ones read high) into
    /// the IN list of its channel, the last descriptor closed with SUC_EOF. False without a channel.
    pub fn receive(&mut self, peri: u32, data: &[u8], len: usize, mem: &mut dyn crate::sdmmc::DmaMemory) -> bool {
        let Some(ch) = self.in_channel_for(peri) else { return false };
        let mut bytes = data[..data.len().min(len)].to_vec();
        bytes.resize(len, 0xff);
        self.inp[ch].push(mem, &bytes, 0, true);
        true
    }
    /// Channels in memory-to-memory mode with both halves started.
    fn m2m_channels(&self) -> impl Iterator<Item = usize> + '_ {
        (0..GDMA_CHANNELS).filter(|&i| self.inp[i].conf0 & IN_MEM_TRANS_EN != 0 && self.inp[i].running && self.out[i].running)
    }
    pub fn m2m_pending(&self) -> bool { self.m2m_channels().next().is_some() }
    /// Memory to memory (IN_MEM_TRANS_EN: "enable automatic transmitting data from memory to memory
    /// via DMA"): what the OUT half reads goes into the IN half's list, an EOF of the first closing a
    /// descriptor of the second. The copy takes no time. When the receive list is full the channel
    /// raises IN_DSCR_EMPTY and waits, the rest still to be read. True if anything happened.
    pub fn m2m_step(&mut self, mem: &mut dyn crate::sdmmc::DmaMemory) -> bool {
        let mut moved = false;
        for i in self.m2m_channels().collect::<Vec<_>>() {
            let (o, r) = (&mut self.out[i], &mut self.inp[i]);
            let before = (o.int_raw, r.int_raw);
            for _ in 0..DESCRIPTOR_BUDGET {
                if !o.running { break; }
                let room = r.room(mem, 1 << 16);
                if room == 0 { r.int_raw |= if r.desc == 0 { IN_DSCR_EMPTY } else { IN_DSCR_ERR }; break; }
                let eof_before = o.int_raw & OUT_EOF;
                o.int_raw &= !OUT_EOF;
                let data = o.pull(mem, room, true);
                let eof = o.int_raw & OUT_EOF != 0;
                o.int_raw |= eof_before;
                r.push(mem, &data, 0, eof);
                moved |= !data.is_empty();
            }
            moved |= before != (o.int_raw, r.int_raw);
        }
        moved
    }
}

#[cfg(test)]
mod walk_tests {
    use super::*;
    use crate::sdmmc::DmaMemory;

    struct Ram(Vec<u8>);
    impl DmaMemory for Ram {
        fn read(&mut self, a: u32, b: &mut [u8]) -> bool { let a = a as usize; let Some(s) = self.0.get(a..a + b.len()) else { return false }; b.copy_from_slice(s); true }
        fn write(&mut self, a: u32, d: &[u8]) -> bool { let a = a as usize; let Some(s) = self.0.get_mut(a..a + d.len()) else { return false }; s.copy_from_slice(d); true }
    }
    fn desc(m: &mut Ram, at: u32, owner: bool, eof: bool, size: u32, length: u32, buf: u32, next: u32) {
        let dw0 = (owner as u32) << 31 | (eof as u32) << 30 | length << 12 | size;
        for (i, w) in [dw0, buf, next].iter().enumerate() { m.0[at as usize + 4 * i..at as usize + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
    }
    fn dw0(m: &Ram, at: u32) -> u32 { u32::from_le_bytes(m.0[at as usize..at as usize + 4].try_into().unwrap()) }
    fn out(at: u32) -> GdmaOutCh { GdmaOutCh { desc: at, running: true, ..Default::default() } }
    fn inp(at: u32) -> GdmaInCh { GdmaInCh { desc: at, running: true, ..Default::default() } }

    #[test]
    fn out_hands_descriptors_back_only_under_auto_writeback() {
        let mut m = Ram(vec![0; 0x1000]);
        for i in 0..8 { m.0[0x400 + i] = i as u8; }
        desc(&mut m, 0x100, true, false, 4, 4, 0x400, 0x110);
        desc(&mut m, 0x110, true, true, 4, 4, 0x404, 0);
        let mut c = out(0x100);
        assert_eq!(c.pull(&mut m, 100, false), (0..8).collect::<Vec<u8>>());
        assert_eq!(c.int_raw, OUT_DONE | OUT_EOF | OUT_TOTAL_EOF);
        assert!(!c.running && c.eof_desc == 0x110);
        assert_ne!(dw0(&m, 0x100) & 1 << 31, 0, "the owner bit stays without OUT_AUTO_WRBACK");
        let mut c = GdmaOutCh { conf0: OUT_AUTO_WRBACK, ..out(0x100) };
        c.pull(&mut m, 100, false);
        assert_eq!((dw0(&m, 0x100) & 1 << 31, dw0(&m, 0x110) & 1 << 31), (0, 0));
    }

    #[test]
    fn out_checks_the_owner_only_when_asked_and_a_broken_list_is_no_completion() {
        let mut m = Ram(vec![0; 0x1000]);
        desc(&mut m, 0x100, false, true, 4, 4, 0x400, 0);
        assert_eq!(out(0x100).pull(&mut m, 4, false).len(), 4, "the owner is not looked at");
        let mut c = GdmaOutCh { conf1: CHECK_OWNER, ..out(0x100) };
        assert!(c.pull(&mut m, 4, false).is_empty());
        assert_eq!((c.int_raw, c.running, c.desc), (OUT_DSCR_ERR, false, 0x100));
        // a buffer outside memory
        desc(&mut m, 0x100, true, true, 4, 4, 0xffff_0000, 0);
        let mut c = out(0x100);
        c.pull(&mut m, 4, false);
        assert_eq!(c.int_raw & (OUT_DSCR_ERR | OUT_EOF | OUT_TOTAL_EOF), OUT_DSCR_ERR);
    }

    /// A list that ended exactly with the data: nothing is wrong until more arrives.
    #[test]
    fn data_after_the_end_of_a_receive_list_finds_it_empty() {
        let mut m = Ram(vec![0; 0x1000]);
        let mut g = Gdma { addr_base: 0, ..Gdma::new() };
        let start = |g: &mut Gdma| { g.write(0x48, 3); g.write(0x20, 1 << 22 | 0x100); };
        desc(&mut m, 0x100, true, false, 4, 0, 0x400, 0);
        start(&mut g);
        let ch = g.in_channel_for(3).unwrap();
        assert_eq!(g.inp[ch].push(&mut m, &[1, 2, 3, 4], 0, false), 4);
        assert_eq!((g.inp[0].running, g.inp[0].int_raw), (false, IN_DONE));
        let ch = g.in_channel_for(3).expect("the peripheral still has its channel");
        assert_eq!(g.inp[ch].push(&mut m, &[5], 0, false), 0);
        assert_eq!(g.inp[0].int_raw, IN_DONE | IN_DSCR_EMPTY);
        assert_eq!(g.in_channel_for(3), None, "once");
        // a list hung behind the old one before a RESTART goes on, and a STOP ends the channel's part
        start(&mut g);
        g.inp[0].push(&mut m, &[1, 2, 3, 4], 0, false);
        desc(&mut m, 0x100, false, false, 4, 4, 0x400, 0x110);
        desc(&mut m, 0x110, true, false, 4, 0, 0x404, 0);
        g.write(0x20, 1 << 23 | 0x100);
        assert_eq!(g.inp[0].push(&mut m, &[5, 6, 7, 8], 0, false), 4);
        assert_eq!(g.in_channel_for(3), Some(0));
        g.write(0x20, 1 << 21);
        assert_eq!(g.in_channel_for(3), None);
        // an EOF in the last descriptor ends the reception: no IN_DSCR_EMPTY comes after it
        desc(&mut m, 0x100, true, false, 4, 0, 0x400, 0);
        g.write(0x14, !0);
        start(&mut g);
        g.inp[0].push(&mut m, &[1, 2], 2, false);
        assert_eq!((g.inp[0].running, g.inp[0].int_raw, g.in_channel_for(3)), (false, IN_DONE | IN_SUC_EOF, None));
    }

    /// esp-hal starts a transmit channel and waits until its FIFO holds something.
    #[test]
    fn a_started_transmit_channel_has_data_in_its_fifo() {
        let mut m = Ram(vec![0; 0x1000]);
        desc(&mut m, 0x100, true, true, 4, 4, 0x400, 0);
        let mut g = Gdma { addr_base: 0, ..Gdma::new() };
        assert_eq!(g.read(0x78), 0x0780_002a);
        g.write(0x80, 1 << 21 | 0x100);
        assert_eq!(g.read(0x78) & (1 << 1 | 1 << 3 | 1 << 5), 0, "no level is empty");
        g.out[0].pull(&mut m, 4, false);
        assert_eq!(g.read(0x78), 0x0780_002a);
    }

    /// ESP-IDF's RMT driver keeps two descriptors in a ring and calls `gdma_append` (RESTART) at the
    /// EOF of each, while the channel is in the other one.
    #[test]
    fn a_restart_keeps_the_channels_place_in_a_ring() {
        let mut m = Ram(vec![0; 0x1000]);
        for i in 0..8 { m.0[0x400 + i] = i as u8; }
        desc(&mut m, 0x100, true, true, 4, 4, 0x400, 0x110);
        desc(&mut m, 0x110, true, true, 4, 4, 0x404, 0x100);
        let mut g = Gdma { addr_base: 0, ..Gdma::new() };
        g.write(0x80, 1 << 21 | 0x100);
        assert_eq!(g.out[0].pull(&mut m, 4, true), [0, 1, 2, 3]);
        g.write(0x80, 1 << 22 | 0x100);
        assert_eq!(g.out[0].pull(&mut m, 4, true), [4, 5, 6, 7]);
    }

    /// `spi_slave_hd.c` in append mode hangs a new descriptor on the finished list and restarts.
    #[test]
    fn a_restart_after_the_end_takes_up_what_was_appended() {
        let mut m = Ram(vec![0; 0x1000]);
        for i in 0..8 { m.0[0x400 + i] = i as u8; }
        desc(&mut m, 0x100, true, true, 4, 4, 0x400, 0);
        let mut g = Gdma { addr_base: 0, ..Gdma::new() };
        g.write(0x80, 1 << 21 | 0x100);
        assert_eq!(g.out[0].pull(&mut m, 100, false), [0, 1, 2, 3]);
        g.write(0x80, 1 << 22 | 0x100);
        assert!(g.out[0].pull(&mut m, 100, false).is_empty(), "nothing was appended");
        assert!(!g.out[0].running);
        desc(&mut m, 0x110, true, true, 4, 4, 0x404, 0);
        m.0[0x108..0x10c].copy_from_slice(&0x110u32.to_le_bytes());
        g.write(0x80, 1 << 22 | 0x100);
        assert_eq!(g.out[0].pull(&mut m, 100, false), [4, 5, 6, 7]);
    }

    #[test]
    fn memory_to_memory_carries_the_eof_and_waits_for_room() {
        let mut m = Ram(vec![0; 0x1000]);
        for i in 0..12 { m.0[0x400 + i] = 1 + i as u8; }
        desc(&mut m, 0x100, true, false, 4, 4, 0x400, 0x110);
        desc(&mut m, 0x110, true, true, 8, 8, 0x404, 0);
        desc(&mut m, 0x200, true, false, 6, 0, 0x800, 0);
        let mut g = Gdma { addr_base: 0, ..Gdma::new() };
        g.write(0x00, IN_MEM_TRANS_EN);
        g.write(0x20, 1 << 22 | 0x200);
        g.write(0x80, 1 << 21 | 0x100);
        assert!(g.m2m_pending() && g.m2m_step(&mut m));
        assert_eq!(&m.0[0x800..0x808], &[1, 2, 3, 4, 5, 6, 0, 0]);
        assert_eq!((g.inp[0].int_raw & IN_SUC_EOF, g.out[0].running), (0, true), "the receive list is full");
        desc(&mut m, 0x210, true, false, 8, 0, 0x810, 0);
        m.0[0x208..0x20c].copy_from_slice(&0x210u32.to_le_bytes());
        g.write(0x20, 1 << 23 | 0x200);
        g.m2m_step(&mut m);
        assert_eq!(&m.0[0x810..0x818], &[7, 8, 9, 10, 11, 12, 0, 0]);
        assert_eq!((dw0(&m, 0x210) >> 30, dw0(&m, 0x210) >> 12 & 0xfff), (1, 6), "closed with the EOF, 6 bytes");
        assert_eq!((g.inp[0].int_raw & IN_SUC_EOF, g.out[0].int_raw & OUT_TOTAL_EOF), (IN_SUC_EOF, OUT_TOTAL_EOF));
    }

    #[test]
    fn a_looping_list_of_empty_buffers_ends_within_the_budget() {
        let mut m = Ram(vec![0; 0x1000]);
        desc(&mut m, 0x100, true, false, 0, 0, 0x400, 0x100);
        let mut c = out(0x100);
        assert!(c.pull(&mut m, 4, false).is_empty());
        assert!(c.running, "still going: the next call goes on");
        desc(&mut m, 0x200, true, false, 0, 0, 0x400, 0x200);
        let mut r = inp(0x200);
        assert_eq!(r.push(&mut m, &[1, 2, 3], 0, false), 0);
        assert_eq!(r.int_raw, IN_DSCR_ERR, "an empty receive buffer is a descriptor error");
    }

    #[test]
    fn in_fills_closes_at_eof_and_respects_the_owner() {
        let mut m = Ram(vec![0; 0x1000]);
        desc(&mut m, 0x100, true, false, 4, 0, 0x400, 0x110);
        desc(&mut m, 0x110, true, false, 4, 0, 0x404, 0);
        let mut r = inp(0x100);
        assert_eq!(r.push(&mut m, &[1, 2, 3, 4, 5, 6], 0, true), 6);
        assert_eq!(&m.0[0x400..0x406], &[1, 2, 3, 4, 5, 6]);
        assert_eq!(dw0(&m, 0x100) >> 30, 0, "full: owner back, no EOF");
        assert_eq!((dw0(&m, 0x110) >> 30, dw0(&m, 0x110) >> 12 & 0xfff), (1, 2), "SUC_EOF after 2 bytes");
        assert_eq!(r.int_raw, IN_DONE | IN_SUC_EOF);
        desc(&mut m, 0x100, false, false, 4, 0, 0x400, 0);
        let mut r = GdmaInCh { conf1: CHECK_OWNER, ..inp(0x100) };
        assert_eq!(r.push(&mut m, &[9], 0, false), 0);
        assert_eq!((r.int_raw, r.running), (IN_DSCR_ERR, false));
        let mut r = GdmaInCh { running: false, ..inp(0) };
        r.push(&mut m, &[9], 0, false);
        assert_eq!(r.int_raw, IN_DSCR_EMPTY);
    }
}
