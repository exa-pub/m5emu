//! The BLE link controller of the ESP32-C3 and ESP32-S3 (RivieraWaves' BLE core at 0x6003_1000),
//! derived from the C3 rev3 ROM and ESP-IDF v5.5.5's controller. The S3's ROM runs the same code
//! against the same registers: `r_rwip_time_get` (S3 0x4002bd50, C3 0x4002ee5c) latches the
//! clock through 0x6003101c and reads 0x60031020, `r_emi_get_mem_addr_by_offset` (S3 0x4000a360,
//! C3 0x40006976) maps exchange memory through the registers from 0x60031204 into
//! 0x3fc00000 | (entry & 0x3ffff) << 2, and the two ROMs' `em_base_reg_lut` (S3 0x3ff1f526,
//! C3 0x3ff1f518) are byte for byte the same. Only the CPU clock and where DRAM sits in SRAM
//! differ ([`Layout`]). Fields remain inferred unless explicitly marked checked on C3 rev v0.3.
//!
//! Modem sleep: the core's sleep registers sit in a block of their own, 0x6004_2000, mounted here
//! from [`SLEEP`] on. `r_rwip_sleep` (C3 ROM 0x4002eeb4) writes the low-power clock cycles to sleep
//! into DEEPSLWKUP (+4) and leaves interrupt bit 3 alone unmasked, `r_rf_sleep` (0x4002e086) sets
//! bits 0, 1, 2 and 6 of DEEPSLCNTL (+0), and the controller library waits for bit 15, asleep. The
//! core wakes after that many cycles, or when `btdm_wakeup_request` sets bit 4; `r_rwip_wakeup`
//! (0x4002ec08) then reads the cycles slept from DEEPSLSTAT (+8), and `btdm_sleep_clock_sync`
//! polls bit 7, which here is never busy. The clock keeps counting through the sleep and the
//! software's correction of it (+0x40, +0x44 with bit 3) is not applied: equivalent when it corrects
//! by the time slept (inferred, as in the ESP32's core, `esp32::btdm`).
//!
//! Inferred, not read from the ROM (the code marks each): that the core hops 37, 38, 39 from one
//! scan window to the next, and the active-scan flag; in a connection, that the core listens for
//! twice the window field, inferred from what the ROM does not do (its sequence numbers in
//! TXRXCNTL, TXDESCPTR moving on acknowledgement, the done bit, the CSA #2 select bit and SN_ERR
//! for a repeated PDU are the BLE 5.0 core's registers as RivieraWaves' headers describe them);
//! as a central, that the core answers only its target's connectable PDU and moves the
//! CONNECT_IND's WinOffset on by the time since the event's start (rounded as software rounds).
//! A PDU that acknowledges nothing is not flagged NESN_ERR. Encryption (pairing) is not modelled.
use std::collections::VecDeque;
use std::marker::PhantomData;
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};
use crate::ble::peer::hex;

/// Where a chip puts the link controller's exchange memory and how fast its device time runs.
pub trait Layout {
    /// cycles of device time per second (the chip's `CPU_HZ`)
    const CPU_HZ: u64;
    /// the first DRAM address and its index in the bus's SRAM
    const DRAM_LOW: u32;
    const DRAM_IN_SRAM: usize;
}

pub const REQUEST: u32 = 1 << 31;
pub const TIMER: u32 = 1 << 11;
/// The interrupt of the end of a sleep.
pub const WAKE: u32 = 1 << 3;
/// Where the sleep registers (0x6004_2000) are mounted behind the core's.
pub const SLEEP: u32 = 0x1000;
const SLEEP_CNTL: u32 = SLEEP; const SLEEP_WKUP: u32 = SLEEP + 4; const SLEEP_STAT: u32 = SLEEP + 8;
const DEEP_SLEEP_ON: u32 = 1 << 2; const SOFT_WAKEUP: u32 = 1 << 4; const ASLEEP: u32 = 1 << 15;
const PERIOD: u64 = (1 << 28) * 625;

#[derive(emu_snap::Snap)]
pub struct BleLc<L: Layout> {
    ram: RegRam,
    /// whether the core is powered, clocked and out of reset (the chip's system registers say)
    pub accessible: bool,
    /// the low-power clock the sleep is counted in, Hz (the chip's system registers say)
    pub lp_hz: u64,
    state: Option<Box<State>>,
    /// `--debug ble`: print what goes on the air, from when the core is enabled
    log: bool,
    layout: PhantomData<L>,
}

impl<L: Layout> Default for BleLc<L> {
    fn default() -> Self { BleLc { ram: RegRam::default(), accessible: false, lp_hz: 1_000_000, state: None, log: false, layout: PhantomData } }
}

#[derive(Default, emu_snap::Snap)]
struct State {
    cycles: u64,
    reset: Option<u64>,
    latch: Option<u64>,
    alarm: Option<u64>,
    raw: u32,
    fifo: VecDeque<u32>,
    kicks: VecDeque<u8>,
    event: Option<Event>,
    scan_response: Vec<u8>,
    dropped: u64,
    pub_log: bool,
    packets: VecDeque<String>,
    /// the receive descriptor the core fills next (EM offset), from RXDESCPTR (+0x24)
    rx_ptr: Option<u32>,
    /// received PDUs no descriptor was free for
    rx_dropped: u64,
    /// the channel each scanning control structure listened on last
    scan_channel: std::collections::BTreeMap<u16, u8>,
    /// asleep since this cycle
    asleep: Option<u64>,
}

impl<L: Layout> BleLc<L> {
    /// half-microsecond ticks of the core's clock, in device cycles
    pub const HALF_US_CYCLES: u64 = L::CPU_HZ / 2_000_000;
    pub fn enable(&mut self) { self.enable_at(0) }
    /// Enable the core with its clock at `cycles` of device time (the time since boot, so that
    /// the world's µs and the core's agree).
    pub fn enable_at(&mut self, cycles: u64) {
        self.state = Some(Box::new(State { pub_log: self.log, cycles, ..State::default() }));
        self.accessible = true;
        // Inferred reset configuration; initialized readbacks checked on C3 rev v0.3.
        // +48 is preserved by guest RMW; +7c is never written by the probe guest.
        self.ram.write(0x048, 0x0003_fff7);
        self.ram.write(0x07c, 0xe400_e400);
    }
    pub fn observe(&mut self, log: bool) { if let Some(s) = &mut self.state { s.pub_log = log; } }
    pub fn observing(&self) -> bool { self.state.as_ref().is_some_and(|s| s.pub_log) }
    pub fn take_observation(&mut self) -> Option<String> {
        let s = self.state.as_mut()?;
        if s.dropped != 0 { return Some(format!("[ble-observer] dropped={}", std::mem::take(&mut s.dropped))) }
        s.packets.pop_front()
    }
    pub fn reset_controller(&mut self) {
        let Some(old) = self.state.take() else { return };
        self.ram = RegRam::new();
        self.enable();
        let s = self.state.as_mut().unwrap();
        s.cycles = old.cycles;
        s.pub_log = old.pub_log;
        s.packets = old.packets;
        s.dropped = old.dropped;
    }
    pub fn keep_observations(&mut self, old: &mut Self) {
        if let (Some(s), Some(old)) = (&mut self.state, &mut old.state) {
            s.packets = std::mem::take(&mut old.packets);
            s.dropped = old.dropped;
        }
    }
    pub fn enabled(&self) -> bool { self.state.is_some() }
    /// The cycle a sleep ends by its timer.
    fn wake_due(&self) -> Option<u64> {
        let from = self.state.as_ref()?.asleep?;
        Some(from + (u128::from(self.ram.read(SLEEP_WKUP)) * L::CPU_HZ as u128).div_ceil(self.lp_hz.max(1) as u128) as u64)
    }
    /// Low-power cycles slept so far, or in the last sleep.
    fn slept(&self) -> u32 {
        match self.state.as_ref().and_then(|s| Some(s.cycles - s.asleep?)) {
            Some(cycles) => (cycles as u128 * self.lp_hz as u128 / L::CPU_HZ as u128) as u32,
            None => self.ram.read(SLEEP_STAT),
        }
    }
    fn wake(&mut self) {
        self.ram.write(SLEEP_STAT, self.slept());
        self.ram.write(SLEEP_CNTL, self.ram.read(SLEEP_CNTL) & !(DEEP_SLEEP_ON | SOFT_WAKEUP));
        let s = self.state.as_mut().expect("asleep");
        s.asleep = None;
        s.raise(WAKE);
    }
    /// Put a line into the observer's queue, as the link controller would (for tests and hosts).
    pub fn push_observation(&mut self, line: String, dropped: u64) {
        if let Some(s) = &mut self.state { s.packets.push_back(line); s.dropped += dropped; }
    }
}

/// The low-power clock from the SYSTEM registers BT_LPCK_DIV_INT and BT_LPCK_DIV_FRAC (ESP-IDF v5.5
/// `soc/esp32c3/register/soc/system_reg.h` L564-L614): the source of bits 27..24 over DIV_NUM. The
/// controller library's `btdm_lpclk_set_div` writes 40 for the 40 MHz crystal and counts 1 us a cycle
/// (`bt.c` L1677), and 0 for the 32 kHz crystal and the RC clock (about 150 kHz here).
pub fn lp_clock_hz(div_int: u32, div_frac: u32) -> u64 {
    let source = if div_frac & (1 << 27) != 0 { 32_768 } else if div_frac & (1 << 26) != 0 { 40_000_000 } else if div_frac & (1 << 24) != 0 { 150_000 } else { 17_500_000 };
    source / u64::from(div_int & 0xfff).max(1)
}

pub fn half(bytes: &[u8], offset: usize) -> u16 { u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) }

#[derive(emu_snap::Snap)]
struct Event {
    entry: usize,
    due: u64,
    activity: Option<Activity>,
}

#[derive(emu_snap::Snap)]
enum Activity { Adv(Advertising), Scan(Scan), Conn(Conn) }

