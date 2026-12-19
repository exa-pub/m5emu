//! The classic ESP32's Bluetooth baseband core at 0x3FF7_1000: RivieraWaves' dual-mode BT/BLE 4.2
//! IP, the BR/EDR half's registers from 0x000 and the BLE half's from 0x200, both working out of
//! the exchange memory at 0x3FFB_0000 (`SOC_MEM_BT_EM_START`, ESP-IDF v5.5
//! components/bt/include/esp32/include/esp_bt.h). Espressif never documented it; what is here
//! comes from the ESP32 rev 3 mask ROM, whose link layers (`r_ld_*` for BR/EDR, `r_lld_*` for
//! BLE, `r_ea_*` the event arbiter both share) drive it, and from ESP-IDF's controller library.
//! Addresses below are the ROM's (`esp32_rev300_rom.elf`).
//!
//! What is modelled:
//! - identity: VERSION reads 0x0800_0B00 (`r_ld_reset` 0x4003c724 asserts it, "ld.c line 343")
//!   and the BLE half's 0x0800_0900 (`r_lld_core_reset` 0x40048a9f, line 0x121);
//! - the resets in RWBTCNTL bits 31 and 30, which `r_ld_reset` sets and polls until they clear
//!   (0x4003c74b..c798): done at once here;
//! - the native clock (`r_ea_time_get_halfslot_rounded` 0x40015894, `_slot_rounded` 0x400158d4):
//!   writing bit 31 of SLOTCLK (+0x1c) samples it, the ROM waits for the bit to clear and takes
//!   CLKN (bits 27..0, 312.5 µs half slots) and FINETIMECNT (+0x20, the half microseconds left in
//!   the half slot, 624 down to 0). The BLE half has the same pair at +0x21c / +0x220
//!   (`r_rwble_reset` 0x40054cf5, `r_rwip_check_wakeup_boundary` 0x400558ff);
//! - the interrupt controller of each half: INTCNTL (+0x0c / +0x20c) masks, INTSTAT (+0x10 /
//!   +0x210) shows the masked bits, INTRAWSTAT (+0x14 / +0x214) the raw ones, INTACK (+0x18 /
//!   +0x218) clears (`r_rwbt_isr` 0x40055248, `r_rwble_isr` 0x40054e08). The BR/EDR half is
//!   source 6 (`ETS_RWBT_INTR_SOURCE`), the BLE half source 7 (`ETS_RWBLE_INTR_SOURCE`, ESP-IDF
//!   v5.5 soc/esp32/include/soc/interrupts.h);
//! - the event arbiter's timer: `ea_prog_timer` (0x40014f88) writes a target in 625 µs slots to
//!   +0xb8 and unmasks bit 9; the interrupt (bit 9, `r_ea_finetimer_isr`) comes when the slot
//!   counter (CLKN / 2) reaches it;
//! - the software interrupt: RWBTCNTL bit 28 raises bit 16 (`r_ea_finetimer_isr` 0x400156ac
//!   sets it; `r_rwbt_isr` hands bit 16 to `r_ea_sw_isr`);
//! - the clock interrupt, bit 0, at every half slot (unmasked only while waking up:
//!   `r_rwbt_sleep_wakeup` 0x400558b6 enables it alone, `r_rwbt_sleep_wakeup_end` restores the
//!   usual mask 0x3c802);
//! - deep sleep (modem sleep): `r_rwbt_sleep_enter` (0x400557a4) puts the duration in low-power
//!   clock cycles into DEEPSLWKUP (+0x34) and unmasks only bit 2; the controller library then sets
//!   DEEPSLCNTL (+0x30) bits 0..2 and waits for bit 15, "asleep" (ESP-IDF v5.5 libbtdm_app
//!   `r_rw_schedule`, IDF v3.3 the same loop). DEEPSLSTAT (+0x38) counts the cycles slept;
//!   `btdm_wakeup_request` sets bit 4 to wake early. At the wake-up bits 2, 4 and 15 clear and
//!   bit 2 of the interrupts rises (`r_rwbt_isr` → `r_rwip_wakeup`). The low-power clock is
//!   DPORT_BT_LPCK_DIV_FRAC's source over DPORT_BT_LPCK_DIV_INT + 1 (ESP-IDF v5.5
//!   soc/esp32/register/soc/dport_reg.h; `btdm_lpclk_select_src`, `btdm_lpclk_set_div`).
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

/// Exchange memory: where the core's event table, control structures and buffers live.
pub const EM_BASE: u32 = 0x3FFB_0000;
/// Device cycles (240 MHz) per half microsecond, the unit of the fine counters.
pub const HUS_CYCLES: u64 = crate::periph::CPU_HZ / 2_000_000;
/// One half slot (312.5 µs) in half microseconds.
const HALF_SLOT_HUS: u64 = 625;
/// The native clock counts 28 bits of half slots.
const CLKN_MASK: u64 = (1 << 28) - 1;

// the BR/EDR half
const RWBTCNTL: u32 = 0x000;
const BT_VERSION: u32 = 0x004;
const BT_INTCNTL: u32 = 0x00c;
const BT_INTSTAT: u32 = 0x010;
const BT_INTRAWSTAT: u32 = 0x014;
const BT_INTACK: u32 = 0x018;
const BT_SLOTCLK: u32 = 0x01c;
const BT_FINETIMECNT: u32 = 0x020;
const BT_DEEPSLCNTL: u32 = 0x030;
const BT_DEEPSLWKUP: u32 = 0x034;
const BT_DEEPSLSTAT: u32 = 0x038;
const BT_GROSSTIMTGT: u32 = 0x0b4;
const BT_FINETIMTGT: u32 = 0x0b8;
// the BLE half
const RWBLECNTL: u32 = 0x200;
const BLE_VERSION: u32 = 0x204;
const BLE_INTCNTL: u32 = 0x20c;
const BLE_INTSTAT: u32 = 0x210;
const BLE_INTRAWSTAT: u32 = 0x214;
const BLE_INTACK: u32 = 0x218;
const BLE_SLOTCLK: u32 = 0x21c;
const BLE_FINETIMECNT: u32 = 0x220;
const BLE_BDADDRL: u32 = 0x224;
const BLE_BDADDRU: u32 = 0x228;
const BLE_RXDESCPTR: u32 = 0x22c;
const BLE_ADVCHMAP: u32 = 0x290;
const BLE_ADVTIM: u32 = 0x2a0;

