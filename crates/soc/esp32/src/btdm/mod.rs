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
//!   CLKN (bits 27..0, 312.5 µs half slots) and FINETIMECNT (+0x20, the microseconds left in the
//!   625 µs slot, 624 down to 0: below 312 the event arbiter takes half a slot as gone, below 106
//!   the next slot as now, [ea.c](https://github.com/cornrn/bk7231u_freertos_sdk/blob/9aa619e0875a350b7e7dd57ea982c829c4dcde9c/beken378/driver/ble/rw_ble/ip/ea/src/ea.c#L56-L64)
//!   of the same IP). The BLE half has the same pair at +0x21c / +0x220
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
//! - the clock interrupt, bit 0, at every slot boundary (unmasked while waking up:
//!   `r_rwbt_sleep_wakeup` 0x400558b6 enables it alone, `r_rwbt_sleep_wakeup_end` restores the
//!   usual mask 0x3c802; and while an ACL link runs: `ld_acl_clk_isr_hack` of ESP-IDF v5.5 takes
//!   the clock in slots and programs the frame two slots on when its parity matches the link's,
//!   so an interrupt each half slot would program every frame twice);
//! - deep sleep (modem sleep): `r_rwbt_sleep_enter` (0x400557a4) puts the duration in low-power
//!   clock cycles into DEEPSLWKUP (+0x34) and unmasks only bit 2; the controller library then sets
//!   DEEPSLCNTL (+0x30) bits 0..2 and waits for bit 15, "asleep" (ESP-IDF v5.5 libbtdm_app
//!   `r_rw_schedule`, IDF v3.3 the same loop). DEEPSLSTAT (+0x38) counts the cycles slept;
//!   `btdm_wakeup_request` sets bit 4 to wake early. At the wake-up bits 2, 4 and 15 clear and
//!   bit 2 of the interrupts rises (`r_rwbt_isr` → `r_rwip_wakeup`). The low-power clock is
//!   DPORT_BT_LPCK_DIV_FRAC's source over DPORT_BT_LPCK_DIV_INT + 1 (ESP-IDF v5.5
//!   soc/esp32/register/soc/dport_reg.h; `btdm_lpclk_select_src`, `btdm_lpclk_set_div`).
//!
//! The BLE half's event table advertises on the world's air, scans it, initiates and runs
//! connections as a slave and as a master; its control structures and descriptors are laid out
//! as RivieraWaves' BLE 4.2 core keeps them (`reg_ble_em_cs.h`, `reg_ble_em_rx_desc.h` of
//! Beken's BK3435 SDK, the same IP; see the crate's README for the pinned links).
//!
//! Guesses (the code marks each): a register clock sample (SLOTCLK bit 31) and the resets
//! complete at once; the BLE half counts the same clock as the BR/EDR half; the gross timer
//! counts 16-slot units; in deep sleep the native clock keeps counting and the software's
//! correction on waking is not applied; the low-power clock ignores the divider's fractional
//! part; an event table entry runs at the start of its slot (a connection event FCNTOFFSET µs
//! into it) and is marked done (status 2) after it; advertising PDUs follow each other ADVTIM µs
//! apart and the event ends 150 µs after the last one's receive window; a scan hops 37, 38, 39
//! from window to window; the RX interrupt comes every CS+4[15:12] PDUs and CS+0x54 counts the
//! event's PDUs; a receive descriptor's RSSI is in dBm. In a connection the core takes a PDU's
//! time 40 µs after its first bit, opens a slave's window 33 µs after the event's start, sets MD
//! when the transmit descriptor links to another one not yet done, and as an initiator moves
//! WINOFFSET on by the 1.25 ms units from the event's start to the CONNECT_IND's end, rounded up;
//! an initiator under filter policy 1 (the accept list) answers nobody. The BR/EDR half's
//! guesses are in `bredr.rs`.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

mod bredr;
pub use bredr::{BT_FRAME, BT_RX};

/// The air as the core sees it: BLE's advertising and data channels, BR/EDR's scans and links.
pub trait Air: world::ble::BleAir + world::bt::BtAir {}
impl<T: world::ble::BleAir + world::bt::BtAir> Air for T {}

/// Exchange memory: where the core's event table, control structures and buffers live.
pub const EM_BASE: u32 = 0x3FFB_0000;
/// Device cycles (240 MHz) per half microsecond, which a half slot has a whole number of.
pub const HUS_CYCLES: u64 = crate::periph::CPU_HZ / 2_000_000;
/// One half slot (312.5 µs) in half microseconds.
const HALF_SLOT_HUS: u64 = 625;
/// A receiver opens this long after an event's start: the margin software keeps before a slave's
/// receive window (`lld_evt_slave_time_compute` 0x40046818 subtracts 33 µs from the window's start).
const RX_SETUP_US: u64 = 33;
/// The core takes a PDU's time when its access address is in: preamble and access address
/// after its first bit on the 1M PHY (**guess**: where in the PDU the core samples its clock;
/// only consistency matters to software, which aims the next window at the same point).
const SYNC_US: u64 = 40;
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
    /// the BR/EDR links' ARQ state, by control structure
    bt_arq: std::collections::BTreeMap<usize, bredr::Arq>,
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
    /// an initiating event (format 15): the core answers its target with a CONNECT_IND
    initiating: bool,
    /// when the event started, cycles
    start: u64,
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
    /// a connection event
    Conn(Conn),
    /// a BR/EDR frame
    Bt(bredr::BtStage),
    /// the event is over at `due`
    End,
}