/// A connection event (control structure format 2 for a master, 3 for a slave; `r_lld_con_start`,
/// C3 0x4001b7d4..b890: 2 + (role != 0)). A slave listens for the master's PDU and answers T_IFS
/// after it; a master sends first at the event's start and listens T_IFS after its PDU. Either
/// goes on while one side has more data (MD).
#[derive(emu_snap::Snap)]
struct Conn {
    channel: u8,
    label: u16,
    stage: ConnStage,
    /// the other end's last PDU had MD set: it has more to send in this event
    peer_md: bool,
    /// the core is the master (format 2): it transmits first and the slave answers
    master: bool,
    /// the control structure (SRAM offset)
    cs: usize,
    /// the MD bit of the PDU the core sent last
    own_md: bool,
}
#[derive(emu_snap::Snap)]
enum ConnStage {
    /// a PDU of the master is in; its last bit is at the event's due time
    Rx(world::ble::Heard),
    /// the core transmits at the event's due time
    Tx,
    /// nothing more: the event ends at its due time
    End,
}

/// A scan window on one channel: what arrives in it, in time order, and when it closes.
#[derive(emu_snap::Snap)]
struct Scan {
    channel: u8,
    /// the receive descriptors' link label: the control structure's index
    label: u16,
    /// a SCAN_REQ goes out for scannable PDUs (the TX descriptor holds one)
    active: bool,
    /// the PDUs due, with the cycle their last bit arrives
    rx: VecDeque<(u64, world::ble::Heard)>,
    end: u64,
    /// an initiating event (format 14): the control structure, whose target the core answers
    /// with a CONNECT_IND
    initiating: Option<usize>,
    /// when the event started, cycles
    start: u64,
}

#[derive(emu_snap::Snap)]
struct Advertising {
    channels: u8,
    pdu: Vec<u8>,
    scan_response: Vec<u8>,
    /// the control structure's index (the link label of what it receives)
    label: u16,
    /// a CONNECT_IND for this advertiser, received by the event's due time
    connect: Option<world::ble::Heard>,
}

impl State {
    fn raise(&mut self, source: u32) {
        self.raw |= source;
        // r_sch_prog_end_isr completes one ET per FIFO END, never coalesce ENDs.
        self.fifo.push_back(source);
    }
    fn observe(&mut self, line: impl FnOnce() -> String) {
        if !self.pub_log { return }
        let line = line();
        #[cfg(not(target_arch = "wasm32"))]
        eprintln!("{line}");
        if self.packets.len() == 1024 { self.packets.pop_front(); self.dropped += 1; }
        self.packets.push_back(line);
    }
}