/// BR/EDR interrupt bits (`r_rwbt_isr`)
pub const BT_CLKN: u32 = 1 << 0;
pub const BT_SLP: u32 = 1 << 2;
pub const BT_FINETGT: u32 = 1 << 9;
pub const BT_GROSSTGT: u32 = 1 << 10;
pub const BT_SW: u32 = 1 << 16;
/// BLE interrupt bits (`r_rwble_isr`): 1 RX (`r_lld_evt_rx_isr`), 3 end of event (`r_lld_evt_end_isr`)
pub const BLE_RX: u32 = 1 << 1;
pub const BLE_EVENT: u32 = 1 << 3;

fn adv_kind(header: u8) -> &'static str {
    match header & 15 { 0 => "ADV_IND", 1 => "ADV_DIRECT_IND", 2 => "ADV_NONCONN_IND", 6 => "ADV_SCAN_IND", _ => "?" }
}

#[derive(emu_snap::Snap)]
pub struct BtCore {
    ram: RegRam,
    state: Option<Box<State>>,
    /// `--debug rwbt`: print every register access
    log: bool,
    /// `--debug ble`: print what goes on the air (kept until the core is enabled)
    air_log: bool,
}

impl Default for BtCore {
    fn default() -> Self { BtCore { ram: RegRam::new(), state: None, log: false, air_log: false } }
}

#[derive(Default, emu_snap::Snap)]
struct State {
    /// device time, cycles at 240 MHz since boot
    cycles: u64,
    bt_raw: u32,
    ble_raw: u32,
    /// the cycle the event arbiter's timer fires, while armed
    fine_target: Option<u64>,
    /// in deep sleep since this cycle
    asleep: Option<u64>,
    /// the low-power clock in Hz, as DPORT selects it
    lp_hz: u64,
    /// a slot began whose event table entry the core has to look at
    slot_due: Option<u64>,
    /// the BLE event in progress
    event: Option<Event>,
    /// `--debug ble`: print what goes on the air
    air_log: bool,
    /// the scan response last seen in an advertiser's descriptor chain, for the log
    scan_response: Vec<u8>,
    /// advertising PDUs sent, PDUs received in scan windows
    pub adv_sent: u64,
    pub received: u64,
    /// the receive descriptor the core fills next (EM offset); RXDESCPTR (+0x22c) sets it
    rx_ptr: Option<usize>,
    /// the channel each scanning control structure listened on last
    scan_channel: std::collections::BTreeMap<usize, u8>,
    /// the gross timer: the cycle its interrupt (bit 10) is due
    gross_target: Option<u64>,
}

/// A scan window on one channel.
#[derive(emu_snap::Snap)]
struct Scan {
    channel: u8,
    /// the control structure's link label (CS+4 bits 4..0), copied into each receive descriptor
    label: u16,
    /// RX interrupt after this many PDUs (CS+4 bits 15..12)
    threshold: u16,
    /// a SCAN_REQ goes out for scannable PDUs (format 9)
    active: bool,
    rx: std::collections::VecDeque<(u64, world::ble::Heard)>,
    received: u16,
    end: u64,
}

/// A BLE event the core runs from an event table entry.
#[derive(emu_snap::Snap)]
struct Event {
    /// the event table entry and the control structure (EM offsets)
    et: usize,
    cs: usize,
    /// the next step is due at this cycle
    due: u64,
    activity: Activity,
}

#[derive(emu_snap::Snap)]
enum Activity {
    /// advertising PDUs still to send, one per channel, `gap` cycles apart
    Adv { pdu: Vec<u8>, channels: Vec<u8>, gap: u64 },
    /// a scan window: what arrives in it in time order (the cycle its last bit is in), its end
    Scan(Scan),
    /// the event is over at `due`
    End,
}

/// The low-power clock of the core from DPORT_BT_LPCK_DIV_INT (+0xd4) and _FRAC (+0xd8): the
/// source the select bits name (27 the 32 kHz crystal, 26 the main crystal, 25 the 8 MHz
/// oscillator, 24 the RTC slow clock) over the integer divider + 1. The fractional part (DIV_A,
/// DIV_B) is not modelled: ESP-IDF's `btdm_lpclk_select_src` clears it.
pub fn lp_clock_hz(div_int: u32, div_frac: u32, rtc_slow_hz: u64) -> u64 {
    let src = if div_frac & (1 << 27) != 0 { 32_768 }
        else if div_frac & (1 << 26) != 0 { 40_000_000 }
        else if div_frac & (1 << 24) != 0 { rtc_slow_hz }
        else { 8_000_000 };
    (src / (u64::from(div_int & 0xfff) + 1)).max(1)
}