/// A connection event (control structure format 2 for a master, 3 for a slave).
#[derive(emu_snap::Snap)]
struct Conn {
    channel: u8,
    master: bool,
    stage: ConnStage,
    /// the other end's last PDU had MD set
    peer_md: bool,
    /// PDUs received in the event
    received: u16,
}
#[derive(emu_snap::Snap)]
enum ConnStage {
    /// a PDU of the other end is in by the event's due time
    Rx(world::ble::Heard),
    /// the core transmits at the event's due time
    Tx,
    /// nothing more: the event ends at its due time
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
    /// The microseconds left in the slot, 624 down to 0.
    fn fine(&self) -> u32 { (HALF_SLOT_HUS - 1 - self.hus() / 2 % HALF_SLOT_HUS) as u32 }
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
        let slot = 2 * HALF_SLOT_HUS * HUS_CYCLES;
        (self.ram.read(BT_INTCNTL) & BT_CLKN != 0 && s.bt_raw & BT_CLKN == 0).then(|| (s.cycles / slot + 1) * slot)
    }
    /// The BLE half takes part: enabled (RWBLECNTL bit 8, which `r_lld_core_reset` clears and the
    /// controller sets once it is configured) and awake.
    fn ble_active(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.asleep.is_none()) && (self.ram.read(RWBLECNTL) & (1 << 8) != 0 || self.ram.read(RWBTCNTL) & (1 << 8) != 0)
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
    pub fn service(&mut self, em: &mut [u8], air: &mut dyn Air) {
        if self.state.is_none() { return; }
        // an event that ends at a slot boundary ends before the next slot's entry is looked at
        self.run_events(em, air);
        let s = self.state.as_mut().unwrap();
        if let Some(slot) = s.slot_due.take() {
            let now_slot = s.cycles / (2 * HALF_SLOT_HUS * HUS_CYCLES);
            if slot == now_slot {
                if s.event.is_none() { self.start_event(slot, em, air); } else { self.bt_skip(slot, em); }
            }
        }
        self.run_events(em, air);
    }
    fn run_events(&mut self, em: &mut [u8], air: &mut dyn Air) {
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
                    if pdu[0] & 15 == world::ble::ADV_IND {
                        let end_us = at_us + air_us;
                        if let Some(h) = air.ble_adv_response(channel, pdu, end_us).filter(|h| h.pdu.len() == 36 && h.pdu[0] & 15 == world::ble::CONNECT_IND && h.pdu[8..14] == pdu[2..8]) {
                            let label = half(em, event.cs + 4);
                            sync_time(em, event.cs, h.start_us);
                            let took = Self::receive(s, em, label & 0x1f, &h);
                            if s.air_log { eprintln!("[ble-rx] hus={} channel={channel} rssi={} CONNECT_IND {}{}", event.due / HUS_CYCLES, h.rssi_dbm, esp_soc::ble::peer::hex(&h.pdu[2..]), if took { "" } else { " (no descriptor)" }); }
                            if took {
                                let c = half(em, event.cs + 0x54);
                                em[event.cs + 0x54..event.cs + 0x56].copy_from_slice(&((c & 0xff) | (1 << 8)).to_le_bytes());
                                if label >> 12 == 1 { s.ble_raw |= BLE_RX; }
                            }
                            event.activity = Activity::End;
                            event.due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * (crate::periph::CPU_HZ / 1_000_000);
                            s.event = Some(event);
                            continue;
                        }
                    }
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
                        // an initiator reports and answers only its target's connectable PDU
                        if scan.initiating && !Self::init_target(&self.ram, event.cs, &h.pdu, em) { continue; }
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
                        if scan.initiating {
                            sync_time(em, event.cs, h.start_us);
                            let end_us = Self::connect(&self.ram, s, event.cs, &h, scan.start, em, air);
                            event.activity = Activity::End;
                            event.due = end_us * cycles_us;
                            break;
                        }
                        if scan.active && matches!(h.pdu[0] & 15, world::ble::ADV_IND | world::ble::ADV_SCAN_IND) {
                            // the core answers a scannable PDU with a SCAN_REQ after T_IFS; the response follows it
                            let req_end = at / cycles_us + world::ble::T_IFS_US + world::ble::airtime_us(14);
                            if let Some(rsp) = air.ble_scan_request(h.peer, scan.channel, req_end) {
                                let due = (rsp.start_us + world::ble::airtime_us(rsp.pdu.len())) * cycles_us;
                                if due <= scan.end { scan.rx.push_front((due, rsp)); }
                            }
                        }
                    }
                    if let Activity::Scan(scan) = &event.activity {
                        event.due = scan.rx.front().map_or(scan.end, |&(t, _)| t.min(scan.end));
                        if scan.end <= s.cycles { event.activity = Activity::End; event.due = s.cycles; }
                    }
                    s.event = Some(event);
                }
                Activity::Conn(conn) => {
                    let (channel, master) = (conn.channel, conn.master);
                    let cycles_us = crate::periph::CPU_HZ / 1_000_000;
                    match std::mem::replace(&mut conn.stage, ConnStage::End) {
                        ConnStage::Rx(h) => {
                            if air.ble_granted(h.start_us, event.due / cycles_us) {
                                conn.received += 1;
                                let (first, received) = (conn.received == 1, conn.received);
                                let own_md = Self::conn_rx(s, em, event.cs, &h, first, received);
                                if s.air_log { eprintln!("[ble-conn-rx] hus={} channel={channel} {}", event.due / HUS_CYCLES, esp_soc::ble::peer::hex(&h.pdu)); }
                                let Activity::Conn(conn) = &mut event.activity else { unreachable!() };
                                conn.peer_md = h.pdu[0] & 0x10 != 0;
                                // a slave always answers; a master goes on while either side has more
                                if !master || conn.peer_md || own_md {
                                    conn.stage = ConnStage::Tx;
                                    event.due += world::ble::T_IFS_US * cycles_us;
                                }
                            }
                            s.event = Some(event);
                        }
                        ConnStage::Tx => {
                            let peer_md = conn.peer_md;
                            let pdu = Self::conn_tx_pdu(em, event.cs);
                            let start_us = event.due / cycles_us;
                            air.ble_conn_tx(channel, &pdu, start_us);
                            let end_us = start_us + world::ble::airtime_us(pdu.len());
                            air.ble_radio(start_us, end_us, false);
                            if s.air_log { eprintln!("[ble-conn-tx] hus={} channel={channel} {}", event.due / HUS_CYCLES, esp_soc::ble::peer::hex(&pdu)); }
                            let Activity::Conn(conn) = &mut event.activity else { unreachable!() };
                            if master || peer_md || pdu[0] & 0x10 != 0 {
                                // listen T_IFS after it: a master for the slave's answer, a slave
                                // for the master's next PDU
                                let at = end_us + world::ble::T_IFS_US;
                                match air.ble_conn_rx(channel, at.saturating_sub(2), at + 32) {
                                    Some(h) => { event.due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us; conn.stage = ConnStage::Rx(h); }
                                    None => event.due = (at + 32) * cycles_us,
                                }
                            } else { event.due = end_us * cycles_us; }
                            s.event = Some(event);
                        }
                        ConnStage::End => { event.activity = Activity::End; s.event = Some(event); }
                    }
                }
                Activity::Bt(stage) => {
                    let stage = std::mem::replace(stage, bredr::BtStage::End);
                    if matches!(stage, bredr::BtStage::End) {
                        // the frame is over: its entry is marked done (status in bits 5..3, **guess**:
                        // software never reads it back) and the frame interrupt rises
                        let ctl = half(em, event.et);
                        put16(em, event.et, (ctl & !0x38) | 0x20);
                        s.bt_raw |= BT_FRAME;
                        continue;
                    }
                    let (next, due) = self.bt_step(stage, event.cs, em, air);
                    let s = self.state.as_mut().unwrap();
                    event.activity = Activity::Bt(next);
                    event.due = due;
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
    fn start_event(&mut self, slot: u64, em: &mut [u8], air: &mut dyn Air) {
        let et = (slot as usize & 15) * 4;
        let ctl = half(em, et);
        if ctl & 7 == 1 && (ctl >> 3) & 7 == 0 {
            // a BR/EDR frame (`r_ld_fm_prog_push`: mode 1, the control structure's offset)
            let cs = half(em, et + 2) as usize;
            if cs + 102 > em.len() { return; }
            if self.log {
                let bytes: Vec<String> = em[cs..cs + 102].chunks(2).map(|c| format!("{:04x}", u16::from_le_bytes([c[0], c[1]]))).collect();
                eprintln!("[btdm] slot {slot} ET[{}] {ctl:#06x} BT CS {cs:#x}: {}", slot & 15, bytes.join(" "));
            }
            // the entry is taken (status 1 in bits 5..3, **guess**): a frame longer than 16 slots
            // passes its own entry again
            put16(em, et, (ctl & !0x38) | 0x08);
            let (stage, due) = self.bt_frame(slot, cs, em, air);
            self.state.as_mut().unwrap().event = Some(Event { et, cs, due, activity: Activity::Bt(stage) });
            return;
        }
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
            // scanning: 8 passive, 9 active; 15 initiating (`r_lld_scan_start` for a connection)
            8 | 9 | 15 => {
                let mut scan = self.scan(cs, format == 9, now, em, air);
                scan.initiating = format == 15;
                if log {
                    eprintln!("[ble-scan] hus={} channel={} window={} us{} heard={}", now / HUS_CYCLES, scan.channel,
                        (scan.end - now) / (crate::periph::CPU_HZ / 1_000_000), if scan.active { " active" } else { "" }, scan.rx.len());
                }
                Activity::Scan(scan)
            }
            // a connection event: 2 a master's, 3 a slave's (`r_lld_con_start`, `r_lld_evt_move_to_slave`)
            2 | 3 => {
                // the event begins FCNTOFFSET (CS+2, bits 9..0) µs into its slot
                // (`lld_evt_slave_time_compute` 0x40046818 writes the remainder of the window's
                // start modulo 625 µs there)
                let start = slot * 2 * HALF_SLOT_HUS * HUS_CYCLES + u64::from(half(em, cs + 2) & 0x3ff) * (crate::periph::CPU_HZ / 1_000_000);
                let (conn, due) = self.conn(cs, format == 2, start.max(now), em, air);
                if log {
                    let window = if format == 2 { String::new() } else { format!(" window={} us", RX_SETUP_US + Self::rx_window_us(half(em, cs + 0x14))) };
                    eprintln!("[ble-conn] hus={} {} channel={}{window}", start / HUS_CYCLES, if format == 2 { "master" } else { "slave" }, conn.channel);
                }
                self.state.as_mut().unwrap().event = Some(Event { et, cs, due, activity: Activity::Conn(conn) });
                return;
            }
            _ => {
                if log {
                    let bytes: Vec<String> = em[cs..cs + 90].chunks(2).map(|c| format!("{:04x}", u16::from_le_bytes([c[0], c[1]]))).collect();
                    eprintln!("[ble-error] control structure format {format} not modelled: slot {slot} ET {ctl:#06x} CS {cs:#x}: {}", bytes.join(" "));
                }
                Activity::End
            }
        };
        self.state.as_mut().unwrap().event = Some(Event { et, cs, due: now, activity });
    }
    /// RXWINCNTL (CS+0x14): the receive window, µs, or with bit 15 (RXWIDE) 625 µs slots
    /// (`lld_evt_slave_time_compute` 0x40046818 takes half of it from the window's centre either way).
    fn rx_window_us(w: u16) -> u64 { if w & 0x8000 != 0 { u64::from(w & 0x7fff) * 625 } else { u64::from(w) } }

    /// A connection event from its control structure (laid out as RivieraWaves' BLE core keeps
    /// it, `reg_ble_em_cs.h` of the BK3435 SDK, with the receive threshold in LINK and the
    /// fields from SYNCWL on two bytes lower; read off the structure `r_lld_con_start` and
    /// `r_lld_evt_move_to_slave` build from a CONNECT_IND: the access address in CS+6..9, the
    /// CRC initialisation value in CS+0xa..0xc, the channel map in CS+0x1c..0x20, the event
    /// counter in CS+0x4a):
    /// - HOPCNTL (CS+0x10): FH_EN (bit 15), the hop increment (12..8) and a channel index
    ///   (5..0). With FH_EN the core adds the increment to the index at the event's start and
    ///   uses the sum, remapped through the channel map, as the event's channel (Core v5.4 Vol 6
    ///   Part B 4.5.8.2): software puts event 0's predecessor there (`r_lld_evt_move_to_slave`
    ///   steps it once more when it skips event 0) and steps it by `r_lld_evt_channel_next`
    ///   (0x40046aac: index + n x increment, modulo 37) for each event that did not take place
    ///   (`r_lld_evt_restart`, `r_lld_evt_schedule_next` for slave latency), so the core steps it
    ///   once per event it runs;
    /// - a slave listens from the event's start for the receive window (RXWINCNTL) and the 33 µs
    ///   software keeps before it (`lld_evt_slave_time_compute`); a master transmits at the start.
    fn conn(&mut self, cs: usize, master: bool, start: u64, em: &mut [u8], air: &mut dyn Air) -> (Conn, u64) {
        let cycles_us = crate::periph::CPU_HZ / 1_000_000;
        let hop = half(em, cs + 0x10);
        let (m0, m1, m2) = (half(em, cs + 0x1c), half(em, cs + 0x1e), half(em, cs + 0x20));
        let map = [m0 as u8, (m0 >> 8) as u8, m1 as u8, (m1 >> 8) as u8, m2 as u8 & 0x1f];
        let channel = if hop & 0x8000 != 0 {
            let unmapped = ((hop & 0x3f) + ((hop >> 8) & 0x1f)) % 37;
            put16(em, cs + 0x10, (hop & !0x3f) | unmapped);
            world::ble::link::csa1_remap(unmapped as u8, &map)
        } else { (hop & 0x3f) as u8 };
        // the event's counts (TXRXDESCCNT) and its sync flag (FCNTSYNC bit 15) start afresh
        put16(em, cs + 0x54, 0);
        let sync = half(em, cs + 0x52);
        put16(em, cs + 0x52, sync & !0x8000);
        let conn = |stage| Conn { channel, master, stage, peer_md: false, received: 0 };
        if master { return (conn(ConnStage::Tx), start) }
        let from_us = start / cycles_us;
        let to_us = from_us + RX_SETUP_US + Self::rx_window_us(half(em, cs + 0x14));
        air.ble_radio(from_us, to_us, false);
        match air.ble_conn_rx(channel, from_us, to_us) {
            Some(h) => { let due = (h.start_us + world::ble::airtime_us(h.pdu.len())) * cycles_us; (conn(ConnStage::Rx(h)), due) }
            None => (conn(ConnStage::End), to_us * cycles_us),
        }
    }

    /// A PDU of the other end is in: the acknowledgement, the receive descriptor, the sync time
    /// of the event's first PDU, the RX interrupt. The core keeps its sequence numbers in
    /// TXRXCNTL (CS+0x12: SN bit 13, NESN bit 12, LASTEMPTY bit 14, whether the last PDU it sent
    /// was an empty one; `reg_ble_em_cs.h`). A PDU whose NESN differs from SN acknowledges the
    /// last one sent: SN flips, and if that was the transmit descriptor at TXDESCPTR (CS+0x16) it
    /// is marked done (+0 bit 15, which `r_lld_pdu_check` waits for) and TXDESCPTR moves to its
    /// link. A PDU whose SN is NESN is new (NESN flips); one sent again is stored with SN_ERR
    /// (status bit 5), which `r_lld_pdu_rx_handler` (0x4008b94c) drops with the other errors
    /// (mask 0x13f), and one that acknowledges nothing with NESN_ERR (bit 6; the bits of
    /// `reg_ble_em_rx_desc.h`). The first PDU's sync word sets BTCNTSYNC0/1 (CS+0x4e, +0x50: the
    /// slot) and FCNTSYNC (CS+0x52: the µs left in the slot, 624 down to 0, and EVTRXOK in bit
    /// 15), from which `r_lld_evt_restart` takes the next anchor and `r_lld_evt_end` the
    /// supervision. Returns whether the core has more to send (the descriptor at TXDESCPTR).
    fn conn_rx(s: &mut State, em: &mut [u8], cs: usize, h: &world::ble::Heard, first: bool, received: u16) -> bool {
        let header = h.pdu[0];
        let txrx = half(em, cs + 0x12);
        let (mut sn, mut nesn) = (txrx >> 13 & 1, txrx >> 12 & 1);
        let mut status = 0;
        if u16::from(header >> 2 & 1) != sn {
            sn ^= 1;
            let ptr = usize::from(half(em, cs + 0x16) & 0x7fff);
            if txrx & 1 << 14 == 0 && ptr != 0 && ptr + 8 <= em.len() && half(em, ptr) & 0x8000 == 0 {
                let link = half(em, ptr);
                put16(em, ptr, link | 0x8000);
                put16(em, cs + 0x16, link & 0x7fff);
                let c = half(em, cs + 0x54);
                put16(em, cs + 0x54, (c & 0xff00) | ((c & 0xff) + 1).min(255));
            }
        } else { status |= 0x40; }
        if u16::from(header >> 3 & 1) == nesn { nesn ^= 1; } else { status |= 0x20; }
        put16(em, cs + 0x12, (txrx & !(3 << 12)) | sn << 13 | nesn << 12);
        if first { sync_time(em, cs, h.start_us); }
        let link = half(em, cs + 4);
        if Self::receive_status(s, em, link & 0x1f, h, status) {
            let c = half(em, cs + 0x54);
            put16(em, cs + 0x54, (c & 0xff) | ((c >> 8) + 1).min(255) << 8);
            s.received += 1;
            let threshold = link >> 12;
            if threshold != 0 && received % threshold == 0 { s.ble_raw |= BLE_RX; }
        }
        let ptr = usize::from(half(em, cs + 0x16) & 0x7fff);
        ptr != 0 && ptr + 8 <= em.len() && half(em, ptr) & 0x8000 == 0
    }

    /// The core's PDU: the transmit descriptor at TXDESCPTR (CS+0x16) unless it is 0 or done
    /// (software points it at the first descriptor not yet acknowledged before each event,
    /// `r_lld_pdu_tx_prog` 0x4008c1ac), else an empty PDU; LLID and length from its header (+2),
    /// the payload from its buffer (+4), the core's SN and NESN, and MD when the descriptor has
    /// it or links to another one not yet done (**guess**: who sets MD). LASTEMPTY records
    /// which it was.
    fn conn_tx_pdu(em: &mut [u8], cs: usize) -> Vec<u8> {
        let txrx = half(em, cs + 0x12);
        let seq = ((txrx >> 13 & 1) << 3 | (txrx >> 12 & 1) << 2) as u8;
        let ptr = usize::from(half(em, cs + 0x16) & 0x7fff);
        let pdu = (ptr != 0 && ptr + 8 <= em.len() && half(em, ptr) & 0x8000 == 0).then(|| {
            let header = half(em, ptr + 2);
            let len = usize::from(header >> 8);
            let buf = usize::from(half(em, ptr + 4));
            let data = em.get(buf..buf + len)?;
            let next = usize::from(half(em, ptr) & 0x7fff);
            let more = next != 0 && next + 8 <= em.len() && half(em, next) & 0x8000 == 0;
            let mut pdu = vec![(header as u8 & 0x13) | seq | if more { 0x10 } else { 0 }, len as u8];
            pdu.extend_from_slice(data);
            Some(pdu)
        }).flatten();
        let empty = pdu.is_none();
        put16(em, cs + 0x12, (txrx & !(1 << 14)) | u16::from(empty) << 14);
        pdu.unwrap_or_else(|| vec![1 | seq, 0])
    }

    /// Whether an initiating event answers `pdu`: an ADV_IND from its target, or an
    /// ADV_DIRECT_IND from it to the device (BDADDR, +0x224). The target is ADV_BD_ADDR (CS+0x26..
    /// 0x2b) with its type in CS+0x2c bit 0, where `r_lld_scan_start` puts the peer of LE Create
    /// Connection (laid out as `reg_ble_em_cs.h` has them, two bytes lower). Filter policy 1
    /// (FILTPOL, CS+0xe bits 15..8: the filter accept list) is not modelled: such an event
    /// answers nobody.
    fn init_target(ram: &RegRam, cs: usize, pdu: &[u8], em: &[u8]) -> bool {
        if pdu.len() < 8 || half(em, cs + 0xe) >> 8 != 0 { return false }
        let kind = pdu[0] & 15;
        let (lo, hi) = (ram.read(BLE_BDADDRL), ram.read(BLE_BDADDRU));
        let own = [lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8];
        let direct_to_us = kind == 1 && pdu.len() >= 14 && pdu[8..14] == own;
        (kind == world::ble::ADV_IND || direct_to_us) && pdu[2..8] == em[cs + 0x26..cs + 0x2c] && (pdu[0] >> 6) & 1 == em[cs + 0x2c] & 1
    }

    /// The CONNECT_IND, T_IFS after the target's PDU: the header and LLData from the transmit
    /// descriptor at TXDESCPTR (CS+0x16: +2 the header, +4 the buffer, which holds the 22 bytes
    /// of LLData), InitA the device's address (BDADDR), AdvA the advertiser's. Software prepared
    /// WINOFFSET (CS+0x18) for a CONNECT_IND sent at the event's start and takes the one sent from
    /// TXWINOFFSET (CS+0x3e, `r_lld_evt_move_to_master` 0x40047ba0), with the first anchor from
    /// the advertiser's sync time (BTCNTSYNC/FCNTSYNC: the CONNECT_IND's end is 542 µs + 8 µs a
    /// payload byte after it). The core moves the offset on by the 1.25 ms units from the
    /// event's start to the CONNECT_IND's end, rounded up, modulo the interval (CONNINTERVAL,
    /// CS+0x1c) (**guess** at the rounding: so the transmit window, which counts from the
    /// CONNECT_IND's end, starts no later than the anchor software planned and holds it). The
    /// descriptor is marked done. Returns the CONNECT_IND's end, µs.
    fn connect(ram: &RegRam, s: &mut State, cs: usize, adv: &world::ble::Heard, event_start: u64, em: &mut [u8], air: &mut dyn Air) -> u64 {
        let cycles_us = crate::periph::CPU_HZ / 1_000_000;
        let start_us = adv.start_us + world::ble::airtime_us(adv.pdu.len()) + world::ble::T_IFS_US;
        let end_us = start_us + world::ble::airtime_us(36);
        let d = usize::from(half(em, cs + 0x16) & 0x7fff);
        if d == 0 || d + 8 > em.len() { return end_us }
        let header = half(em, d + 2);
        let buf = usize::from(half(em, d + 4));
        let Some(data) = em.get(buf..buf + 22).map(|b| b.to_vec()) else { return end_us };
        let interval = half(em, cs + 0x1c).max(1);
        let elapsed = (end_us.saturating_sub(event_start / cycles_us)).div_ceil(1250) as u16;
        let win_offset = (half(em, cs + 0x18) % interval + interval - elapsed % interval) % interval;
        put16(em, cs + 0x3e, win_offset);
        let (lo, hi) = (ram.read(BLE_BDADDRL), ram.read(BLE_BDADDRU));
        let mut pdu = vec![(header as u8 & 0x8f) | world::ble::CONNECT_IND | if hi & (1 << 16) != 0 { 0x40 } else { 0 } | (adv.pdu[0] & 0x40) << 1, 34];
        pdu.extend_from_slice(&[lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8]);
        pdu.extend_from_slice(&adv.pdu[2..8]);
        pdu.extend_from_slice(&data);
        pdu[22..24].copy_from_slice(&win_offset.to_le_bytes());
        air.ble_device_tx(adv.channel, &pdu, start_us);
        air.ble_radio(start_us, end_us, false);
        let link = half(em, d);
        put16(em, d, link | 0x8000);
        if s.air_log { eprintln!("[ble-air] hus={} channel={} type=CONNECT_IND {}", start_us * 2, adv.channel, esp_soc::ble::peer::hex(&pdu)); }
        end_us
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
    fn scan(&mut self, cs: usize, active: bool, start: u64, em: &[u8], air: &mut dyn Air) -> Scan {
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
        Scan { channel, label: ctl & 0x1f, threshold: ctl >> 12, active, rx, received: 0, end: to_us * cycles_us, initiating: false, start }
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
    fn receive(s: &mut State, em: &mut [u8], label: u16, h: &world::ble::Heard) -> bool { Self::receive_status(s, em, label, h, 0) }
    /// [`Self::receive`] with error bits in the status (+2, bits 8..0).
    fn receive_status(s: &mut State, em: &mut [u8], label: u16, h: &world::ble::Heard, status: u16) -> bool {
        let Some(desc) = s.rx_ptr.filter(|&d| d + 12 <= em.len()) else { return false };
        let link = half(em, desc);
        let buf = half(em, desc + 8) as usize;
        let payload = &h.pdu[2..];
        if link & 0x8000 != 0 || buf == 0 || buf + payload.len() > em.len() { return false; }
        em[buf..buf + payload.len()].copy_from_slice(payload);
        let put = |em: &mut [u8], off: usize, v: u16| em[desc + off..desc + off + 2].copy_from_slice(&v.to_le_bytes());
        put(em, 2, label << 11 | status);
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
            RWBTCNTL | BT_INTCNTL | BT_SLOTCLK | BT_FINETIMECNT | BT_DEEPSLCNTL | BT_DEEPSLWKUP | BT_DEEPSLSTAT | BT_GROSSTIMTGT | BT_FINETIMTGT
            | RWBLECNTL | BLE_INTCNTL | BLE_SLOTCLK | BLE_FINETIMECNT | BLE_BDADDRL | BLE_BDADDRU | BLE_RXDESCPTR | BLE_ADVCHMAP | BLE_ADVTIM => self.ram.read(off),
            _ => self.ram.fallback_read(off),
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
            BT_INTCNTL | BT_DEEPSLWKUP | BLE_INTCNTL | BLE_BDADDRL | BLE_BDADDRU | BLE_ADVCHMAP | BLE_ADVTIM => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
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
        if s.cycles / (2 * half_slot) != (s.cycles + ticks) / (2 * half_slot) { s.bt_raw |= BT_CLKN; }
        let slot_crossed = s.cycles / (2 * half_slot) != (s.cycles + ticks) / (2 * half_slot);
        s.cycles += ticks;
        if slot_crossed && self.ble_active() {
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
/// The time of a received PDU's sync word, as the core keeps it in a control structure: the slot
/// in BTCNTSYNC0/1 (CS+0x4e, +0x50, 27 bits), the µs left in it (624 down to 0) and EVTRXOK
/// (bit 15) in FCNTSYNC (CS+0x52). `r_lld_evt_move_to_slave` takes a CONNECT_IND's end from the
/// advertiser's: 936 - FCNTSYNC µs into that slot, the 312 µs of the PDU after its access address.
fn sync_time(em: &mut [u8], cs: usize, start_us: u64) {
    let sync_us = start_us + SYNC_US;
    let slot = (sync_us / 625) as u32 & 0x07ff_ffff;
    put16(em, cs + 0x4e, slot as u16);
    put16(em, cs + 0x50, (slot >> 16) as u16);
    put16(em, cs + 0x52, (624 - (sync_us % 625) as u16) | 0x8000);
}
fn put16(bytes: &mut [u8], off: usize, v: u16) { bytes[off..off + 2].copy_from_slice(&v.to_le_bytes()); }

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
    fn the_sampled_clock_counts_half_slots_and_the_microseconds_left_in_the_slot() {
        let mut c = core();
        c.tick(HUS_CYCLES * (3 * 625 + 100));
        c.write(BT_SLOTCLK, 1 << 31);
        assert_eq!(c.read(BT_SLOTCLK), 3);
        assert_eq!(c.read(BT_FINETIMECNT), 624 - (625 + 100) / 2);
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

    /// A world that records what the device sends and has one advertiser on the air; `conn`
    /// holds what the other end of a connection sends.
    #[derive(Default)]
    struct Air { sent: Vec<(u8, Vec<u8>, u64)>, heard: Vec<world::ble::Heard>, conn: Vec<world::ble::Heard> }
    impl world::bt::BtAir for Air {}
    impl world::ble::BleAir for Air {
        fn ble_conn_rx(&mut self, channel: u8, from_us: u64, to_us: u64) -> Option<world::ble::Heard> {
            let i = self.conn.iter().position(|h| h.channel == channel && h.start_us >= from_us && h.start_us <= to_us)?;
            Some(self.conn.remove(i))
        }
        fn ble_conn_tx(&mut self, channel: u8, pdu: &[u8], start_us: u64) { self.sent.push((channel, pdu.to_vec(), start_us)); }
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

    /// A slave's connection event (format 3) as `r_lld_evt_move_to_slave` leaves its control
    /// structure: the core hops, listens, acknowledges, answers and keeps the sync time.
    #[test]
    fn a_slave_connection_event_hops_answers_and_acknowledges() {
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        c.write(BLE_INTCNTL, BLE_EVENT | BLE_RX);
        c.write(RWBLECNTL, 1 << 8);
        c.write(BLE_RXDESCPTR, 0x948);
        put(&mut em, 0x948, 0x954); put(&mut em, 0x950, 0x1000);
        put(&mut em, 0x954, 0x948); put(&mut em, 0x95c, 0x1100);
        // slot 6: CS 0xb6, format 3, 100 µs into the slot, link 0 with RX threshold 1, hop 8 from
        // index 8 (all 37 channels), a 200 µs window, TX descriptor 0x5c0 (3 bytes of L2CAP)
        let cs = 0xb6;
        put(&mut em, 6 * 4, 2); put(&mut em, 6 * 4 + 2, cs as u16);
        put(&mut em, cs, 0xf603); put(&mut em, cs + 2, 100); put(&mut em, cs + 4, 0x1000);
        put(&mut em, cs + 0x10, 0x8808); put(&mut em, cs + 0x12, 7); put(&mut em, cs + 0x14, 200); put(&mut em, cs + 0x16, 0x5c0);
        put(&mut em, cs + 0x1c, 0xffff); put(&mut em, cs + 0x1e, 0xffff); put(&mut em, cs + 0x20, 0x251f);
        put(&mut em, 0x5c0, 0); put(&mut em, 0x5c2, 0x0302); put(&mut em, 0x5c4, 0x1200);
        em[0x1200..0x1203].copy_from_slice(&[0xaa, 0xbb, 0xcc]);
        let start_us = 6 * SLOT / 240 + 100;
        // the master's empty PDU (SN 0, NESN 0) 120 µs into the window, on channel 16
        let mut air = Air { conn: vec![world::ble::Heard { pdu: vec![1, 0], channel: 16, start_us: start_us + 120, rssi_dbm: -40, peer: 0 }], ..Air::default() };
        run(&mut c, &mut em, &mut air, 6 * SLOT + 2000 * 240);
        assert_eq!(half(&em, cs + 0x10) & 0x3f, 16, "the index moved on by the hop increment");
        let rx_end = start_us + 120 + world::ble::airtime_us(2);
        assert_eq!(air.sent, vec![(16, vec![0x02 | 4, 3, 0xaa, 0xbb, 0xcc], rx_end + 150)], "the descriptor's PDU, NESN 1, T_IFS after");
        assert_eq!(half(&em, 0x948), 0x8954, "the empty PDU is in a receive descriptor");
        assert_eq!(half(&em, 0x94a), 0x40, "it acknowledged nothing: NESN_ERR");
        assert_eq!(half(&em, cs + 0x12) >> 12 & 3, 1, "NESN 1, SN 0");
        let sync = start_us + 120 + 40;
        assert_eq!(half(&em, cs + 0x4e), (sync / 625) as u16);
        assert_eq!(half(&em, cs + 0x52), (624 - sync % 625) as u16 | 0x8000);
        assert_eq!(half(&em, cs + 0x54) >> 8, 1, "one PDU received");
        assert_eq!(c.read(BLE_INTSTAT), BLE_RX | BLE_EVENT);
        assert_eq!(half(&em, 0x5c0) & 0x8000, 0, "not acknowledged yet");
        // the next event (slot 54): the master acknowledges (NESN 1) with new data (SN 1)
        c.write(BLE_INTACK, u32::MAX);
        run(&mut c, &mut em, &mut air, 53 * SLOT);
        put(&mut em, 54 % 16 * 4, 2); put(&mut em, 54 % 16 * 4 + 2, cs as u16);
        let start_us = 54 * SLOT / 240 + 100;
        air.conn.push(world::ble::Heard { pdu: vec![0x0e, 1, 0x55], channel: 24, start_us: start_us + 100, rssi_dbm: -40, peer: 0 });
        run(&mut c, &mut em, &mut air, 54 * SLOT + 2000 * 240);
        assert_eq!(half(&em, 0x5c0), 0x8000, "acknowledged: done");
        assert_eq!(half(&em, cs + 0x16), 0, "TXDESCPTR moved to its link");
        assert_eq!(half(&em, cs + 0x12) >> 12 & 7, 0b110, "SN 1, NESN 0, LASTEMPTY");
        assert_eq!(air.sent[1].1, vec![1 | 8, 0], "an empty PDU, SN 1 NESN 0");
        assert_eq!(half(&em, 0x956), 0, "new data, acknowledging: no errors");
        assert_eq!(half(&em, cs + 0x54), 0x0101, "one received, one acknowledged");
    }

    /// An initiating event (format 15) answers its target's ADV_IND with the CONNECT_IND in its
    /// transmit descriptor, the window offset moved on by the time since the event began.
    #[test]
    fn an_initiating_event_answers_its_target_and_moves_the_window_offset() {
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        c.write(BLE_BDADDRL, 0xc44d_3503); c.write(BLE_BDADDRU, 0x240a);
        c.write(BLE_INTCNTL, BLE_EVENT | BLE_RX);
        c.write(RWBLECNTL, 1 << 8);
        c.write(BLE_RXDESCPTR, 0x948);
        put(&mut em, 0x948, 0x948); put(&mut em, 0x950, 0x1000);
        let cs = 0x43a;
        put(&mut em, 2 * 4, 2); put(&mut em, 2 * 4 + 2, cs as u16);
        put(&mut em, cs, 0xf60f); put(&mut em, cs + 4, 0x100a); put(&mut em, cs + 0x10, 37); put(&mut em, cs + 0x14, 0x8010);
        put(&mut em, cs + 0x16, 0x610); put(&mut em, cs + 0x18, 7); put(&mut em, cs + 0x1c, 40);
        em[cs + 0x26..cs + 0x2c].copy_from_slice(&[1, 0, 0xb1, 0xe5, 0x4d, 0xc0]); put(&mut em, cs + 0x2c, 1);
        put(&mut em, 0x610, 0); put(&mut em, 0x612, 0x2285); put(&mut em, 0x614, 0x1400);
        for i in 0..22 { em[0x1400 + i] = i as u8; }
        let start_us = 2 * SLOT / 240;
        let adv = |addr: u8, at: u64| world::ble::Heard { pdu: vec![0x40, 6, addr, 0, 0xb1, 0xe5, 0x4d, 0xc0], channel: 37, start_us: at, rssi_dbm: -40, peer: 0 };
        // another advertiser first, then the target 3000 µs into the window
        let mut air = Air { heard: vec![adv(2, start_us + 500), adv(1, start_us + 3000)], ..Air::default() };
        run(&mut c, &mut em, &mut air, 20 * SLOT);
        assert_eq!(air.sent.len(), 1);
        let (channel, pdu, at) = &air.sent[0];
        assert_eq!((*channel, *at), (37, start_us + 3000 + world::ble::airtime_us(8) + 150));
        assert_eq!(&pdu[..2], &[0x85, 34], "CONNECT_IND to a random AdvA");
        assert_eq!(&pdu[2..8], &[3, 0x35, 0x4d, 0xc4, 0x0a, 0x24], "InitA");
        assert_eq!(&pdu[8..14], &[1, 0, 0xb1, 0xe5, 0x4d, 0xc0], "AdvA");
        // the CONNECT_IND ends 3590 µs after the event began: three 1.25 ms units, rounded up
        assert_eq!(u16::from_le_bytes([pdu[22], pdu[23]]), 4);
        assert_eq!(half(&em, cs + 0x3e), 4, "TXWINOFFSET");
        assert_eq!(half(&em, 0x610), 0x8000, "the descriptor is done");
        assert_eq!(half(&em, 0x94c), 0x0640, "only the target's PDU is reported");
        assert_eq!(half(&em, cs + 0x54) >> 8, 1);
        assert_eq!(c.read(BLE_INTSTAT), BLE_RX | BLE_EVENT);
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

    /// A BR/EDR world for the tests: a page that reaches the device, the master's packets, and
    /// what the device sends.
    #[derive(Default)]
    struct BtTestAir { page: Option<world::bt::PageHit>, master: Vec<(u64, world::bt::Packet)>, sent: Vec<(u64, world::bt::Packet)> }
    impl world::ble::BleAir for BtTestAir {
        fn ble_heard(&mut self, _: u8, _: u64, _: u64) -> Vec<world::ble::Heard> { Vec::new() }
        fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<world::ble::Heard> { None }
        fn ble_device_tx(&mut self, _: u8, _: &[u8], _: u64) {}
    }
    impl world::bt::BtAir for BtTestAir {
        fn bt_page_scan(&mut self, _: &[u8; 6], from_us: u64, to_us: u64) -> Option<world::bt::PageHit> {
            self.page.take_if(|h| h.id_us >= from_us && h.id_us < to_us)
        }
        fn bt_acl_rx(&mut self, from_us: u64, to_us: u64) -> Option<(u64, world::bt::Packet, i8)> {
            let i = self.master.iter().position(|(t, _)| *t >= from_us && *t <= to_us)?;
            let (t, p) = self.master.remove(i);
            Some((t, p, -40))
        }
        fn bt_acl_tx(&mut self, p: &world::bt::Packet, at_us: u64) { self.sent.push((at_us, p.clone())); }
    }
    fn run_bt(c: &mut BtCore, em: &mut [u8], air: &mut BtTestAir, until: u64) {
        loop {
            let now = c.state.as_ref().unwrap().cycles;
            if c.wants_service() { c.service(em, air); continue; }
            let Some(d) = c.next_deadline() else { c.tick(until - now); break };
            if now + d > until { c.tick(until - now); break; }
            c.tick(d);
        }
        if c.wants_service() { c.service(em, air); }
    }
    /// The receive descriptor ring of `r_ld_reset`: four 14-byte descriptors from EM 0x2382,
    /// each with an ACL and an LMP buffer.
    fn bt_rx_ring(c: &mut BtCore, em: &mut [u8]) {
        for i in 0..4 {
            let d = 0x2382 + 14 * i;
            put(em, d, (0x2382 + 14 * ((i + 1) % 4)) as u16);
            put(em, d + 10, (0x3000 + 0x100 * i) as u16);
            put(em, d + 12, (0x3800 + 0x20 * i) as u16);
        }
        c.write(bredr::BT_RXDESCPTR, 0x2382);
    }

    /// A page scan frame (format 5) as `ld_pscan_em_init` lays it out: the master's FHS lands
    /// in a receive descriptor, its sync time in RXCLKN/RXBIT, and the frame ends on a slot boundary.
    #[test]
    fn a_page_scan_frame_takes_the_masters_fhs_and_its_sync_time() {
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        c.write(BT_INTCNTL, BT_FRAME);
        c.write(RWBTCNTL, 1 << 8);
        bt_rx_ring(&mut c, &mut em);
        let cs = 0x1dee;
        put(&mut em, 3 * 4, 1); put(&mut em, 3 * 4 + 2, cs as u16);
        put(&mut em, cs, 0x5e05); put(&mut em, cs + 0x1a, 0x8012);
        em[cs + 0xa..cs + 0x10].copy_from_slice(&[3, 0x35, 0x4d, 0xc4, 0x0a, 0x24]);
        let id_us = 3 * 625 + 1250;
        let fhs = world::bt::Fhs { addr: [0x13, 0x71, 0xda, 0x7d, 0x1a, 0], class: 0x5a020c, lt_addr: 1, clk27_2: 0x1234, eir: false }.pack();
        let mut air = BtTestAir { page: Some(world::bt::PageHit { id_us, fhs, fhs_us: id_us + 1250, rssi_dbm: -40 }), ..Default::default() };
        run_bt(&mut c, &mut em, &mut air, 20 * SLOT);
        assert_eq!(half(&em, 0x2382) & 0x8000, 0x8000, "the FHS is in the first descriptor");
        assert_eq!(half(&em, 0x2386) >> 3 & 15, 2, "type FHS");
        assert_eq!(half(&em, 0x2388) >> 3, 18, "18 bytes");
        assert_eq!(&em[0x3800..0x3812], &fhs);
        let sync = id_us + 1250 + 68;
        assert_eq!(half(&em, cs + 0x52), (sync / 625) as u16, "RXCLKN: the native slot of the sync word");
        assert_eq!(half(&em, cs + 0x56), (sync % 625) as u16 | 0x8000, "RXBIT and FRRXOK");
        assert_eq!(c.read(BT_INTSTAT), BT_FRAME);
        assert_eq!(c.read(bredr::BT_RXDESCPTR), 0x2390, "the next descriptor");
    }

    /// A slave's frames (format 3): the device listens BITOFF µs into its slot, answers the
    /// master's POLL a slot later with its DM1, and marks it done when the next master packet
    /// acknowledges it.
    #[test]
    fn a_slave_frame_answers_the_master_and_takes_its_acknowledgement() {
        use world::bt::{Packet, DM1, POLL};
        let mut c = core();
        let mut em = vec![0u8; 0x8000];
        c.write(BT_INTCNTL, BT_FRAME);
        c.write(RWBTCNTL, 1 << 8);
        bt_rx_ring(&mut c, &mut em);
        let cs = 0x1dee;
        put(&mut em, cs, 0xae03); put(&mut em, cs + 2, 100); put(&mut em, cs + 8, 0x0100); put(&mut em, cs + 0x1a, 0x0030);
        // the transmit descriptor: DM1, LLID 3 (LMP), 2 bytes from 0x2618
        put(&mut em, cs + 0x1c, 0x23ba);
        put(&mut em, 0x23ba, 0); put(&mut em, 0x23bc, (DM1 as u16) << 3 | 1); put(&mut em, 0x23be, 2 << 3 | 3); put(&mut em, 0x23c2, 0x2618);
        em[0x2618..0x261a].copy_from_slice(&[0x4e, 0x1f]);
        put(&mut em, 4 * 4, 1); put(&mut em, 4 * 4 + 2, cs as u16);
        let poll = |arqn| Packet { lt_addr: 1, ptype: POLL, flow: true, arqn, seqn: false, llid: 0, pflow: false, payload: Vec::new() };
        let mut air = BtTestAir { master: vec![(4 * 625 + 100, poll(false))], ..Default::default() };
        run_bt(&mut c, &mut em, &mut air, 10 * SLOT);
        assert_eq!(air.sent.len(), 1);
        let (at, p) = &air.sent[0];
        assert_eq!(*at, 4 * 625 + 100 + 625, "a slot after the master's packet");
        assert_eq!((p.ptype, p.seqn, p.llid, p.payload.as_slice()), (DM1, true, 3, &[0x4e, 0x1f][..]), "the first data packet has SEQN 1");
        assert_eq!(half(&em, 0x2386) >> 3 & 15, POLL as u16, "the POLL went into a descriptor");
        assert_eq!(half(&em, 0x23ba) & 0x8000, 0, "not acknowledged yet");
        assert_eq!(c.read(BT_INTSTAT), BT_FRAME);
        // a later frame: the master acknowledges
        c.write(BT_INTACK, u32::MAX);
        put(&mut em, 12 * 4, 1); put(&mut em, 12 * 4 + 2, cs as u16);
        air.master.push((12 * 625 + 100, poll(true)));
        run_bt(&mut c, &mut em, &mut air, 16 * SLOT);
        assert_eq!(half(&em, 0x23ba) & 0x8000, 0x8000, "TXDONE");
        assert_eq!(air.sent[1].1.ptype, world::bt::NULL, "nothing more to send: a NULL");
        assert!(air.sent[1].1.arqn == false, "a POLL asks no acknowledgement of data");
    }
}