impl<L: Layout> BleLc<L> {
    // C3 rev3 ROM em_base_reg_lut (0x3ff1f518), condensed to region starts.
    // r_emi_get_mem_addr_by_offset chooses a register by this static table and
    // asserts its programmed logical start. A zero register cannot inherit a neighbor.
    const EM_STARTS: [u32; 39] = [
        0, 0x400, 0xc00, 0x1000, 0x1400, 0x1c00, 0x2000, 0x2400,
        0x2c00, 0x3400, 0x3c00, 0x4400, 0x4c00, 0x5400, 0x5c00, 0x6400,
        0x6c00, 0x7400, 0x7800, 0x7c00, 0x8000, 0x8400, 0x8800, 0x8c00,
        0x9000, 0x9400, 0x9800, 0x9c00, 0xa000, 0xa400, 0xa800, 0xac00,
        0xb000, 0xb400, 0xb800, 0xbc00, 0xc000, 0xc400, 0xc800,
    ];
    /// Where in SRAM the exchange memory lies as the guest mapped it: (offset, length) of every
    /// mapped region, the bytes `service` may write (for a bus's code-page versions).
    pub fn em_regions(&self, sram_len: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..Self::EM_STARTS.len()).filter_map(move |i| {
            let (start, end) = (Self::EM_STARTS[i], Self::EM_STARTS.get(i + 1).copied().unwrap_or(0xcc00));
            let entry = self.ram.read(0x204 + i as u32 * 4);
            if entry >> 18 != start / 4 || entry & 0x3ffff == 0 { return None }
            let addr = 0x3fc00000 | ((entry << 2) & 0xffffc);
            let index = addr.checked_sub(L::DRAM_LOW)? as usize + L::DRAM_IN_SRAM;
            let len = ((end - start) as usize).min(sram_len.saturating_sub(index));
            (len > 0).then_some((index, len))
        })
    }
    fn mapped(&self, offset: u32, len: usize, sram: &[u8]) -> Option<usize> {
        let i = Self::EM_STARTS.partition_point(|&start| start <= offset).checked_sub(1)?;
        let start = Self::EM_STARTS[i];
        let end = Self::EM_STARTS.get(i + 1).copied().unwrap_or(0xcc00);
        if offset.checked_add(len.try_into().ok()?)? > end { return None }
        let entry = self.ram.read(0x204 + i as u32 * 4);
        if entry >> 18 != start / 4 || entry & 0x3ffff == 0 { return None }
        let addr = (0x3fc00000 | ((entry << 2) & 0xffffc)).checked_add(offset - start)?;
        let index = addr.checked_sub(L::DRAM_LOW)? as usize + L::DRAM_IN_SRAM;
        sram.get(index..index.checked_add(len)?)?;
        Some(index)
    }

    fn advertising(&self, et: usize, sram: &[u8]) -> Result<Advertising, &'static str> {
        // Inferred CS halfword pointer: r_sch_prog_ble_push_hack, ET+8.
        let cs = self.mapped(half(sram, et + 8) as u32 * 2, 90, sram).ok_or("unmapped control structure")?;
        // Inferred CS fields: r_lld_adv_start 0x400186b8 (TX pointer),
        // 0x4001887e..ca (AdvA), 0x40018942 (channel map bits 7:5).
        // Legacy advertising CS format 4: r_lld_adv_start_set_cs 0x400181e4..e8.
        if half(sram, cs) & 0x1f != 4 { return Err("unsupported control structure format") }
        let channels = ((half(sram, cs + 38) >> 5) & 7) as u8;
        let first = half(sram, cs + 28) as u32;
        let mut next = first;
        let mut advertising = None;
        let mut scan_response = Vec::new();
        // Inferred nine 14-byte TX descriptors per activity: r_lld_adv_start 0x40018684..b8.
        for _ in 0..9 {
            let tx = self.mapped(next, 14, sram).ok_or("unmapped TX descriptor")?;
            // Inferred TX link/header/data: r_lld_adv_start_init_evt_param 0x40017b9e / 0x40017c50 (15-bit link),
            // r_lld_adv_adv_data_set 0x40015858/64 (length includes six-byte AdvA).
            let header = half(sram, tx + 2);
            let len = (header >> 8) as usize;
            if !(6..=37).contains(&len) { return Err("invalid legacy PDU length") }
            let data = self.mapped(half(sram, tx + 4) as u32, len - 6, sram).ok_or("unmapped AD buffer")?;
            let mut pdu = header.to_le_bytes().to_vec();
            pdu.extend_from_slice(&sram[cs + 6..cs + 12]);
            pdu.extend_from_slice(&sram[data..data + len - 6]);
            match header & 15 {
                0 | 2 | 6 if advertising.is_none() => advertising = Some(pdu),
                4 if scan_response.is_empty() => scan_response = pdu,
                _ => return Err("unsupported advertising descriptor chain"),
            }
            next = (half(sram, tx) & 0x7fff) as u32;
            if next == 0 || next == first {
                let label = ((half(sram, et + 8) as u32 * 2).saturating_sub(0x400) / 90) as u16;
                return Ok(Advertising { channels, pdu: advertising.ok_or("missing advertising PDU")?, scan_response, label, connect: None });
            }
        }
        Err("unterminated TX descriptor chain")
    }

    /// The control structure of event table entry `et`, its index and its format (bits 4:0).
    fn control_structure(&self, et: usize, sram: &[u8]) -> Option<(usize, u16, u16)> {
        let offset = half(sram, et + 8) as u32 * 2;
        let cs = self.mapped(offset, 90, sram)?;
        // r_lld_scan_sched (C3 0x40026278): control structures are 90 bytes from EM 0x400
        Some((cs, (offset.saturating_sub(0x400) / 90) as u16, half(sram, cs) & 0x1f))
    }

    /// A legacy scan event (control structure format 8 or 9),
    /// from the registers and exchange memory as the firmware leaves them:
    /// - CS+6: the device's address; CS+12: the access address;
    /// - CS+26: the receive window: with bit 15 set in slots of 625 µs, else half of it in µs, so
    ///   twice what `window_us` reads, as in a connection. `r_lld_scan_try_sched` (C3 0x40025daa)
    ///   writes 0x8000 | the slots of the host's scan window that are left (0x40025f7a..fac), and
    ///   takes the time since the event began off them when it ends (0x40025dea..e06): a core that
    ///   stopped halfway would be sent on for ever smaller pieces, as this model once was.
    ///   `r_lld_scan_sched` writes 0x8000 | ceil(w / 625) for w of 0x4000 µs and more and
    ///   (w + 1) / 2 below (0x40026362..88, 0x4002647e..9a);
    /// - CS+22: 0x8027, written once by `r_lld_scan_start` (C3 0x4002715e); ROM's
    ///   `r_lld_scan_sched` puts the channel into CS+38 bits 15:10 (0x4002638c..f0), but the S3's
    ///   controller leaves that zero and the structure is the same from event to event. So the
    ///   core is taken to hop itself: with CS+22 bit 15 set, each scan event of a structure
    ///   listens on the next of 37, 38, 39 (**guess**); without it, on CS+22 bits 5:0.
    /// - the format: 8 for a passive scan (NimBLE's default, MicroPython's `gap_scan`), 9 for an
    ///   active one (Bluedroid's GATTC demo asks for active scanning): seen, not read from the ROM.
    fn scan(&mut self, cs: usize, label: u16, active: bool, start: u64, sram: &[u8], air: &mut dyn world::ble::BleAir) -> Scan {
        let hop = half(sram, cs + 22);
        let channel = match (half(sram, cs + 38) >> 10) as u8 {
            c @ 37..=39 => c,
            _ if hop & 0x8000 != 0 => {
                let s = self.state.as_mut().unwrap();
                let c = s.scan_channel.entry(label).or_insert(39);
                *c = if *c >= 39 { 37 } else { *c + 1 };
                *c
            }
            _ => (hop & 0x3f) as u8,
        };
        let w = half(sram, cs + 26);
        let window_us = 2 * window_us(w);
        let cycles_us = L::CPU_HZ / 1_000_000;
        let (from_us, to_us) = (start / cycles_us, start / cycles_us + window_us);
        air.ble_radio(from_us, to_us, true);
        let rx = air.ble_heard(channel, from_us, to_us).into_iter()
            .map(|h| ((h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us, h)).collect();
        Scan { channel, label, active, rx, end: to_us * cycles_us, initiating: None, start }
    }

    /// Write a received PDU into the next receive descriptor, as the core does: from the
    /// pointer the firmware set (RXDESCPTR, +0x24) along each descriptor's link (+0 bits 14:0).
    /// The layout is the one ROM's readers take apart (C3 rev3): `r_lld_rxdesc_check`
    /// (0x4002022c: +0 bit 15 done, +12 bits 15:11 link label, +2 bit 15 clear, +18 the data
    /// buffer), `r_lld_scan_process_pkt_rx` (0x4002581a: +2 & 0x402d errors, +4 the PDU
    /// header), `r_lld_scan_process_pkt_rx_legacy_adv` (0x400246a2: the payload, AdvA first, in
    /// the buffer) and `_adv_rep` (0x40024838: +6 bits 7:0 the RSSI in dBm, through
    /// `r_rf_rssi_convert`, a sign extension). +6 bits 13:8 hold the channel
    /// (`r_lld_con_rx_channel_assess_hack` reads them). +8, +10 bits 11:0 and +12 bits 9:0 are
    /// the time of the PDU's sync word as the core's clock and fine count: `r_lld_adv_pkt_rx_
    /// connect_post` (C3 0x40015e28..ed2) and `r_lld_con_rx_sync_time_update` (0x4001a04e)
    /// subtract twice `exp_sync_pos[rate]` half-µs to get the PDU's start, a delay the library's
    /// `r_lld_core_init` takes from registers 0x90/0x94/0x98 ([`Self::sync_us`]). +14 (the
    /// resolving list entry) stays 0. `status` goes into +2 (0: received well). Returns false
    /// when no descriptor was free.
    fn receive(&mut self, sram: &mut [u8], label: u16, h: &world::ble::Heard, status: u16) -> bool {
        let Some(ptr) = self.state.as_ref().and_then(|s| s.rx_ptr) else { return false };
        let Some(desc) = self.mapped(ptr, 20, sram) else { return false };
        let link = half(sram, desc);
        let buf = half(sram, desc + 18) as u32;
        let len = h.pdu.len() - 2;
        let Some(data) = (if link & 0x8000 == 0 && buf != 0 { self.mapped(buf, len, sram) } else { None }) else {
            self.state.as_mut().unwrap().rx_dropped += 1;
            return false;
        };
        sram[data..data + len].copy_from_slice(&h.pdu[2..]);
        let hus = (h.start_us + self.sync_us()) * 2;
        let put = |sram: &mut [u8], off: usize, v: u16| sram[desc + off..desc + off + 2].copy_from_slice(&v.to_le_bytes());
        put(sram, 2, status);
        put(sram, 14, 0);
        put(sram, 4, u16::from_le_bytes([h.pdu[0], h.pdu[1]]));
        put(sram, 6, (h.rssi_dbm as u8 as u16) | ((h.channel as u16 & 0x3f) << 8));
        put(sram, 8, (hus / 625) as u16);
        put(sram, 10, ((hus / 625) >> 16) as u16 & 0xfff);
        put(sram, 12, ((624 - (hus % 625)) as u16 & 0x3ff) | (label << 11));
        put(sram, 0, link | 0x8000);
        self.state.as_mut().unwrap().rx_ptr = Some((link & 0x7fff) as u32);
        true
    }

    /// When the core timestamps a PDU on the 1M PHY after its first bit, µs: `exp_sync_pos[0]`,
    /// which the library's `r_lld_core_init` sets to ((REG 0x90 >> 8) & 0x7f) + 40 (C3 library
    /// `r_lld_core_init` +0x396..3f6, the S3 app's copy at 0x42037c6b).
    fn sync_us(&self) -> u64 { ((self.ram.read(0x90) >> 8) & 0x7f) as u64 + 40 }

    /// A connection event (control structure format 2 or 3) at `start`, cycles:
    /// - the channel: with CSA #1 (CS+22 bit 14 clear) software writes a channel into CS+22 bits
    ///   5:0 every event (`r_lld_con_evt_start_cbk`, C3 0x4001ae4e..aeae): 0 for event 0, then
    ///   the hop increment (CS+22 bits 12:8) further each event, so it is the last event's
    ///   unmapped channel, and the core adds the increment and remaps the result through the
    ///   channel map in CS+34..+38 bits 4:0 (Core v5.4 Vol 6 Part B 4.5.8.2; **inferred** from
    ///   the master's events, whose peer follows the specification); with CSA #2 software writes no
    ///   channel, so the core computes it from the event counter (CS+80, written every event at
    ///   0x4001ad2e) and the access address (CS+12, +14) (**inferred**: nothing else can);
    /// - the receive window: the event is scheduled at the window's centre less half its width
    ///   (`r_lld_con_sched_hack` +0x2a6..2dc) and CS+26 holds half the width (µs, or bit 15 |
    ///   312.5 µs units; **inferred** from that arithmetic), so the core listens from the event's
    ///   start for twice CS+26.
    fn conn(&mut self, cs: usize, label: u16, start: u64, sram: &[u8], air: &mut dyn world::ble::BleAir) -> (Conn, u64) {
        let cycles_us = L::CPU_HZ / 1_000_000;
        let hop = half(sram, cs + 22);
        let map = { let (a, b, c) = (half(sram, cs + 34), half(sram, cs + 36), half(sram, cs + 38)); [a as u8, (a >> 8) as u8, b as u8, (b >> 8) as u8, c as u8 & 0x1f] };
        let counter = half(sram, cs + 80);
        let channel = if hop & 0x4000 != 0 {
            let aa = half(sram, cs + 12) as u32 | (half(sram, cs + 14) as u32) << 16;
            world::ble::link::csa2_channel(counter, aa, &map)
        } else { world::ble::link::csa1_remap(((hop & 0x3f) + ((hop >> 8) & 0x1f)) as u8 % 37, &map) };
        let conn = |stage, master| Conn { channel, label, stage, peer_md: false, master, cs, own_md: false };
        if half(sram, cs) & 0x1f == 2 {
            // a master transmits at the event's start, the anchor
            return (conn(ConnStage::Tx, true), start);
        }
        let (from_us, to_us) = (start / cycles_us, start / cycles_us + 2 * window_us(half(sram, cs + 26)));
        air.ble_radio(from_us, to_us, false);
        match air.ble_conn_rx(channel, from_us, to_us) {
            Some(h) => {
                let due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us;
                (conn(ConnStage::Rx(h), false), due)
            }
            None => (conn(ConnStage::End, false), to_us * cycles_us),
        }
    }

    /// The other end's PDU of a connection event is in: acknowledgement, the receive descriptor,
    /// the RX interrupt (for every PDU, empty ones too: software resynchronises the anchor and
    /// refreshes the supervision timer only from descriptors). The core keeps its sequence
    /// numbers in TXRXCNTL (CS+24: SN bit 13, NESN bit 12, LASTEMPTY bit 14, whether the last PDU
    /// it sent was empty; RivieraWaves' BLE 5.0 core as `reg_em_ble_cs.h` of Atmosic's ATM22xx
    /// SDK lays it out, whose control structures are the C3's to the byte), which
    /// `r_lld_con_start` zeroes (C3 0x4001ba6c), and the transmit descriptor it is at in
    /// TXDESCPTR (CS+28), which software writes only when the connection starts: a PDU whose
    /// NESN differs from SN acknowledges the last one sent, SN flips, and if that was the
    /// descriptor at TXDESCPTR, it is marked done (software frees it from the TX interrupt,
    /// `r_lld_con_tx`) and TXDESCPTR moves to its link. A PDU sent again (SN not NESN) is stored
    /// with SN_ERR (status bit 6, `reg_em_ble_rx_desc.h`; `r_lld_con_rx` discards the bits in
    /// 0x66, C3 0x4001a214).
    fn conn_rx(&mut self, sram: &mut [u8], cs: usize, label: u16, h: &world::ble::Heard) {
        let header = h.pdu[0];
        let txrx = half(sram, cs + 24);
        let (mut sn, mut nesn) = (txrx >> 13 & 1, txrx >> 12 & 1);
        if u16::from(header >> 2 & 1) != sn {
            sn ^= 1;
            let ptr = half(sram, cs + 28) as u32;
            if txrx & 1 << 14 == 0 {
                if let Some(desc) = self.mapped(ptr, 14, sram).filter(|&d| half(sram, d) & 0x8000 == 0) {
                    let link = half(sram, desc);
                    sram[desc..desc + 2].copy_from_slice(&(link | 0x8000).to_le_bytes());
                    sram[cs + 28..cs + 30].copy_from_slice(&(link & 0x7fff).to_le_bytes());
                    self.state.as_mut().unwrap().raise(1 << 1);
                }
            }
        }
        let new = u16::from(header >> 3 & 1) == nesn;
        if new { nesn ^= 1; }
        sram[cs + 24..cs + 26].copy_from_slice(&((txrx & !(3 << 12)) | sn << 13 | nesn << 12).to_le_bytes());
        let took = self.receive(sram, label, h, if new { 0 } else { 0x40 });
        let s = self.state.as_mut().unwrap();
        if took { s.raise(1 << 2); }
    }

    /// The core's answer: the transmit descriptor at TXDESCPTR (CS+28) if software handed it
    /// over (+0 bit 15 clear: `r_lld_con_tx_prog_new_packet_hack` +0x24c), else an empty PDU; an
    /// unacknowledged descriptor is still there, so it goes again. The header is the
    /// descriptor's (LLID, MD, length; read now, software may set MD later) with the core's SN
    /// and NESN; LASTEMPTY records which it was.
    fn conn_tx_pdu(&mut self, sram: &mut [u8], cs: usize) -> Vec<u8> {
        let txrx = half(sram, cs + 24);
        let seq = ((txrx >> 13 & 1) << 3 | (txrx >> 12 & 1) << 2) as u8;
        let ptr = half(sram, cs + 28) as u32;
        let pdu = self.mapped(ptr, 14, sram).filter(|&d| half(sram, d) & 0x8000 == 0).and_then(|at| {
            let header = half(sram, at + 2);
            let len = (header >> 8) as usize;
            let data = if len == 0 { at } else { self.mapped(half(sram, at + 4) as u32, len, sram)? };
            let mut pdu = vec![(header as u8 & 0x13) | seq, len as u8];
            pdu.extend_from_slice(&sram[data..data + len]);
            Some(pdu)
        });
        let empty = pdu.is_none();
        sram[cs + 24..cs + 26].copy_from_slice(&((txrx & !(1 << 14)) | u16::from(empty) << 14).to_le_bytes());
        pdu.unwrap_or_else(|| vec![1 | seq, 0])
    }

    /// Whether an initiating event (control structure format 14: `r_lld_init_start`, C3
    /// 0x4001f484..4a0, `snez(ext) + 14`) answers `pdu`: an ADV_IND, or an ADV_DIRECT_IND to the
    /// device's address (CS+6..11), from the target at CS+44..49 with its type in CS+50 bit 0
    /// (filter policy 0, CS+20 bits 9:8), or from an entry of the filter accept list (policy 1:
    /// EM 0xc00 + 8 x i, +0 bit 15 valid, bit 14 the type, +2..7 the address; `r_lld_white_list_
    /// add`, C3 0x40020598), while software has handed over the CONNECT_IND's TX descriptor
    /// (CS+28, +0 bit 15 clear). **Inferred**: ROM takes the first error-free connectable
    /// descriptor as the answered one (`r_lld_init_process_pkt_rx`, C3 0x4001de7a), so the core
    /// must filter.
    fn init_target(&self, cs: usize, pdu: &[u8], sram: &[u8]) -> bool {
        if pdu.len() < 8 { return false }
        let kind = pdu[0] & 15;
        if kind == 1 && (pdu.len() < 14 || pdu[8..14] != sram[cs + 6..cs + 12]) { return false }
        if kind != world::ble::ADV_IND && kind != 1 { return false }
        let tx_add = (pdu[0] >> 6) & 1;
        let target = match (half(sram, cs + 20) >> 8) & 3 {
            0 => pdu[2..8] == sram[cs + 44..cs + 50] && sram[cs + 50] & 1 == tx_add,
            _ => (0..16u32).any(|i| self.mapped(0xc00 + 8 * i, 8, sram).is_some_and(|e| {
                let h = half(sram, e);
                h & 0x8000 != 0 && ((h >> 14) & 1) as u8 == tx_add && sram[e + 2..e + 8] == pdu[2..8]
            })),
        };
        let tx = half(sram, cs + 28) as u32;
        target && self.mapped(tx, 14, sram).is_some_and(|d| half(sram, d) & 0x8000 == 0)
    }

    /// The CONNECT_IND, T_IFS after the target's PDU: the header and LLData from the TX
    /// descriptor at CS+28 (+2 the header, 0x2225 | RxAdd; +4 the 22 bytes `r_lld_init_connect_
    /// req_pack` wrote, C3 0x4001eb72), InitA from CS+6 and TxAdd from CS+2 bit 7, AdvA from the
    /// advertiser. Software prepares WinOffset for a CONNECT_IND sent at the event's start (CS+30,
    /// `r_lld_init_compute_winoffset`, 0x4001d404) and reads the one sent from CS+68
    /// (0x4001e070): the core moves it on by the 1.25 ms units since the event's start, modulo
    /// the interval (CS+34) (**guess** at the rounding: the CONNECT_IND's end rounded up to
    /// 312.5 µs, as software takes it). The descriptor is marked done; no TX interrupt
    /// (`r_lld_init_frm_cbk` asserts on one, 0x4001e754).
    fn connect(&mut self, cs: usize, adv: &world::ble::Heard, event_start: u64, sram: &mut [u8], air: &mut dyn world::ble::BleAir) {
        let tx = half(sram, cs + 28) as u32;
        let Some(d) = self.mapped(tx, 14, sram) else { return };
        let header = half(sram, d + 2);
        let Some(data) = self.mapped(half(sram, d + 4) as u32, 22, sram) else { return };
        let start_us = adv.start_us + world::ble::airtime_us(adv.pdu.len()) + world::ble::T_IFS_US;
        let end_us = start_us + world::ble::airtime_us(36);
        let (t_s, end) = (event_start / Self::HALF_US_CYCLES / 625, (end_us * 2).div_ceil(625));
        let interval = half(sram, cs + 34).max(1);
        let elapsed = (end.saturating_sub(t_s)).div_ceil(4) as u16;
        let win_offset = (half(sram, cs + 30) + interval - elapsed % interval) % interval;
        sram[cs + 68..cs + 70].copy_from_slice(&win_offset.to_le_bytes());
        let mut pdu = vec![(header as u8 & 0xbf) | ((half(sram, cs + 2) >> 7) & 1) as u8 * 0x40, 34];
        pdu.extend_from_slice(&sram[cs + 6..cs + 12]);
        pdu.extend_from_slice(&adv.pdu[2..8]);
        pdu.extend_from_slice(&sram[data..data + 22]);
        pdu[22..24].copy_from_slice(&win_offset.to_le_bytes());
        air.ble_device_tx(adv.channel, &pdu, start_us);
        air.ble_radio(start_us, end_us, false);
        let link = half(sram, d);
        sram[d..d + 2].copy_from_slice(&(link | 0x8000).to_le_bytes());
        let s = self.state.as_mut().unwrap();
        s.observe(|| format!("[ble-air] hus={} channel={} type=CONNECT_IND {}", start_us * 2, adv.channel, hex(&pdu)));
    }

    pub fn service(&mut self, sram: &mut [u8], air: &mut dyn world::ble::BleAir) {
        let Some(s) = &mut self.state else { return };
        let now = s.cycles;
        if s.event.is_none() {
            if let Some(index) = s.kicks.pop_front() {
                let Some(entry) = self.mapped(index as u32 * 16, 16, sram) else {
                    self.state.as_mut().unwrap().observe(|| "[ble-error] unmapped event entry".into());
                    return;
                };
                // Inferred coarse/fine timestamp: r_sch_prog_push 0x40030f1a / 0x40030f3c / 0x40030f9e.
                let coarse = half(sram, entry + 2) as u64 | ((half(sram, entry + 4) as u64 & 0xfff) << 16);
                let target = coarse * 625 + 624u64.saturating_sub(half(sram, entry + 6) as u64);
                let delta = (target + PERIOD - now / Self::HALF_US_CYCLES % PERIOD) % PERIOD;
                // Inferred: a past target fires now, rather than after wrap; hardware question.
                let due = if delta >= PERIOD / 2 { now } else { (now / Self::HALF_US_CYCLES + delta) * Self::HALF_US_CYCLES };
                self.state.as_mut().unwrap().event = Some(Event { entry, due, activity: None });
            }
        }
        let Some(mut event) = self.state.as_mut().unwrap().event.take() else { return };
        if event.due > now {
            self.state.as_mut().unwrap().event = Some(event);
            return;
        }
        if event.activity.is_none() {
            let format = self.control_structure(event.entry, sram);
            if let Some((cs, label, f @ (2 | 3))) = format {
                let (conn, due) = self.conn(cs, label, event.due, sram, air);
                let value = (half(sram, event.entry) & !0x38) | (2 << 3);
                sram[event.entry..event.entry + 2].copy_from_slice(&value.to_le_bytes());
                let s = self.state.as_mut().unwrap();
                s.observe(|| format!("[ble-conn] hus={} link={label} {} channel={} window={} us", event.due / Self::HALF_US_CYCLES,
                    if f == 2 { "master" } else { "slave" }, conn.channel, 2 * window_us(half(sram, cs + 26))));
                event.due = due;
                event.activity = Some(Activity::Conn(conn));
                s.event = Some(event);
                return;
            } else if let Some((cs, label, f @ (8 | 9 | 14))) = format {
                let mut scan = self.scan(cs, label, f == 9, event.due, sram, air);
                if f == 14 { scan.initiating = Some(cs); }
                // the event has started (state 2): r_sch_prog_rx_isr asserts it (C3 0x40030854)
                let value = (half(sram, event.entry) & !0x38) | (2 << 3);
                sram[event.entry..event.entry + 2].copy_from_slice(&value.to_le_bytes());
                let s = self.state.as_mut().unwrap();
                s.observe(|| format!("[ble-scan] hus={} channel={} window={} us{} heard={}", event.due / Self::HALF_US_CYCLES, scan.channel,
                    (scan.end - event.due) / (L::CPU_HZ / 1_000_000), if scan.active { " active" } else { "" }, scan.rx.len()));
                event.activity = Some(Activity::Scan(scan));
            } else {
            match self.advertising(event.entry, sram) {
                Ok(advertising) => {
                    let s = self.state.as_mut().unwrap();
                    if advertising.scan_response != s.scan_response {
                        s.scan_response.clone_from(&advertising.scan_response);
                        if !s.scan_response.is_empty() {
                            let data = &advertising.scan_response[8..];
                            s.observe(|| if data.is_empty() { "[ble-config] SCAN_RSP empty".into() } else {
                                format!("[ble-config] SCAN_RSP {} data={}", ad_fields(data), hex(data))
                            });
                        }
                    }
                    // Inferred START bit4; unmasked advertising snapshot checked on C3 rev v0.3.
                    if self.ram.read(0x0c) & (1 << 4) != 0 { s.raise(1 << 4); } else { s.raw |= 1 << 4; }
                    event.activity = Some(Activity::Adv(advertising));
                }
                Err(reason) => {
                    let s = self.state.as_mut().unwrap();
                    s.observe(|| format!("[ble-error] {reason} (format {})", format.map_or(0, |f| f.2)));
                    self.complete(event.entry, 4, sram);
                    return;
                }
            }
            }
        }
        match event.activity.as_mut().unwrap() {
            Activity::Scan(_) => {
                // the PDUs whose last bit is in by now, then the window's end
                loop {
                    let Some(Activity::Scan(scan)) = event.activity.as_mut() else { unreachable!() };
                    if scan.rx.front().is_none_or(|&(at, _)| at > now) { break; }
                    let (at, h) = scan.rx.pop_front().unwrap();
                    let (label, channel, active, initiating, start) = (scan.label, scan.channel, scan.active, scan.initiating, scan.start);
                    // the coexistence arbiter may have had the radio on WiFi meanwhile
                    if !air.ble_granted(h.start_us, at / (L::CPU_HZ / 1_000_000)) { continue; }
                    if let Some(cs) = initiating {
                        // only the target's connectable PDU is reported, and answered
                        if !self.init_target(cs, &h.pdu, sram) { continue }
                        let took = self.receive(sram, label, &h, 0);
                        let s = self.state.as_mut().unwrap();
                        if took { s.raise(1 << 2); }
                        self.connect(cs, &h, start, sram, air);
                        self.complete(event.entry, 3, sram);
                        return;
                    }
                    let took = self.receive(sram, label, &h, 0);
                    let s = self.state.as_mut().unwrap();
                    s.observe(|| format!("[ble-rx] hus={} channel={channel} rssi={} {}{}", at / Self::HALF_US_CYCLES, h.rssi_dbm, world::ble::describe(&h.pdu), if took { "" } else { " (no descriptor)" }));
                    if !took { continue; }
                    // RX interrupt, bit 2: r_rwble_isr hands it to ip_funcs+0x6cc, r_sch_prog_rx_isr
                    s.raise(1 << 2);
                    if active && matches!(h.pdu[0] & 15, world::ble::ADV_IND | world::ble::ADV_SCAN_IND) {
                        // the core answers a scannable PDU with a SCAN_REQ after T_IFS; the response follows it
                        let cycles_us = L::CPU_HZ / 1_000_000;
                        let req_end = at / cycles_us + world::ble::T_IFS_US + world::ble::airtime_us(14);
                        if let Some(rsp) = air.ble_scan_request(h.peer, channel, req_end) {
                            let due = (rsp.start_us + world::ble::airtime_us(rsp.pdu.len())) * cycles_us;
                            let Some(Activity::Scan(scan)) = event.activity.as_mut() else { unreachable!() };
                            if due <= scan.end { scan.rx.push_front((due, rsp)); }
                        }
                    }
                }
                let Some(Activity::Scan(scan)) = event.activity.as_ref() else { unreachable!() };
                if scan.end <= now {
                    self.complete(event.entry, 3, sram);
                } else {
                    event.due = scan.rx.front().map_or(scan.end, |&(t, _)| t.min(scan.end));
                    self.state.as_mut().unwrap().event = Some(event);
                }
            }
            Activity::Conn(conn) => {
                let (channel, label, cs) = (conn.channel, conn.label, conn.cs);
                let cycles_us = L::CPU_HZ / 1_000_000;
                match std::mem::replace(&mut conn.stage, ConnStage::End) {
                    ConnStage::Rx(h) => {
                        if air.ble_granted(h.start_us, event.due / cycles_us) {
                            self.conn_rx(sram, cs, label, &h);
                            let s = self.state.as_mut().unwrap();
                            s.observe(|| format!("[ble-conn-rx] hus={} channel={channel} {}", event.due / Self::HALF_US_CYCLES, hex(&h.pdu)));
                            let Some(Activity::Conn(conn)) = event.activity.as_mut() else { unreachable!() };
                            conn.peer_md = h.pdu[0] & 0x10 != 0;
                            // a slave always answers; a master goes on if either side has more
                            if !conn.master || conn.peer_md || conn.own_md {
                                conn.stage = ConnStage::Tx;
                                event.due += world::ble::T_IFS_US * cycles_us;
                            }
                        } else { event.due += 1; }
                        self.state.as_mut().unwrap().event = Some(event);
                    }
                    ConnStage::Tx => {
                        let (peer_md, master) = (conn.peer_md, conn.master);
                        let pdu = self.conn_tx_pdu(sram, cs);
                        let start_us = event.due / cycles_us;
                        air.ble_conn_tx(channel, &pdu, start_us);
                        let end_us = start_us + world::ble::airtime_us(pdu.len());
                        air.ble_radio(start_us, end_us, false);
                        let s = self.state.as_mut().unwrap();
                        s.observe(|| format!("[ble-conn-tx] hus={} channel={channel} {}", event.due / Self::HALF_US_CYCLES, hex(&pdu)));
                        let s = self.state.as_mut().unwrap();
                        let Some(Activity::Conn(conn)) = event.activity.as_mut() else { unreachable!() };
                        conn.own_md = pdu[0] & 0x10 != 0;
                        if master || peer_md || pdu[0] & 0x10 != 0 {
                            // listen T_IFS after it: a master for the slave's answer, a slave for
                            // the master's next PDU
                            let at = end_us + world::ble::T_IFS_US;
                            match air.ble_conn_rx(channel, at.saturating_sub(2), at + 32) {
                                Some(h) => { event.due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us; conn.stage = ConnStage::Rx(h); }
                                None => event.due = (at + 32) * cycles_us,
                            }
                        } else { event.due = end_us * cycles_us; }
                        s.event = Some(event);
                    }
                    ConnStage::End => self.complete(event.entry, 3, sram),
                }
            }
            Activity::Adv(advertising) => {
                if let Some(h) = advertising.connect.take() {
                    // the CONNECT_IND is in: the core writes it like any PDU and ends the event;
                    // software takes it at the END interrupt (`r_lld_adv_frm_cbk` returns at
                    // once for RX, C3 0x400175be; `r_lld_adv_pkt_rx` reads it at END)
                    let label = advertising.label;
                    let took = self.receive(sram, label, &h, 0);
                    let s = self.state.as_mut().unwrap();
                    s.observe(|| format!("[ble-rx] hus={} channel={} rssi={} CONNECT_IND {}{}", event.due / Self::HALF_US_CYCLES, h.channel, h.rssi_dbm,
                        hex(&h.pdu[2..]), if took { "" } else { " (no descriptor)" }));
                    if took { s.raise(1 << 2); }
                    self.complete(event.entry, 3, sram);
                    return;
                }
                let s = self.state.as_mut().unwrap();
                if advertising.channels != 0 {
                    let channel = advertising.channels.trailing_zeros() as u8;
                    advertising.channels &= !(1 << channel);
                    let pdu = &advertising.pdu;
                    s.observe(|| {
                        let address = pdu[2..8].iter().rev().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":");
                        let kind = match pdu[0] & 15 { 0 => "ADV_IND", 2 => "ADV_NONCONN_IND", _ => "ADV_SCAN_IND" };
                        format!("[ble-air] hus={} channel={} type={} AdvA={} {} pdu={}", event.due / Self::HALF_US_CYCLES,
                            37 + channel, kind, address, ad_fields(&pdu[8..]), hex(pdu))
                    });
                    let at_us = event.due / (L::CPU_HZ / 1_000_000);
                    air.ble_device_tx(37 + channel, pdu, at_us);
                    air.ble_radio(at_us, at_us + 8 * (pdu.len() as u64 + 8) + 300, false);
                    // a connectable PDU: the core listens T_IFS after it, and takes a CONNECT_IND
                    // addressed to its AdvA (the core filters: ROM checks neither the address
                    // nor the filter policy, `r_lld_adv_pkt_rx_connect_ind`, C3 0x40016012)
                    if pdu[0] & 15 == world::ble::ADV_IND {
                        let end_us = at_us + world::ble::airtime_us(pdu.len());
                        if let Some(h) = air.ble_adv_response(37 + channel, pdu, end_us).filter(|h| h.pdu.len() == 36 && h.pdu[0] & 15 == world::ble::CONNECT_IND && h.pdu[8..14] == pdu[2..8]) {
                            event.due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * (L::CPU_HZ / 1_000_000);
                            advertising.connect = Some(h);
                            s.event = Some(event);
                            return;
                        }
                    }
                    // Model choice: 1M PHY airtime (preamble, access address, CRC) plus a
                    // 300 us silent receive window. No RX or SCAN_RSP is emitted without RX.
                    event.due += (8 * (pdu.len() as u64 + 8) + 300) * 2 * Self::HALF_US_CYCLES;
                    s.event = Some(event);
                } else {
                    self.complete(event.entry, 3, sram);
                }
            }
        }
    }

    fn complete(&mut self, entry: usize, status: u16, sram: &mut [u8]) {
        // Inferred successful ET state 3 / aborted state 4:
        // r_sch_prog_end_isr_handler supplies callback a2=(state==4).
        let value = (half(sram, entry) & !0x38) | (status << 3);
        sram[entry..entry + 2].copy_from_slice(&value.to_le_bytes());
        // Inferred END interrupt bit 5: r_rwble_isr_hack;
        // r_ip_funcs_p+0x6c0 resolves to r_sch_prog_end_isr_hack.
        self.state.as_mut().unwrap().raise(1 << 5);
    }
}