impl BtCore {
    pub fn enabled(&self) -> bool { self.state.is_some() }
    /// Start the core with its clock at `cycles` of device time (time since boot).
    pub fn enable_at(&mut self, cycles: u64) {
        self.state = Some(Box::new(State { cycles, lp_hz: lp_clock_hz(255, 0x0200_1001, 150_000), air_log: self.air_log, ..State::default() }));
    }
    fn hus(&self) -> u64 { self.state.as_ref().map_or(0, |s| s.cycles / HUS_CYCLES) }
    /// CLKN: the native clock in half slots.
    pub fn clkn(&self) -> u64 { (self.hus() / HALF_SLOT_HUS) & CLKN_MASK }
    fn fine(&self) -> u32 { (HALF_SLOT_HUS - 1 - self.hus() % HALF_SLOT_HUS) as u32 }
    /// The cycle the slot counter (CLKN / 2) next reaches `slot` (27 bits, wrapping).
    fn slot_due(&self, slot: u64) -> u64 {
        let s = self.state.as_ref().unwrap();
        let slot_cycles = 2 * HALF_SLOT_HUS * HUS_CYCLES;
        let now_slot = s.cycles / slot_cycles;
        let delta = slot.wrapping_sub(now_slot) & ((1 << 27) - 1);
        // a target in the past (more than half the counter away) is due at once
        if delta == 0 || delta >= 1 << 26 { s.cycles } else { (now_slot + delta) * slot_cycles }
    }
    /// Tell the core its low-power clock (DPORT's divider registers).
    pub fn set_lp_clock(&mut self, hz: u64) { if let Some(s) = &mut self.state { s.lp_hz = hz.max(1); } }
    /// Low-power cycles slept so far.
    fn slept(&self) -> u32 {
        let s = self.state.as_ref().unwrap();
        s.asleep.map_or(0, |t| ((s.cycles - t) as u128 * s.lp_hz as u128 / crate::periph::CPU_HZ as u128) as u32)
    }
    /// The cycle the core wakes from deep sleep by its timer.
    fn wake_due(&self) -> Option<u64> {
        let s = self.state.as_ref()?;
        let t = s.asleep?;
        let cycles = (u128::from(self.ram.read(BT_DEEPSLWKUP)) * crate::periph::CPU_HZ as u128).div_ceil(s.lp_hz as u128);
        Some(t + cycles.min(u64::MAX as u128 / 2) as u64)
    }
    fn wake(&mut self) {
        let slept = self.slept();
        self.ram.write(BT_DEEPSLSTAT, slept);
        let v = self.ram.read(BT_DEEPSLCNTL);
        self.ram.write(BT_DEEPSLCNTL, v & !((1 << 2) | (1 << 4) | (1 << 15)));
        let s = self.state.as_mut().unwrap();
        s.asleep = None;
        s.bt_raw |= BT_SLP;
    }
    /// The next half-slot boundary, while the clock interrupt is unmasked.
    fn clkn_due(&self) -> Option<u64> {
        let s = self.state.as_ref()?;
        let half_slot = HALF_SLOT_HUS * HUS_CYCLES;
        (self.ram.read(BT_INTCNTL) & BT_CLKN != 0 && s.bt_raw & BT_CLKN == 0).then(|| (s.cycles / half_slot + 1) * half_slot)
    }
    /// The BLE half takes part: enabled (RWBLECNTL bit 8, which `r_lld_core_reset` clears and the
    /// controller sets once it is configured) and awake.
    fn ble_active(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.asleep.is_none()) && self.ram.read(RWBLECNTL) & (1 << 8) != 0
    }
    /// The start of the next slot, while the BLE half looks at the event table.
    fn slot_boundary_due(&self) -> Option<u64> {
        let s = self.state.as_ref()?;
        let slot = 2 * HALF_SLOT_HUS * HUS_CYCLES;
        (self.ble_active() && s.event.is_none()).then(|| (s.cycles / slot + 1) * slot)
    }
    /// Whether the bus has to call [`BtCore::service`] now.
    pub fn wants_service(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.slot_due.is_some() || s.event.as_ref().is_some_and(|e| e.due <= s.cycles))
    }
    /// `--debug ble`: print what the core sends and receives.
    pub fn set_air_log(&mut self, on: bool) { self.air_log = on; if let Some(s) = &mut self.state { s.air_log = on; } }
    /// Advertising PDUs the core has sent.
    pub fn adv_sent(&self) -> u64 { self.state.as_ref().map_or(0, |s| s.adv_sent) }
    /// PDUs the core has received in scan windows.
    pub fn received(&self) -> u64 { self.state.as_ref().map_or(0, |s| s.received) }
    /// The core's work in exchange memory (`em`: the 32 KiB from `EM_BASE`): start the event an
    /// event table entry holds when its slot begins, then run it.
    pub fn service(&mut self, em: &mut [u8], air: &mut dyn world::ble::BleAir) {
        let Some(s) = self.state.as_mut() else { return };
        if let Some(slot) = s.slot_due.take() {
            if s.event.is_none() { self.start_event(slot, em, air); }
        }
        loop {
            let s = self.state.as_mut().unwrap();
            let Some(mut event) = s.event.take() else { return };
            if event.due > s.cycles { s.event = Some(event); return; }
            match &mut event.activity {
                Activity::Adv { pdu, channels, gap } => {
                    let channel = channels.remove(0);
                    let at_us = event.due / (crate::periph::CPU_HZ / 1_000_000);
                    if s.air_log {
                        let address = pdu[2..8].iter().rev().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":");
                        eprintln!("[ble-air] hus={} channel={channel} type={} AdvA={address} {} pdu={}", event.due / HUS_CYCLES, adv_kind(pdu[0]),
                            esp_soc::ble::lc::ad_fields(&pdu[8..]), esp_soc::ble::peer::hex(pdu));
                    }
                    s.adv_sent += 1;
                    let air_us = world::ble::airtime_us(pdu.len());
                    air.ble_device_tx(channel, pdu, at_us);
                    // the receiver stays on for a SCAN_REQ or CONNECT_IND after T_IFS (**guess**: the
                    // world sends neither to the device; its central connects through `--ble`)
                    air.ble_radio(at_us, at_us + air_us + world::ble::T_IFS_US + 150, false);
                    let next = if channels.is_empty() { (air_us + world::ble::T_IFS_US + 150) * (crate::periph::CPU_HZ / 1_000_000) } else { *gap };
                    if channels.is_empty() { event.activity = Activity::End; }
                    event.due += next;
                    s.event = Some(event);
                }
                Activity::Scan(scan) => {
                    // the PDUs whose last bit is in by now, then the window's end
                    while scan.rx.front().is_some_and(|&(at, _)| at <= s.cycles) {
                        let (at, h) = scan.rx.pop_front().unwrap();
                        let cycles_us = crate::periph::CPU_HZ / 1_000_000;
                        if !air.ble_granted(h.start_us, at / cycles_us) { continue; }
                        let took = Self::receive(s, em, scan.label, &h);
                        if s.air_log {
                            eprintln!("[ble-rx] hus={} channel={} rssi={} {}{}", at / HUS_CYCLES, scan.channel, h.rssi_dbm, world::ble::describe(&h.pdu), if took { "" } else { " (no descriptor)" });
                        }
                        if !took { continue; }
                        scan.received += 1;
                        s.received += 1;
                        // the count of received PDUs (CS+0x54 bits 15..8, which `r_lld_evt_end`
                        // 0x400483eb adds to CS+0x56's), and the RX interrupt each time the
                        // threshold is reached: `r_lld_evt_rx` (0x40048578) takes CS+4 bits 15..12
                        // descriptors per interrupt (**guess**: the threshold semantics and which of
                        // the two counters)
                        let c = half(em, event.cs + 0x54);
                        em[event.cs + 0x54..event.cs + 0x56].copy_from_slice(&((c & 0xff) | (scan.received.min(255) << 8)).to_le_bytes());
                        if scan.threshold != 0 && scan.received % scan.threshold == 0 { s.ble_raw |= BLE_RX; }
                        if scan.active && matches!(h.pdu[0] & 15, world::ble::ADV_IND | world::ble::ADV_SCAN_IND) {
                            // the core answers a scannable PDU with a SCAN_REQ after T_IFS; the response follows it
                            let req_end = at / cycles_us + world::ble::T_IFS_US + world::ble::airtime_us(14);
                            if let Some(rsp) = air.ble_scan_request(h.peer, scan.channel, req_end) {
                                let due = (rsp.start_us + world::ble::airtime_us(rsp.pdu.len())) * cycles_us;
                                if due <= scan.end { scan.rx.push_front((due, rsp)); }
                            }
                        }
                    }
                    event.due = scan.rx.front().map_or(scan.end, |&(t, _)| t.min(scan.end));
                    if scan.end <= s.cycles { event.activity = Activity::End; event.due = s.cycles; }
                    s.event = Some(event);
                }
                Activity::End => {
                    // the event is over: its entry says so (status 2 in bits 5..4, **guess**: the
                    // software never reads it back) and the END interrupt rises (bit 3, `r_rwble_isr`
                    // → `r_lld_evt_end_isr`)
                    let ctl = half(em, event.et);
                    em[event.et..event.et + 2].copy_from_slice(&((ctl & !0x30) | 0x20).to_le_bytes());
                    s.ble_raw |= BLE_EVENT;
                }
            }
        }
    }
    /// The event table entry of `slot`: 16 entries of 4 bytes at EM 0, one per slot modulo 16
    /// (`r_lld_evt_schedule` 0x40047a01: `(timestamp & 15) * 4`, and `r_lld_core_reset` clears
    /// them): bits 3..0 the mode (2 a BLE event), bits 5..4 its status (0 waiting), the second
    /// halfword the control structure's offset in EM.
    fn start_event(&mut self, slot: u64, em: &mut [u8], air: &mut dyn world::ble::BleAir) {
        let et = (slot as usize & 15) * 4;
        let ctl = half(em, et);
        if ctl & 0xf != 2 || (ctl >> 4) & 3 != 0 { return; }
        let cs = half(em, et + 2) as usize;
        if cs + 90 > em.len() { return; }
        let format = half(em, cs) & 0x1f;
        let s = self.state.as_ref().unwrap();
        let (now, log) = (s.cycles, s.air_log);
        if self.log {
            let bytes: Vec<String> = em[cs..cs + 90].chunks(2).map(|c| format!("{:04x}", u16::from_le_bytes([c[0], c[1]]))).collect();
            eprintln!("[btdm] slot {slot} ET[{}] {ctl:#06x} CS {cs:#x}: {}", slot & 15, bytes.join(" "));
        }
        // the event's receive counts start from zero (CS+0x54 / +0x56 bits 15..8; the software
        // reads them at the event's end and never clears them between events, **guess**)
        for off in [0x54, 0x56] { let v = half(em, cs + off) & 0xff; em[cs + off..cs + off + 2].copy_from_slice(&v.to_le_bytes()); }
        let activity = match format {
            // advertising (`r_lld_adv_start` writes 4, or 5 for high duty cycle directed advertising)
            4 | 5 => match self.advertising(cs, em) {
                Ok((pdu, scan_response)) => {
                    let s = self.state.as_mut().unwrap();
                    if log && scan_response != s.scan_response && scan_response.len() >= 8 {
                        eprintln!("[ble-config] SCAN_RSP {} data={}", esp_soc::ble::lc::ad_fields(&scan_response[8..]), esp_soc::ble::peer::hex(&scan_response[8..]));
                    }
                    s.scan_response = scan_response;
                    // ADVCHMAP (+0x290, bits 2..0: 37, 38, 39) and ADVTIM (+0x2a0, the µs from one
                    // channel's PDU to the next: `r_lld_adv_start` writes 1500, 1250 for directed)
                    let map = self.ram.read(BLE_ADVCHMAP);
                    let channels: Vec<u8> = (0..3).filter(|c| map & (1 << c) != 0).map(|c| 37 + c as u8).collect();
                    let gap = u64::from(self.ram.read(BLE_ADVTIM).clamp(1, 10_000)) * (crate::periph::CPU_HZ / 1_000_000);
                    if channels.is_empty() { Activity::End } else { Activity::Adv { pdu, channels, gap } }
                }
                Err(why) => { if log { eprintln!("[ble-error] {why}"); } Activity::End }
            },
            // scanning: 8 passive, 9 active (`r_lld_scan_start`, ESP-IDF v5.5 0x40109224)
            8 | 9 => {
                let scan = self.scan(cs, format == 9, now, em, air);
                if log {
                    eprintln!("[ble-scan] hus={} channel={} window={} us{} heard={}", now / HUS_CYCLES, scan.channel,
                        (scan.end - now) / (crate::periph::CPU_HZ / 1_000_000), if scan.active { " active" } else { "" }, scan.rx.len());
                }
                Activity::Scan(scan)
            }
            // the seam for connections: a connection event's format would start its own
            // `Activity` here, with the same entry, structure and END; until then the event ends
            // at once and nothing goes on the air
            _ => {
                if log { eprintln!("[ble-error] control structure format {format} not modelled"); }
                Activity::End
            }
        };
        self.state.as_mut().unwrap().event = Some(Event { et, cs, due: now, activity });
    }
    /// A scan event from its control structure (`r_lld_scan_start` and `r_lld_evt_schedule`,
    /// ROM 0x40047983 and ESP-IDF v5.5 0x4008a75d, write the fields):
    /// - CS+4: the link label in bits 4..0, the RX interrupt threshold in bits 15..12;
    /// - CS+0x10: 0x8027, the same from event to event; like the ESP32-S3's core (whose
    ///   control structures share this layout) the core is taken to hop itself: with bit 15 set,
    ///   each scan event of a structure listens on the next of 37, 38, 39 (**guess**); without
    ///   it, on bits 5..0;
    /// - CS+0x14: the receive window, in 625 µs slots with bit 15 set, else in µs (the scan
    ///   window of LE Set Scan Parameters: 0x8050 for NimBLE's 80 slots).
    fn scan(&mut self, cs: usize, active: bool, start: u64, em: &[u8], air: &mut dyn world::ble::BleAir) -> Scan {
        let hop = half(em, cs + 0x10);
        let channel = if hop & 0x8000 != 0 {
            let s = self.state.as_mut().unwrap();
            let c = s.scan_channel.entry(cs).or_insert(39);
            *c = if *c >= 39 { 37 } else { *c + 1 };
            *c
        } else { (hop & 0x3f) as u8 };
        let w = half(em, cs + 0x14);
        let window_us = if w & 0x8000 != 0 { u64::from(w & 0x7fff) * 625 } else { u64::from(w) };
        let cycles_us = crate::periph::CPU_HZ / 1_000_000;
        let (from_us, to_us) = (start / cycles_us, start / cycles_us + window_us);
        air.ble_radio(from_us, to_us, true);
        let rx = air.ble_heard(channel, from_us, to_us).into_iter()
            .map(|h| ((h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us, h)).collect();
        let ctl = half(em, cs + 4);
        Scan { channel, label: ctl & 0x1f, threshold: ctl >> 12, active, rx, received: 0, end: to_us * cycles_us }
    }
    /// Write a received PDU into the next receive descriptor: from RXDESCPTR (+0x22c, ESP-IDF's
    /// controller writes 0x948) along each descriptor's link. Descriptors are 12 bytes, laid out
    /// as `r_lld_pdu_rx_handler` (ROM 0x4004b4d4, ESP-IDF v5.5 0x4008b94c) takes them apart:
    /// +0 the link (bits 14..0) and bit 15 done, +2 the error bits (mask 0x13f) and the link label
    /// in 15..11, +4 the PDU header, +6 the RSSI (bits 7..0) and the channel (13..8), +8 the
    /// buffer the payload goes to. The RSSI is written in dBm (ESP-IDF v5.5's
    /// `rf_rw_rssi_convert` 0x4008d764 takes the byte as it is; the ROM's own at 0x400546ac
    /// converts through a gain table, **guess** which the hardware means). Returns false when no
    /// descriptor was free.
    fn receive(s: &mut State, em: &mut [u8], label: u16, h: &world::ble::Heard) -> bool {
        let Some(desc) = s.rx_ptr.filter(|&d| d + 12 <= em.len()) else { return false };
        let link = half(em, desc);
        let buf = half(em, desc + 8) as usize;
        let payload = &h.pdu[2..];
        if link & 0x8000 != 0 || buf == 0 || buf + payload.len() > em.len() { return false; }
        em[buf..buf + payload.len()].copy_from_slice(payload);
        let put = |em: &mut [u8], off: usize, v: u16| em[desc + off..desc + off + 2].copy_from_slice(&v.to_le_bytes());
        put(em, 2, label << 11);
        put(em, 4, u16::from_le_bytes([h.pdu[0], h.pdu[1]]));
        put(em, 6, u16::from(h.rssi_dbm as u8) | (u16::from(h.channel) & 0x3f) << 8);
        put(em, 0, link | 0x8000);
        s.rx_ptr = Some((link & 0x7fff) as usize);
        true
    }
    /// The advertising PDU and the scan response of the advertiser whose control structure is at
    /// `cs`: TXDESCPTR (CS+0x16) names the first transmit descriptor, 8 bytes in EM: the next
    /// one (+0, bits 14..0), the PDU header (+2: type in bits 3..0, TxAdd 6, the length with
    /// AdvA in 13..8) and the buffer that holds the payload after AdvA (+4). ESP-IDF v5.5's
    /// controller chains the advertising PDU and the scan response into a ring (seen in EM, laid
    /// out as `r_lld_pdu_adv_pack` 0x4004b488 packs them). AdvA is the device's address,
    /// BDADDRL/U (+0x224, +0x228: bytes 0..3, 4..5, bit 16 the random type; `r_lld_util_set_bd_address`
    /// 0x4004b8f8).
    fn advertising(&self, cs: usize, em: &[u8]) -> Result<(Vec<u8>, Vec<u8>), &'static str> {
        let (lo, hi) = (self.ram.read(BLE_BDADDRL), self.ram.read(BLE_BDADDRU));
        let adva = [lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8];
        let first = half(em, cs + 0x16) as usize & 0x7fff;
        let (mut next, mut adv, mut rsp) = (first, None, Vec::new());
        for _ in 0..4 {
            let desc = em.get(next..next + 8).ok_or("transmit descriptor outside EM")?;
            let header = half(desc, 2);
            let len = usize::from(header >> 8) & 0x3f;
            if !(6..=37).contains(&len) { return Err("advertising PDU length out of range"); }
            let buf = half(desc, 4) as usize;
            let data = em.get(buf..buf + len - 6).ok_or("advertising data outside EM")?;
            let mut pdu = vec![(header as u8 & 0x3f) | if hi & (1 << 16) != 0 { 0x40 } else { 0 }, len as u8];
            pdu.extend_from_slice(&adva);
            pdu.extend_from_slice(data);
            match header & 15 {
                0 | 1 | 2 | 6 if adv.is_none() => adv = Some(pdu),
                4 if rsp.is_empty() => rsp = pdu,
                _ => {}
            }
            next = half(desc, 0) as usize & 0x7fff;
            if next == 0 || next == first { break; }
        }
        Ok((adv.ok_or("no advertising PDU in the descriptor chain")?, rsp))
    }
    fn irq_bits(&self) -> u64 {
        let Some(s) = &self.state else { return 0 };
        u64::from(s.bt_raw & self.ram.read(BT_INTCNTL) != 0) | u64::from(s.ble_raw & self.ram.read(BLE_INTCNTL) != 0) << 1
    }
}

impl Device for BtCore {
    fn read(&mut self, off: u32) -> u32 {
        let Some(s) = &self.state else { return 0 };
        let v = match off {
            BT_VERSION => 0x0800_0b00,
            BLE_VERSION => 0x0800_0900,
            BT_INTSTAT => s.bt_raw & self.ram.read(BT_INTCNTL),
            BT_INTRAWSTAT => s.bt_raw,
            BLE_INTSTAT => s.ble_raw & self.ram.read(BLE_INTCNTL),
            BLE_INTRAWSTAT => s.ble_raw,
            BT_INTACK | BLE_INTACK => 0,
            BT_DEEPSLSTAT if s.asleep.is_some() => self.slept(),
            _ => self.ram.read(off),
        };
        if self.log { eprintln!("[btdm] rd {off:#05x} -> {v:#010x}"); }
        v
    }

    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if self.log { eprintln!("[btdm] wr {off:#05x} <- {v:#010x}"); }
        if self.state.is_none() { return WriteEffect::NONE; }
        match off {
            RWBTCNTL => {
                // the resets (31, 30) are over at once; the software interrupt request (28) is taken
                if v & (1 << 28) != 0 { self.state.as_mut().unwrap().bt_raw |= BT_SW; }
                self.ram.write(off, v & !((1 << 31) | (1 << 30) | (1 << 28)));
            }
            BT_VERSION | BLE_VERSION | BT_INTSTAT | BT_INTRAWSTAT | BLE_INTSTAT | BLE_INTRAWSTAT => {}
            BT_INTACK => self.state.as_mut().unwrap().bt_raw &= !v,
            BLE_INTACK => self.state.as_mut().unwrap().ble_raw &= !v,
            BT_SLOTCLK | BLE_SLOTCLK => {
                // SAMP: the clock is sampled at once (**guess**: the hardware takes a cycle of its
                // own clock, which the ROM's polling hides)
                if v & (1 << 31) != 0 {
                    let (clkn, fine) = (self.clkn() as u32, self.fine());
                    if off == BT_SLOTCLK {
                        self.ram.write(BT_SLOTCLK, clkn);
                        self.ram.write(BT_FINETIMECNT, fine);
                    } else {
                        // the BLE half counts the same clock (**guess**)
                        self.ram.write(BLE_SLOTCLK, clkn);
                        self.ram.write(BLE_FINETIMECNT, fine);
                    }
                } else {
                    self.ram.write(off, v);
                }
            }
            BT_FINETIMTGT => {
                self.ram.write(off, v);
                let due = self.slot_due(u64::from(v & 0x07ff_ffff));
                self.state.as_mut().unwrap().fine_target = Some(due);
            }
            RWBLECNTL => self.ram.write(off, v & !((1 << 31) | (1 << 30) | (1 << 28))),
            BLE_RXDESCPTR => { self.ram.write(off, v); self.state.as_mut().unwrap().rx_ptr = Some((v & 0x7fff) as usize); }
            BT_GROSSTIMTGT => {
                // the gross timer: a target in units of 16 slots (10 ms), bit 10 when the slot
                // counter reaches it (**guess** from the controller's use: it writes a target
                // about a hundred slots ahead and unmasks bit 10)
                self.ram.write(off, v);
                let due = self.slot_due(u64::from(v & 0x007f_ffff) << 4);
                self.state.as_mut().unwrap().gross_target = Some(due);
            }
            BT_DEEPSLCNTL => {
                let s = self.state.as_mut().unwrap();
                let mut v = (v & !(1 << 15)) | (self.ram.read(off) & (1 << 15));
                if v & (1 << 2) != 0 && s.asleep.is_none() {
                    // DEEP_SLEEP_ON: the core stops and says so (bit 15)
                    s.asleep = Some(s.cycles);
                    v |= 1 << 15;
                }
                // DEEP_SLEEP_CORR_EN: the software's clock correction (+0x40, +0x44) is not applied:
                // the native clock here kept counting through the sleep (**guess**, equivalent
                // when the software corrects by the time slept)
                self.ram.write(off, v & !(1 << 3));
                if v & (1 << 4) != 0 && self.state.as_ref().unwrap().asleep.is_some() { self.wake(); }
            }
            _ => self.ram.write(off, v),
        }
        WriteEffect::NONE
    }

    fn debug(&mut self, on: bool) { self.log = on; }
    fn clock(&self) -> Option<ClockDomain> { self.state.as_ref().map(|_| ClockDomain::Cpu) }
    fn has_deadline(&self) -> bool { self.enabled() }
    fn next_deadline(&self) -> Option<u64> {
        let s = self.state.as_ref()?;
        [s.fine_target, s.gross_target, self.wake_due(), self.clkn_due(), self.slot_boundary_due(), s.event.as_ref().map(|e| e.due)].into_iter().flatten().min().map(|t| t.saturating_sub(s.cycles).max(1))
    }
    fn irq_sources(&self) -> u64 { self.irq_bits() }
    fn tick(&mut self, ticks: u64) {
        let Some(s) = &mut self.state else { return };
        let half_slot = HALF_SLOT_HUS * HUS_CYCLES;
        if s.cycles / half_slot != (s.cycles + ticks) / half_slot { s.bt_raw |= BT_CLKN; }
        let slot_crossed = s.cycles / (2 * half_slot) != (s.cycles + ticks) / (2 * half_slot);
        s.cycles += ticks;
        if slot_crossed && self.ble_active() && self.state.as_ref().unwrap().event.is_none() {
            let s = self.state.as_mut().unwrap();
            s.slot_due = Some(s.cycles / (2 * half_slot));
        }
        if self.wake_due().is_some_and(|t| t <= self.state.as_ref().unwrap().cycles) { self.wake(); }
        let s = self.state.as_mut().unwrap();
        if s.gross_target.is_some_and(|t| t <= s.cycles) {
            s.gross_target = None;
            s.bt_raw |= BT_GROSSTGT;
        }
        if s.fine_target.is_some_and(|t| t <= s.cycles) {
            s.fine_target = None;
            s.bt_raw |= BT_FINETGT;
        }
    }
}