/// A window or duration field (CS+26, ET+10): µs, or with bit 15 set in 312.5 µs units.
fn window_us(w: u16) -> u64 { if w & 0x8000 != 0 { (w & 0x7fff) as u64 * 625 / 2 } else { w as u64 } }

/// The AD structures of advertising data as the observers print them.
pub fn ad_fields(data: &[u8]) -> String {
    let mut fields = crate::ble::peer::advertising_fields(data);
    for (kind, value) in crate::ble::peer::ad_structures(data) {
        match (kind, value) {
            (1, [flags]) => fields.push(format!("flags=0x{flags:02x}")),
            (0x12, [lo, hi, lo2, hi2]) => fields.push(format!("connection_interval_units={}:{}",
                u16::from_le_bytes([*lo, *hi]), u16::from_le_bytes([*lo2, *hi2]))),
            (2 | 3 | 6 | 7 | 8 | 9, _) => {},
            _ => fields.push(format!("ad_{kind:02x}={}", hex(value))),
        }
    }
    fields.join(" ")
}

impl<L: Layout> Device for BleLc<L> {
    fn read(&mut self, off: u32) -> u32 {
        let Some(s) = &self.state else { return self.ram.read(off) };
        if !self.accessible { return 0 }
        match off {
            // Inferred identity required by app r_lld_core_init.
            // Identity and feature word checked on C3 rev v0.3; subfields inferred.
            0x004 => 0x0900_1b00,
            0x008 => 0x0f22_d0b0,
            // Inferred unmasked status; snapshot bits checked on C3 rev v0.3.
            0x014 => s.raw,
            // RF status checked on C3 rev v0.3 after the guest writes zero.
            // Bit meaning and other RF states remain inferred.
            0x070 => self.ram.read(off) | 2,
            // ROM r_cali_phase_match_p searches phase fields [10:8]/[6:4]
            // and tests bit12. Successful 2/2 readback checked on C3 rev v0.3;
            // the phase acceptance rule and instantaneous completion are inferred.
            0x0f8 => {
                let v = self.ram.read(off) & !(1 << 12);
                v | (u32::from(v & 0x771 == 0x221) << 12)
            },
            // Inferred masked status, read by ROM r_rwble_isr (0x4002e8ee).
            0x010 => s.fifo.iter().fold(s.raw, |raw, entry| raw | entry) & self.ram.read(0x00c),
            // Inferred W1C readback for read/modify/write acknowledgements in r_rwble_isr.
            0x018 => 0,
            // Inferred FIFO: r_rwble_isr_hack extracts count [9:5]
            // and status [30:10], then writes bit 0 to pop. r_lld_core_init resets bit 31.
            SLEEP_CNTL => self.ram.read(off) & !(ASLEEP | 1 << 7) | if s.asleep.is_some() { ASLEEP } else { 0 },
            SLEEP_STAT => self.slept(),
            0x2d8 => (self.ram.read(off) & 0x1e) | ((s.fifo.len() as u32) << 5) | (s.fifo.front().copied().unwrap_or(0) << 10),
            _ => self.ram.read(off),
        }
    }

    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let Some(s) = &mut self.state else {
            self.ram.write(off, v);
            return WriteEffect::NONE;
        };
        if !self.accessible { return WriteEffect::NONE }
        match off {
            // r_rwip_timer_hus_set cancels by masking TIMER. The FIFO-mode ISR
            // dispatches popped entries without a mask check (ROM 0x4002e722).
            0x00c => {
                if v & TIMER == 0 {
                    s.fifo.retain(|&source| source != TIMER);
                    s.alarm = None;
                }
                // What came while it was masked becomes an entry when it is unmasked, for the ISR
                // acknowledges only what it pops. Inferred: the controller library wakes with
                // INTACK of everything and then this mask, and a half slot that begins between the
                // two must not leave the line up with nothing to pop.
                let uncovered = s.raw & v & !self.ram.read(off);
                for source in (0..32).map(|n| 1 << n).filter(|bit| uncovered & bit != 0) {
                    if !s.fifo.contains(&source) { s.fifo.push_back(source); }
                }
                self.ram.write(off, v);
            }
            0x004 | 0x008 | 0x010 | 0x014 | 0x020 => {},
            // Checked on C3 rev v0.3: guest writes 00640064, reads 00000064.
            // Width beyond the exercised low byte remains inferred.
            0x08c => self.ram.write(off, v & 0xffff),
            // Inferred index/request: r_sch_prog_ble_push_hack.
            0x100 => {
                self.ram.write(off, v);
                if v & REQUEST != 0 && s.kicks.len() < 16 { s.kicks.push_back((v & 15) as u8); }
            }
            // Inferred reset/disable completion: r_rwip_driver_init / r_rwble_hw_disable.
            // One half-microsecond latency is a model choice, not a measured hardware delay.
            0x000 => {
                self.ram.write(off, v);
                if v & REQUEST != 0 { s.reset = Some(s.cycles + Self::HALF_US_CYCLES); }
            }
            // Latch completion and 2 half-us ticks/us checked on C3 rev v0.3.
            // Atomicity and 80-cycle completion remain inferred.
            // Inferred atomic snapshot: r_rwip_time_get polls bit 31, masks 28 bits,
            // and returns 624 minus the fine register. Reads never advance time.
            0x01c => {
                if v & REQUEST != 0 {
                    self.ram.write(off, self.ram.read(off) | REQUEST);
                    s.latch = Some(s.cycles + Self::HALF_US_CYCLES);
                }
            }
            // Inferred W1C: r_rwip_timer_hus_set and r_rwble_isr.
            0x018 => s.raw &= !v,
            // RXDESCPTR: ESP-IDF's controller writes 0x1000, the first of its ten 20-byte receive
            // descriptors (`r_lld_rxdesc_check` walks them from EM 0x1000).
            0x024 => { self.ram.write(off, v); s.rx_ptr = Some(v & 0x7fff); }
            SLEEP_CNTL => {
                self.ram.write(off, v & !ASLEEP);
                if v & DEEP_SLEEP_ON != 0 && s.asleep.is_none() { s.asleep = Some(s.cycles); }
                if v & SOFT_WAKEUP != 0 && s.asleep.is_some() { self.wake(); }
            }
            SLEEP_STAT => {}
            0x2d8 => {
                self.ram.write(off, v & 0x1e);
                if v & REQUEST != 0 { s.fifo.clear(); } else if v & 1 != 0 { s.fifo.pop_front(); }
            }
            // Inferred alarm pair: r_rwip_timer_hus_set writes coarse then 624-hus.
            // Inferred: a past target fires now, rather than after wrap; hardware question.
            0x0f0 => {
                self.ram.write(off, v & 0x3ff);
                let target = (self.ram.read(0x0ec) as u64 & 0x0fff_ffff) * 625
                    + 624u64.saturating_sub((v & 0x3ff) as u64);
                let now = s.cycles / Self::HALF_US_CYCLES;
                let delta = (target + PERIOD - now % PERIOD) % PERIOD;
                s.alarm = Some(if delta >= PERIOD / 2 { s.cycles } else { (now + delta) * Self::HALF_US_CYCLES });
            }
            _ => self.ram.write(off, v),
        }
        WriteEffect::NONE
    }

    fn debug(&mut self, on: bool) { self.log = on; if let Some(s) = &mut self.state { s.pub_log = on; } }
    fn clock(&self) -> Option<ClockDomain> { self.state.as_ref().map(|_| ClockDomain::Cpu) }
    fn has_deadline(&self) -> bool { self.enabled() }
    fn next_deadline(&self) -> Option<u64> {
        let s = self.state.as_ref()?;
        let half_slot = (self.ram.read(0) & 0x100 != 0 && self.ram.read(0x0c) & 1 != 0 && s.raw & 1 == 0)
            .then(|| (s.cycles / (625 * Self::HALF_US_CYCLES) + 1) * (625 * Self::HALF_US_CYCLES));
        [s.reset, s.latch, s.alarm, half_slot, s.event.as_ref().map(|e| e.due), self.wake_due()].into_iter().flatten().min().map(|t| t.saturating_sub(s.cycles).max(1))
    }
    fn irq_sources(&self) -> u64 {
        self.state.as_ref().is_some_and(|s| s.fifo.iter().fold(s.raw, |raw, entry| raw | entry) & self.ram.read(0x00c) != 0) as u64
    }
    fn tick(&mut self, ticks: u64) {
        let Some(s) = &mut self.state else { return };
        // Inferred half-slot status bit0; init/adv snapshots checked on C3 rev v0.3.
        if self.ram.read(0) & 0x100 != 0 && s.cycles / (625 * Self::HALF_US_CYCLES) != (s.cycles + ticks) / (625 * Self::HALF_US_CYCLES) {
            if self.ram.read(0x0c) & 1 != 0 && s.raw & 1 == 0 { s.raise(1); } else { s.raw |= 1; }
        }
        s.cycles += ticks;
        if s.reset.is_some_and(|t| t <= s.cycles) {
            s.reset = None;
            s.alarm = None;
            s.event = None;
            s.kicks.clear();
            s.raw = 0;
            s.fifo.clear();
            self.ram.write(0, self.ram.read(0) & !REQUEST);
        }
        if s.latch.is_some_and(|t| t <= s.cycles) {
            // Snapshot at completion, even if the scheduler advances beyond the deadline.
            let hus = s.latch.take().unwrap() / Self::HALF_US_CYCLES;
            self.ram.write(0x01c, (hus / 625) as u32 & 0x0fff_ffff);
            self.ram.write(0x020, 624 - (hus % 625) as u32);
        }
        if s.alarm.is_some_and(|t| t <= s.cycles) {
            s.alarm = None;
            s.raise(TIMER);
        }
        if self.wake_due().is_some_and(|t| t <= self.state.as_ref().map_or(0, |s| s.cycles)) { self.wake(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct C3;
    impl Layout for C3 { const CPU_HZ: u64 = 160_000_000; const DRAM_LOW: u32 = 0x3FC8_0000; const DRAM_IN_SRAM: usize = 0x4000; }
    type BleLc = super::BleLc<C3>;
    const HALF_US_CYCLES: u64 = BleLc::HALF_US_CYCLES;
    mod bus { pub const DRAM_IN_SRAM: usize = 0x4000; }

    fn advertising_fixture() -> (BleLc, Vec<u8>) {
        let mut d = BleLc::default();
        d.enable();
        d.observe(true);
        for (i, &start) in BleLc::EM_STARTS.iter().enumerate() {
            d.write(0x204 + i as u32 * 4, (start / 4) << 18 | (0x20000 + start / 4));
        }
        let mut ram = vec![0; 0x14000];
        let base = bus::DRAM_IN_SRAM;
        for (offset, value) in [(0, 2), (2, 10), (6, 624), (8, 0x200),
            (0x400, 4), (0x41c, 0x1400), (0x426, 0xe0),
            (0x1400, 0x140e), (0x1402, 0x0900), (0x1404, 0x2c00),
            (0x140e, 0x1400), (0x1410, 0x0a04), (0x1412, 0x2400)] {
            ram[base + offset..base + offset + 2].copy_from_slice(&(value as u16).to_le_bytes());
        }
        ram[base + 0x406..base + 0x40c].copy_from_slice(&[6, 5, 4, 3, 2, 1]);
        ram[base + 0x2c00..base + 0x2c03].copy_from_slice(&[2, 1, 6]);
        ram[base + 0x2400..base + 0x2404].copy_from_slice(&[3, 9, b'x', b'y']);
        (d, ram)
    }

    #[test]
    #[ignore = "needs the ESP32-C3 mask ROM ELF fetched by CI; set ESP32SIM_ROM_DIR"]
    fn mapping_boundaries_match_rom_em_base_reg_lut() {
        let dir = std::env::var_os("ESP32SIM_ROM_DIR").expect("set ESP32SIM_ROM_DIR to the fetched mask ROM directory");
        let bytes = std::fs::read(std::path::Path::new(&dir).join("esp32c3_rev3_rom.elf")).unwrap();
        let elf = crate::elf::parse(&bytes).unwrap();
        let addr = elf.by_name["em_base_reg_lut"];
        let section = elf.sections.iter().find(|s| addr >= s.addr && (addr - s.addr) as usize + 51 * 4 <= s.data.len()).unwrap();
        let table = &section.data[(addr - section.addr) as usize..][..51 * 4];
        for (page, entry) in table.as_chunks::<4>().0.iter().enumerate() {
            let index = BleLc::EM_STARTS.partition_point(|&start| start <= page as u32 * 1024) - 1;
            assert_eq!(usize::from(entry[0]), index);
            assert_eq!(u32::from(u16::from_le_bytes([entry[2], entry[3]])), BleLc::EM_STARTS[index]);
        }
        let (mut d, ram) = advertising_fixture();
        assert!(d.mapped(0x2c00, 3, &ram).is_some());
        d.write(0x224, (0x3400 / 4) << 18 | 0x20d00);
        assert!(d.mapped(0x2c00, 3, &ram).is_none());
        d.write(0x224, 0);
        assert!(d.mapped(0x2c00, 3, &ram).is_none());
        assert!(d.mapped(0x2bfc, 8, &ram).is_none());
    }

    #[test]
    fn descriptor_chain_maps_address_data_and_conditional_scan_response() {
        let (mut d, mut ram) = advertising_fixture();
        let et = bus::DRAM_IN_SRAM;
        let a = d.advertising(et, &ram).unwrap();
        assert_eq!(a.pdu, [0, 9, 6, 5, 4, 3, 2, 1, 2, 1, 6]);
        assert_eq!(&a.scan_response[8..], &[3, 9, b'x', b'y']);
        assert_eq!(a.channels, 7);
        ram[et + 0x1403] = 38;
        assert!(d.advertising(et, &ram).is_err());
        ram[et + 0x1403] = 9;
        // An unmapped region must not fall back to the preceding mapping.
        d.write(0x224, 0);
        assert!(d.advertising(et, &ram).is_err());
        assert!(d.mapped(0x2bff, 2, &ram).is_none());
        assert!(d.mapped(u32::MAX, usize::MAX, &ram).is_none());
    }

    #[test]
    fn channels_run_in_time_then_completion_is_masked_and_acknowledged() {
        let (mut d, mut ram) = advertising_fixture();
        d.write(0x100, REQUEST);
        d.service(&mut ram, &mut world::ble::NoAir);
        assert!(d.take_observation().is_none());
        d.tick(10 * 625 * HALF_US_CYCLES - 1);
        d.service(&mut ram, &mut world::ble::NoAir);
        assert!(d.take_observation().is_none());
        d.tick(1);
        d.service(&mut ram, &mut world::ble::NoAir);
        assert!(d.take_observation().unwrap().starts_with("[ble-config] SCAN_RSP name=\"xy\""));
        let first = d.take_observation().unwrap();
        assert!(first.contains("hus=6250 channel=37 type=ADV_IND AdvA=01:02:03:04:05:06"));
        for channel in [38, 39] {
            let delta = d.next_deadline().unwrap();
            d.tick(delta - 1);
            d.service(&mut ram, &mut world::ble::NoAir);
            assert!(d.take_observation().is_none());
            d.tick(1);
            d.service(&mut ram, &mut world::ble::NoAir);
            assert!(d.take_observation().unwrap().contains(&format!("channel={channel} type=ADV_IND")));
        }
        assert_eq!(d.irq_sources(), 0);
        d.tick(d.next_deadline().unwrap());
        d.service(&mut ram, &mut world::ble::NoAir);
        assert_eq!((half(&ram, bus::DRAM_IN_SRAM) >> 3) & 7, 3);
        assert_eq!(d.read(0x10), 0);
        d.write(0xc, 1 << 5);
        assert_eq!(d.read(0x10), 1 << 5);
        assert_eq!(d.irq_sources(), 1);
        assert_eq!(d.read(0x2d8), (1 << 5) | (1 << 15));
        d.write(0x18, 1 << 5);
        d.write(0x2d8, 1);
        assert_eq!(d.irq_sources(), 0);
        assert_eq!(d.read(0x2d8), 0);
        assert!(d.take_observation().is_none());
        assert_eq!(d.next_deadline(), None);
    }

    #[test]
    fn channel_map_reset_and_bad_descriptor_do_not_transmit_extra_packets() {
        for map in 0..8 {
            let (mut d, mut ram) = advertising_fixture();
            ram[bus::DRAM_IN_SRAM + 0x426] = map << 5;
            d.write(0x100, REQUEST);
            d.service(&mut ram, &mut world::ble::NoAir);
            for _ in 0..4 {
                if let Some(delta) = d.next_deadline() { d.tick(delta); d.service(&mut ram, &mut world::ble::NoAir); }
            }
            let mut emitted = Vec::new();
            while let Some(line) = d.take_observation() {
                if line.starts_with("[ble-air]") { emitted.push(line); }
            }
            let channels: Vec<_> = (0..3).filter(|ch| map & (1 << ch) != 0).map(|ch| ch + 37).collect();
            assert_eq!(emitted.len(), channels.len());
            for (line, channel) in emitted.iter().zip(channels) { assert!(line.contains(&format!("channel={channel}"))); }
        }
        let (mut d, mut ram) = advertising_fixture();
        d.write(0x100, REQUEST);
        d.service(&mut ram, &mut world::ble::NoAir);
        d.write(0, REQUEST);
        d.tick(1_000_000);
        d.service(&mut ram, &mut world::ble::NoAir);
        assert!(d.take_observation().is_none());
        ram[bus::DRAM_IN_SRAM + 0x1403] = 255;
        d.write(0x100, REQUEST);
        d.service(&mut ram, &mut world::ble::NoAir);
        assert!(d.take_observation().unwrap().starts_with("[ble-error]"));
        assert_eq!((half(&ram, bus::DRAM_IN_SRAM) >> 3) & 7, 4);
    }


    /// A central on the air for the connection tests: it sends `pdus` in turn, one per window
    /// asked, 40 µs into it, and records what the device sends.
    struct Central { pdus: Vec<Vec<u8>>, sent: Vec<(u8, Vec<u8>, u64)>, asked: Vec<(u8, u64, u64)> }
    impl world::ble::BleAir for Central {
        fn ble_heard(&mut self, _: u8, _: u64, _: u64) -> Vec<world::ble::Heard> { Vec::new() }
        fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<world::ble::Heard> { None }
        fn ble_device_tx(&mut self, _: u8, _: &[u8], _: u64) {}
        fn ble_conn_rx(&mut self, channel: u8, from_us: u64, to_us: u64) -> Option<world::ble::Heard> {
            self.asked.push((channel, from_us, to_us));
            if self.pdus.is_empty() || to_us - from_us < 40 { return None }
            Some(world::ble::Heard { pdu: self.pdus.remove(0), channel, start_us: from_us + 40, rssi_dbm: -50, peer: usize::MAX })
        }
        fn ble_conn_tx(&mut self, channel: u8, pdu: &[u8], start_us: u64) { self.sent.push((channel, pdu.to_vec(), start_us)); }
    }

    /// A slave connection event (format 3): the master's PDU goes into a receive descriptor with
    /// RX, the answer is the TX descriptor software handed over, with the core's SN/NESN, and the
    /// master's acknowledgement in the next event marks it done with TX.
    #[test]
    fn a_slave_connection_event_answers_with_the_tx_descriptor_and_takes_its_acknowledgement() {
        let mut d = BleLc::default();
        d.enable();
        for (i, &start) in BleLc::EM_STARTS.iter().enumerate() { d.write(0x204 + i as u32 * 4, (start / 4) << 18 | (0x20000 + start / 4)); }
        d.write(0x24, 0x1000);
        d.write(0x0c, 0x26);
        let mut ram = vec![0u8; 0x14000];
        let base = bus::DRAM_IN_SRAM;
        let put = |ram: &mut Vec<u8>, off: usize, v: u16| ram[base + off..base + off + 2].copy_from_slice(&v.to_le_bytes());
        // the event table entry: at slot 10, the control structure at EM 0x400
        for (off, v) in [(0, 2), (2, 10), (6, 624), (8, 0x200)] { put(&mut ram, off, v); }
        // CS: format 3, access address, CSA #1 with last unmapped channel 2 and hop 7 (unmapped 9),
        // half window 100 µs, TX descriptors from 0x1400, all channels but 9 (remapped: 9 mod 36
        // = channel 10), counter 0
        for (off, v) in [(0, 3), (12, 0x4129), (14, 0x7176), (22, 0x8000 | 7 << 8 | 2), (26, 100), (28, 0x1400),
                         (34, 0xfdff), (36, 0xffff), (38, 0x1f), (80, 0)] { put(&mut ram, 0x400 + off, v); }
        // two TX descriptors in a ring: the first handed over (LLID start, 4 bytes at 0x2400)
        for (off, v) in [(0x1400, 0x140e), (0x1402, 0x0402), (0x1404, 0x2400), (0x140e, 0x8000 | 0x1400)] { put(&mut ram, off, v); }
        ram[base + 0x2400..base + 0x2404].copy_from_slice(&[0, 0, 4, 0]);
        // a receive descriptor (its own successor) with its buffer at 0x2c00
        for (off, v) in [(0x1000, 0x1000), (0x1012, 0x2c00)] { put(&mut ram, off, v); }
        let mut air = Central { pdus: vec![vec![0x01, 0], vec![0x0d, 0]], sent: Vec::new(), asked: Vec::new() };
        d.write(0x100, REQUEST);
        for _ in 0..8 {
            d.service(&mut ram, &mut air);
            if let Some(t) = d.next_deadline() { d.tick(t); }
        }
        // the window: from the event's start (slot 10) for twice CS+26, on the remapped channel
        assert_eq!(air.asked[0], (10, 6250 / 2, 6250 / 2 + 200));
        assert_eq!(air.sent.len(), 1);
        let (ch, pdu, at) = &air.sent[0];
        assert_eq!((*ch, at), (10, &(6250 / 2 + 40 + 80 + 150)), "T_IFS after the master's empty PDU");
        assert_eq!(pdu, &vec![0x02 | 0x04, 4, 0, 0, 4, 0], "LLID start, NESN 1 (the master's PDU was new), SN 0");
        assert_eq!(half(&ram, base + 0x1000) & 0x8000, 0x8000, "the master's PDU is in a descriptor");
        assert_eq!(half(&ram, base + 0x1004), 0x0001);
        assert_eq!(half(&ram, base + 0x1400) & 0x8000, 0, "not acknowledged yet");
        assert_eq!((half(&ram, base) >> 3) & 7, 3, "the event ended");
        // the next event: the master's NESN 1 acknowledges; the descriptor is done, TX is raised
        let s = d.state.as_mut().unwrap();
        s.fifo.clear(); s.raw = 0;
        put(&mut ram, 0x400 + 80, 1);
        put(&mut ram, 0x1000, 0x1000);
        put(&mut ram, 2, 20);
        put(&mut ram, 0, 2);
        d.write(0x100, REQUEST);
        for _ in 0..8 {
            d.service(&mut ram, &mut air);
            if let Some(t) = d.next_deadline() { d.tick(t); }
        }
        assert_eq!(half(&ram, base + 0x1400) & 0x8000, 0x8000, "acknowledged: done");
        assert_ne!(d.state.as_ref().unwrap().raw & 2, 0, "TX");
        let (_, pdu, _) = &air.sent[1];
        assert_eq!(pdu, &vec![0x01 | 0x08, 0], "an empty PDU with SN 1: the next descriptor is software's");
    }

    #[test]
    fn latch_is_atomic_and_wraps_in_modeled_time() {
        let mut d = BleLc::default();
        d.enable();
        for hus in [0, 623, 624, 625, PERIOD - 1, PERIOD, PERIOD + 625] {
            d.state.as_mut().unwrap().cycles = hus * HALF_US_CYCLES;
            d.write(0x01c, REQUEST);
            for _ in 0..10 { assert_ne!(d.read(0x01c) & REQUEST, 0); }
            d.tick(HALF_US_CYCLES - 1);
            assert_ne!(d.read(0x01c) & REQUEST, 0);
            d.tick(1);
            let snapshot = (d.read(0x01c), d.read(0x020));
            assert_eq!(snapshot, (((hus + 1) / 625) as u32 & 0x0fff_ffff, 624 - ((hus + 1) % 625) as u32));
            d.tick(1000);
            assert_eq!(snapshot, (d.read(0x01c), d.read(0x020)));
        }
    }

    #[test]
    fn reset_completes_without_polling_and_cancels_alarm() {
        let mut d = BleLc::default();
        d.enable();
        for control in [0x100, 0] {
            d.write(0x0ec, 10);
            d.write(0x0f0, 624);
            d.write(0, REQUEST | control);
            d.tick(HALF_US_CYCLES - 1);
            assert_eq!(d.read(0), REQUEST | control);
            d.tick(1);
            assert_eq!(d.read(0), control);
            assert_eq!(d.read(4), 0x0900_1b00);
            d.tick(1_000_000);
            assert_eq!(d.state.as_ref().unwrap().raw, u32::from(control & 0x100 != 0));
        }
    }

    #[test]
    fn alarm_mask_ack_rearm_and_wrap() {
        let mut d = BleLc::default();
        d.enable();
        for now in [0, PERIOD - 2, PERIOD + 10] {
            d.state.as_mut().unwrap().cycles = now * HALF_US_CYCLES;
            let target = (now + 3) % PERIOD;
            d.write(0x00c, 0);
            d.write(0x0ec, (target / 625) as u32);
            d.write(0x0f0, 624 - (target % 625) as u32);
            assert_eq!(d.next_deadline(), Some(3 * HALF_US_CYCLES));
            d.tick(3 * HALF_US_CYCLES - 1);
            assert_eq!(d.state.as_ref().unwrap().raw, 0);
            d.tick(1);
            assert_eq!(d.state.as_ref().unwrap().raw, TIMER);
            assert_eq!(d.irq_sources(), 0);
            d.write(0x00c, TIMER);
            assert_eq!(d.read(0x010), TIMER);
            assert_eq!(d.irq_sources(), 1);
            assert_eq!(d.read(0x2d8), (TIMER << 10) | (1 << 5));
            d.write(0x2d8, 1);
            assert_eq!(d.read(0x2d8), 0);
            d.write(0x018, 1);
            assert_eq!(d.irq_sources(), 1);
            d.write(0x018, TIMER);
            assert_eq!(d.irq_sources(), 0);
            d.tick(10_000);
            assert_eq!(d.read(0x010), 0);
        }
    }

    #[test]
    fn event_fine_timestamp_and_past_due_event() {
        for (now, fine, due) in [(0, 400, 6474), (7000, 400, 7000)] {
            let (mut d, mut ram) = advertising_fixture();
            ram[bus::DRAM_IN_SRAM + 6..bus::DRAM_IN_SRAM + 8].copy_from_slice(&(fine as u16).to_le_bytes());
            d.tick(now * HALF_US_CYCLES);
            d.write(0x100, REQUEST);
            d.service(&mut ram, &mut world::ble::NoAir);
            if now < due {
                assert!(d.take_observation().is_none());
                assert_eq!(d.next_deadline(), Some((due - now) * HALF_US_CYCLES));
                d.tick((due - now) * HALF_US_CYCLES - 1);
                d.service(&mut ram, &mut world::ble::NoAir);
                assert!(d.take_observation().is_none());
                d.tick(1);
                d.service(&mut ram, &mut world::ble::NoAir);
            }
            assert!(d.take_observation().unwrap().starts_with("[ble-config]"));
            assert!(d.take_observation().unwrap().contains(&format!("hus={due} channel=37")));
        }
    }

    #[test]
    fn past_due_alarm_is_due_now_not_after_wrap() {
        let mut d = BleLc::default(); d.enable();
        d.tick(1000 * HALF_US_CYCLES);
        d.write(0xc, TIMER);
        d.write(0xec, 1); d.write(0xf0, 624);
        assert_eq!(d.next_deadline(), Some(1));
        d.tick(0);
        assert_eq!(d.read(0x10), TIMER);
    }

    #[test]
    fn each_completed_event_retains_an_end_and_cancelled_timer_stays_out() {
        let (mut d, mut ram) = advertising_fixture();
        let base = bus::DRAM_IN_SRAM;
        ram.copy_within(base..base + 16, base + 16);
        ram[base + 0x426] = 0; // No channels: complete both ETs without an intervening ISR.
        d.write(0xc, TIMER | (1 << 5));
        d.write(0xec, 0); d.write(0xf0, 624);
        d.tick(1);
        assert_eq!(d.read(0x2d8) >> 10, TIMER);
        d.write(0xc, 1 << 5); // r_rwip_timer_hus_set's cancellation, no FIFO pop.
        d.write(0x100, REQUEST); d.write(0x100, REQUEST | 1);
        d.tick(10 * 625 * HALF_US_CYCLES);
        d.service(&mut ram, &mut world::ble::NoAir); d.service(&mut ram, &mut world::ble::NoAir);
        for pending in [2, 1] {
            assert_eq!((d.read(0x2d8) >> 5) & 31, pending);
            assert_eq!(d.read(0x2d8) >> 10, 1 << 5);
            assert_eq!(d.irq_sources(), 1);
            // The ROM pops before dispatch and acknowledges the completed source.
            d.write(0x2d8, 1); d.write(0x18, 1 << 5);
        }
        assert_eq!(d.read(0x2d8), 0); assert_eq!(d.irq_sources(), 0);
        for entry in [base, base + 16] { assert_eq!((half(&ram, entry) >> 3) & 7, 3); }
    }

    /// As `r_rwip_sleep`, `r_rf_sleep` and `btdm_wakeup_request` drive it.
    #[test]
    fn a_sleep_lasts_the_programmed_low_power_cycles_or_until_a_soft_wakeup() {
        let mut d = BleLc::default(); d.enable();
        let ms = C3::CPU_HZ / 1000;
        d.lp_hz = lp_clock_hz(40, 1 << 26);                     // bt.c: the crystal over 40
        d.write(SLEEP + 4, 5000);                               // 5 ms of it
        d.write(0x0c, 1 << 3);
        d.write(SLEEP, 0x47);
        assert_ne!(d.read(SLEEP) & 1 << 15, 0, "asleep");
        d.tick(2 * ms);
        assert_eq!((d.read(SLEEP + 8), d.irq_sources()), (2000, 0));
        assert_eq!(d.next_deadline(), Some(3 * ms));
        d.tick(3 * ms);
        assert_eq!((d.read(SLEEP) & (1 << 15 | 1 << 2), d.read(SLEEP + 8), d.irq_sources()), (0, 5000, 1));
        d.write(0x2d8, 1); d.write(0x18, 1 << 3);
        assert_eq!(d.irq_sources(), 0);
        d.write(SLEEP, 0x47);
        d.tick(ms);
        d.write(SLEEP, 0x47 | 1 << 4);
        assert_eq!((d.read(SLEEP) & 1 << 15, d.read(SLEEP + 8), d.irq_sources()), (0, 1000, 1));
    }

    #[test]
    fn half_slot_deadline_and_ack_are_chunk_independent() {
        let mut d = BleLc::default(); d.enable();
        d.write(0, 0x100); d.write(0xc, 1);
        assert_eq!(d.next_deadline(), Some(50_000));
        d.tick(49_999); assert_eq!(d.read(0x14), 0);
        assert_eq!(d.next_deadline(), Some(1));
        d.tick(1); assert_eq!(d.read(0x14), 1); assert_eq!(d.irq_sources(), 1);
        assert_eq!(d.next_deadline(), None);
        d.write(0x2d8, 1); d.write(0x18, 1);
        assert_eq!(d.next_deadline(), Some(50_000));
        d.tick(50_000); assert_eq!(d.read(0x14), 1);
    }

    /// The controller library's way out of modem sleep: INTACK of everything, then the mask.
    #[test]
    fn a_half_slot_that_begins_while_masked_is_there_to_pop_once_unmasked() {
        let mut d = BleLc::default(); d.enable();
        d.write(0, 0x100); d.write(0xc, 1 << 3);
        d.write(0x18, !0);
        d.tick(50_000);
        assert_eq!((d.read(0x14), d.read(0x2d8), d.irq_sources()), (1, 0, 0), "masked");
        d.write(0xc, 1 | 1 << 3);
        assert_eq!((d.read(0x2d8), d.irq_sources()), (1 << 10 | 1 << 5, 1));
        d.write(0xc, 0x60_0009);
        assert_eq!(d.read(0x2d8) >> 5 & 31, 1, "once");
        d.write(0x2d8, 1); d.write(0x18, 1);
        assert_eq!((d.read(0x2d8), d.irq_sources()), (0, 0));
    }
}