/// The little-endian halfword at `off`.
pub fn half(bytes: &[u8], off: usize) -> u16 { u16::from_le_bytes([bytes[off], bytes[off + 1]]) }

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> BtCore { let mut c = BtCore::default(); c.enable_at(0); c }

    #[test]
    fn identity_and_reset_as_the_rom_checks_them() {
        let mut c = core();
        assert_eq!(c.read(BT_VERSION), 0x0800_0b00);
        assert_eq!(c.read(BLE_VERSION), 0x0800_0900);
        c.write(RWBTCNTL, 1 << 31);
        assert_eq!(c.read(RWBTCNTL) >> 30, 0, "the reset is over");
    }

    #[test]
    fn the_sampled_clock_counts_half_slots_and_half_microseconds_left() {
        let mut c = core();
        c.tick(HUS_CYCLES * (3 * 625 + 100));
        c.write(BT_SLOTCLK, 1 << 31);
        assert_eq!(c.read(BT_SLOTCLK), 3);
        assert_eq!(c.read(BT_FINETIMECNT), 524);
    }

    #[test]
    fn the_arbiter_timer_fires_at_its_slot_and_the_software_interrupt_on_request() {
        let mut c = core();
        c.write(BT_INTCNTL, BT_FINETGT | BT_SW);
        c.write(BT_FINETIMTGT, 4);
        let due = c.next_deadline().unwrap();
        assert_eq!(due, 4 * 1250 * HUS_CYCLES);
        c.tick(due - 1);
        assert_eq!(c.irq_sources(), 0);
        c.tick(1);
        assert_eq!(c.read(BT_INTSTAT), BT_FINETGT);
        assert_eq!(c.irq_sources(), 1);
        c.write(BT_INTACK, BT_FINETGT);
        assert_eq!(c.irq_sources(), 0);
        c.write(RWBTCNTL, 1 << 28);
        assert_eq!(c.read(BT_INTSTAT), BT_SW);
    }

    #[test]
    fn deep_sleep_lasts_the_programmed_low_power_cycles_or_until_a_soft_wakeup() {
        let mut c = core();
        // the main crystal over 80: 500 kHz, 2 µs a cycle (ESP-IDF v5.5 bt.c, MAIN_XTAL)
        c.set_lp_clock(lp_clock_hz(79, 1 << 26, 150_000));
        c.write(BT_DEEPSLWKUP, 1000);
        c.write(BT_INTCNTL, BT_SLP);
        c.write(BT_DEEPSLCNTL, 7);
        assert_ne!(c.read(BT_DEEPSLCNTL) & (1 << 15), 0, "asleep");
        assert_eq!(c.next_deadline(), Some(2000 * 240));
        c.tick(1000 * 240);
        assert_eq!(c.read(BT_DEEPSLSTAT), 500);
        c.tick(1000 * 240);
        assert_eq!(c.read(BT_DEEPSLCNTL) & ((1 << 15) | (1 << 2)), 0, "awake");
        assert_eq!(c.read(BT_DEEPSLSTAT), 1000);
        assert_eq!(c.read(BT_INTSTAT), BT_SLP);
        c.write(BT_INTACK, BT_SLP);
        c.write(BT_DEEPSLCNTL, 7);
        c.tick(100 * 240);
        let v = c.read(BT_DEEPSLCNTL);
        c.write(BT_DEEPSLCNTL, v | (1 << 4));
        assert_eq!(c.read(BT_DEEPSLCNTL) & (1 << 15), 0);
        assert_eq!(c.read(BT_DEEPSLSTAT), 50);
        // waking up: the clock interrupt alone, at the next half slot
        c.write(BT_INTCNTL, BT_CLKN);
        c.write(BT_INTACK, u32::MAX);
        let due = c.next_deadline().unwrap();
        c.tick(due);
        assert_eq!(c.read(BT_INTSTAT), BT_CLKN);
    }

    /// A world that records what the device sends and has one advertiser on the air.
    #[derive(Default)]
    struct Air { sent: Vec<(u8, Vec<u8>, u64)>, heard: Vec<world::ble::Heard> }
    impl world::ble::BleAir for Air {
        fn ble_heard(&mut self, channel: u8, from_us: u64, to_us: u64) -> Vec<world::ble::Heard> {
            self.heard.iter().filter(|h| h.channel == channel && h.start_us >= from_us && h.start_us < to_us).cloned().collect()
        }
        fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<world::ble::Heard> { None }
        fn ble_device_tx(&mut self, channel: u8, pdu: &[u8], now_us: u64) { self.sent.push((channel, pdu.to_vec(), now_us)); }
    }

    fn put(em: &mut [u8], off: usize, v: u16) { em[off..off + 2].copy_from_slice(&v.to_le_bytes()); }
    const SLOT: u64 = 2 * HALF_SLOT_HUS * HUS_CYCLES;

    /// Run the core until `cycles`, servicing it whenever it asks, as the bus does.
    fn run(c: &mut BtCore, em: &mut [u8], air: &mut Air, until: u64) {
        loop {
            let now = c.state.as_ref().unwrap().cycles;
            if c.wants_service() { c.service(em, air); continue; }
            let Some(d) = c.next_deadline() else { c.tick(until - now); break };
            if now + d > until { c.tick(until - now); break; }
            c.tick(d);
        }
        if c.wants_service() { c.service(em, air); }
    }

    #[test]
    fn an_event_table_entry_sends_the_advertising_pdu_on_each_channel_then_ends() {
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        // the controller's set-up: the device address, channels 37..39 1500 µs apart, BLE on
        c.write(BLE_BDADDRL, 0xc44d_3503); c.write(BLE_BDADDRU, 0x240a);
        c.write(BLE_ADVCHMAP, 7); c.write(BLE_ADVTIM, 1500);
        c.write(BLE_INTCNTL, BLE_EVENT);
        c.write(RWBLECNTL, 1 << 8);
        // slot 5's entry (the entry of slots 5, 21, 37 ...): a BLE event with the control structure at 0x3e0
        put(&mut em, 5 * 4, 2); put(&mut em, 5 * 4 + 2, 0x3e0);
        put(&mut em, 0x3e0, 0xf604); put(&mut em, 0x3e0 + 0x16, 0x620);
        // ADV_IND (AdvA + 3 bytes) -> SCAN_RSP (AdvA only) -> back
        put(&mut em, 0x620, 0x618); put(&mut em, 0x622, 0x0900); put(&mut em, 0x624, 0xb70);
        put(&mut em, 0x618, 0x620); put(&mut em, 0x61a, 0x0604); put(&mut em, 0x61c, 0xb4a);
        em[0xb70..0xb73].copy_from_slice(&[2, 1, 6]);
        let mut air = Air::default();
        run(&mut c, &mut em, &mut air, 5 * SLOT - 1);
        assert!(air.sent.is_empty(), "nothing before the slot");
        run(&mut c, &mut em, &mut air, 15 * SLOT);
        let us = 5 * SLOT / 240;
        assert_eq!(air.sent, vec![
            (37, vec![0, 9, 3, 0x35, 0x4d, 0xc4, 0x0a, 0x24, 2, 1, 6], us),
            (38, vec![0, 9, 3, 0x35, 0x4d, 0xc4, 0x0a, 0x24, 2, 1, 6], us + 1500),
            (39, vec![0, 9, 3, 0x35, 0x4d, 0xc4, 0x0a, 0x24, 2, 1, 6], us + 3000)]);
        assert_eq!(c.read(BLE_INTSTAT), BLE_EVENT, "the END interrupt");
        assert_eq!((half(&em, 5 * 4) >> 4) & 3, 2, "the entry is done and does not run again");
        c.write(BLE_INTACK, BLE_EVENT);
        run(&mut c, &mut em, &mut air, 40 * SLOT);
        assert_eq!(air.sent.len(), 3);
        assert_eq!(c.irq_sources(), 0);
    }

    #[test]
    fn a_scan_window_fills_receive_descriptors_and_counts_what_it_heard() {
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        c.write(BLE_INTCNTL, BLE_EVENT | BLE_RX);
        c.write(RWBLECNTL, 1 << 8);
        c.write(BLE_RXDESCPTR, 0x948);
        // two receive descriptors in a ring, buffers at 0x1000 and 0x1100
        put(&mut em, 0x948, 0x954); put(&mut em, 0x950, 0x1000);
        put(&mut em, 0x954, 0x948); put(&mut em, 0x95c, 0x1100);
        // slot 3: a passive scan (format 8), label 10, an RX interrupt per PDU, 4 slots on channel 37
        put(&mut em, 3 * 4, 2); put(&mut em, 3 * 4 + 2, 0x43a);
        put(&mut em, 0x43a, 8); put(&mut em, 0x43a + 4, 0x100a); put(&mut em, 0x43a + 0x10, 37); put(&mut em, 0x43a + 0x14, 0x8004);
        let start_us = 3 * SLOT / 240;
        let pdu = vec![2, 9, 1, 2, 3, 4, 5, 6, 2, 1, 6];
        let mut air = Air { heard: vec![world::ble::Heard { pdu: pdu.clone(), channel: 37, start_us: start_us + 400, rssi_dbm: -50, peer: 0 }], ..Air::default() };
        run(&mut c, &mut em, &mut air, 3 * SLOT + 1000 * 240);
        assert_eq!(c.read(BLE_INTSTAT), BLE_RX, "the PDU is in, the window still open");
        assert_eq!(half(&em, 0x948), 0x8954, "done, linked to the next");
        assert_eq!(half(&em, 0x94a), 10 << 11, "no errors, the link label");
        assert_eq!(half(&em, 0x94c), 0x0902, "the header");
        assert_eq!(half(&em, 0x94e), (-50i8 as u8 as u16) | 37 << 8);
        assert_eq!(&em[0x1000..0x1009], &pdu[2..]);
        assert_eq!(half(&em, 0x43a + 0x54) >> 8, 1, "one PDU received");
        run(&mut c, &mut em, &mut air, 8 * SLOT);
        assert_eq!(c.read(BLE_INTSTAT), BLE_RX | BLE_EVENT);
        assert_eq!(half(&em, 0x954) & 0x8000, 0, "the second descriptor is still free");
    }
}
