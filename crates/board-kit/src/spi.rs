//! An SPI bus of a board: clock and data pins, and the slaves on it with their select pins.
//! Firmware reaches the slaves two ways and uses both: through an SPI controller (one
//! `SpiTransfer` per transaction), and by toggling the pins as GPIOs — display drivers
//! identify the panel that way, and wake a storage card that way, before any controller is
//! configured. A display that answers on its data pin (3-wire) is read back on MOSI. A display
//! with a BUSY output (e-paper) drives it on its pin.
//!
//! A parallel Intel 8080 ("i80") bus is the same shape: WR in place of the clock, eight data
//! lines in place of MOSI, the panel with its select and D/C pins (`SpiBus::i80`); the SoC's
//! LCD controller reaches it with one `I80Transfer` per transaction.
use chips::display::{self, Display, PanelSpec};
use chips::storage::sdcard::SdCard;
use esp_soc::board::{I80Transfer, SpiTransfer};

/// No D/C pin: 3-wire, QSPI and RGB panels take the command / data distinction from the words.
pub const NO_PIN: u8 = u8::MAX;

#[derive(emu_snap::Snap)]
pub struct PanelPort { pub panel: Box<dyn Display>, pub cs: u8, pub dc: u8, pub busy: Option<u8>, pub te: Option<u8>, cs_level: bool, busy_level: bool, te_level: bool }
#[derive(emu_snap::Snap)]
pub struct CardPort { pub card: crate::CardSlot, pub cs: u8, cs_level: bool, shift: u8, nbits: u8, out: u8 }
/// Another slave: a radio, a co-processor (`chips::SpiDevice`), with its select and the pin its
/// BUSY output drives, where it has one.
#[derive(emu_snap::Snap)]
pub struct DevicePort { pub dev: crate::Shared<dyn chips::SpiDevice>, pub cs: u8, pub busy: Option<u8>, cs_level: bool, busy_level: bool, #[snap(skip)] chip: &'static str }
#[derive(emu_snap::Snap)]
pub enum SpiSlave { Panel(PanelPort), Card(CardPort), Device(DevicePort) }

/// Which slaves have power and are out of reset right now.
#[derive(Clone, Copy, emu_snap::Snap)]
pub struct Alive { pub panel: bool, pub card: bool }

#[derive(emu_snap::Snap)]
pub struct SpiBus {
    pub sclk: u8,
    pub mosi: u8,
    pub miso: Option<u8>,
    pub slaves: Vec<SpiSlave>,
    sclk_level: bool,
    mosi_level: bool,
    pub miso_level: bool,
    /// The data lines D0, D1, … of an i80 bus, whose `sclk` is WR; empty for a serial bus.
    pub parallel: Vec<u8>,
}

/// A transaction reaches the slave whose select the controller drives; failing that, one whose
/// select is held low by other means — a GPIO (a driver that selects the panel itself and gives
/// the controller no select) or something besides the SoC (`EXT_PIN` and up: an IO expander's
/// output): a selected slave sees every clock on the bus.
fn driven(t: &SpiTransfer, cs: u8) -> bool { cs < crate::EXT_PIN && t.pins.cs & (1u64 << cs) != 0 }
fn held(cs: u8, cs_level: bool) -> bool { cs != NO_PIN && !cs_level }

impl SpiBus {
    pub fn new(sclk: u8, mosi: u8, miso: Option<u8>) -> Self { SpiBus { sclk, mosi, miso, slaves: Vec::new(), sclk_level: false, mosi_level: false, miso_level: true, parallel: Vec::new() } }
    /// An 8-bit Intel 8080 bus: WR on `wr`, D0..D7 on `data`. Only the SoC's LCD controller
    /// drives it (`exchange_i80`); toggling its lines as GPIOs moves the selects and D/C only.
    pub fn i80(wr: u8, data: [u8; 8]) -> Self { SpiBus { mosi: NO_PIN, parallel: data.to_vec(), ..SpiBus::new(wr, NO_PIN, None) } }
    /// A display controller with its select and D/C pins (`NO_PIN` for none: a select tied low
    /// keeps the controller selected, it takes every transaction on the bus's clock; such a panel
    /// is taken to be driven by the SPI controller only, so that the clock's idle level changes
    /// between transactions do not shift bits into it).
    pub fn panel(self, spec: PanelSpec, cs: u8, dc: u8) -> Self { self.display(display::build(spec), cs, dc, None) }
    /// A display controller with a BUSY output on `busy` (an e-paper).
    pub fn panel_with_busy(self, spec: PanelSpec, cs: u8, dc: u8, busy: u8) -> Self { self.display(display::build(spec), cs, dc, Some(busy)) }
    pub fn display(mut self, mut panel: Box<dyn Display>, cs: u8, dc: u8, busy: Option<u8>) -> Self {
        let busy_level = panel.busy().unwrap_or(false);
        // a D/C line nothing drives yet reads low, a command (guess: taken as pulled down;
        // xiaozhi reads the AtomS3 / AtomS3R panels' IDs before it configures D/C, and that works
        // on the devices)
        if dc != NO_PIN { panel.set_dc(false); }
        self.slaves.push(SpiSlave::Panel(PanelPort { panel, cs, dc, busy, te: None, cs_level: cs != NO_PIN, busy_level, te_level: false }));
        self
    }
    /// The panel added last drives its tearing-effect output onto `te`.
    pub fn te(mut self, te: u8) -> Self {
        if let Some(SpiSlave::Panel(p)) = self.slaves.iter_mut().rev().find(|s| matches!(s, SpiSlave::Panel(_))) { p.te = Some(te); }
        self
    }
    /// When a TE line of this bus next changes after `now_ns`, while a panel drives one.
    pub fn next_te_edge(&self, now_ns: u64, alive: Alive) -> Option<u64> {
        self.slaves.iter().filter_map(|s| match s {
            SpiSlave::Panel(p) if p.te.is_some() && (p.te_level || (alive.panel && p.panel.tearing())) => Some(display::te_next_edge(now_ns)),
            _ => None,
        }).min()
    }
    /// Whether a slave has something under way that `next_edge` may name.
    pub fn moves(&self, alive: Alive) -> bool {
        self.slaves.iter().any(|s| match s {
            SpiSlave::Panel(p) => (p.te.is_some() && (p.te_level || (alive.panel && p.panel.tearing()))) || p.panel.next_change().is_some(),
            SpiSlave::Device(d) => d.dev.lock().unwrap().next_change().is_some(),
            SpiSlave::Card(_) => false,
        })
    }
    /// When a line of this bus next changes by itself after `now_ns`: a TE line, or a BUSY output
    /// whose slave knows when (`Display::next_change`, `SpiDevice::next_change`).
    pub fn next_edge(&self, now_ns: u64, alive: Alive) -> Option<u64> {
        let busy = self.slaves.iter().filter_map(|s| match s {
            SpiSlave::Panel(p) => p.panel.next_change(),
            SpiSlave::Device(d) => d.dev.lock().unwrap().next_change(),
            SpiSlave::Card(_) => None,
        }).filter(|&at| at > now_ns).min();
        self.next_te_edge(now_ns, alive).into_iter().chain(busy).min()
    }
    /// The TE lines as the panels drive them at `now_ns` (low while the output is off).
    pub fn update_te(&mut self, now_ns: u64, alive: Alive, edges: &mut Vec<(u8, bool)>) {
        for slave in &mut self.slaves {
            if let SpiSlave::Panel(PanelPort { panel, te: Some(pin), te_level, .. }) = slave {
                let level = alive.panel && panel.tearing() && display::te_level(now_ns);
                if level != *te_level { *te_level = level; edges.push((*pin, level)); }
            }
        }
    }
    /// Another slave (a radio, a co-processor) with its select and its BUSY pin, if any.
    pub fn device<T: chips::SpiDevice + 'static>(mut self, dev: &crate::Shared<T>, cs: u8, busy: Option<u8>) -> Self {
        let dev: crate::Shared<dyn chips::SpiDevice> = dev.clone();
        let busy_level = dev.lock().unwrap().busy();
        self.slaves.push(SpiSlave::Device(DevicePort { dev, cs, busy, cs_level: true, busy_level, chip: std::any::type_name::<T>() }));
        self
    }
    pub fn card(self, cs: u8, card: Option<SdCard>) -> Self { self.card_in(cs, &crate::shared(card)) }
    /// A card in a socket that something else reaches too (the SoC's SD host on the same pins).
    pub fn card_in(mut self, cs: u8, slot: &crate::CardSlot) -> Self { self.slaves.push(SpiSlave::Card(CardPort { card: slot.clone(), cs, cs_level: true, shift: 0, nbits: 0, out: 0xff })); self }

    /// What `crate::probe` records of the bus: its pins and slaves (`levels`: false for the
    /// selects and BUSY lines as they are now).
    pub(crate) fn probe(&self, levels: bool) -> serde_json::Value {
        use serde_json::json;
        let slaves: Vec<serde_json::Value> = self.slaves.iter().map(|s| match (s, levels) {
            (SpiSlave::Panel(p), false) => json!({"panel": format!("{:?}", p.panel.spec()), "cs": p.cs, "dc": p.dc, "busy": p.busy, "te": p.te}),
            (SpiSlave::Panel(p), true) => json!([p.cs_level, p.busy_level]),
            (SpiSlave::Card(c), false) => json!({"card": c.card.lock().unwrap().as_ref().map(|c| c.size_bytes()), "cs": c.cs}),
            (SpiSlave::Card(c), true) => json!([c.cs_level]),
            (SpiSlave::Device(d), false) => json!({"device": d.chip, "cs": d.cs, "busy": d.busy}),
            (SpiSlave::Device(d), true) => json!([d.cs_level, d.busy_level]),
        }).collect();
        if levels { return json!(slaves); }
        json!({"sclk": self.sclk, "mosi": self.mosi, "miso": self.miso, "parallel": self.parallel, "slaves": slaves})
    }
    pub fn panel_ref(&self) -> Option<&dyn Display> { self.slaves.iter().find_map(|s| match s { SpiSlave::Panel(p) => Some(&*p.panel), _ => None }) }
    pub fn panel_mut(&mut self) -> Option<&mut Box<dyn Display>> { self.slaves.iter_mut().find_map(|s| match s { SpiSlave::Panel(p) => Some(&mut p.panel), _ => None }) }
    /// The socket of the card on this bus, if there is one.
    pub fn card_slot(&self) -> Option<&crate::CardSlot> { self.slaves.iter().find_map(|s| match s { SpiSlave::Card(c) => Some(&c.card), _ => None }) }

    /// A line driven as a GPIO changed. What the slaves drive back is appended to `edges`.
    pub fn pin_change(&mut self, pin: u8, level: bool, alive: Alive, edges: &mut Vec<(u8, bool)>) {
        let mut ours = pin == self.sclk || pin == self.mosi;
        let rising = self.parallel.is_empty() && pin == self.sclk && level && !self.sclk_level;
        if pin == self.sclk { self.sclk_level = level; }
        if pin == self.mosi { self.mosi_level = level; }
        let (mosi, mosi_pin) = (self.mosi_level, self.mosi);
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Panel(p) => {
                    if pin == p.cs { ours = true; p.cs_level = level; if level { p.panel.deselect(); } }
                    if pin == p.dc { ours = true; p.panel.set_dc(level); }
                    if rising && !p.cs_level && p.cs != NO_PIN && alive.panel {
                        // the panel answers on its data line as well as on SDO: firmware reads either
                        if let Some(out) = p.panel.clock(mosi) { edges.push((mosi_pin, out)); }
                    }
                }
                SpiSlave::Device(d) => {
                    if pin == d.cs { ours = true; d.cs_level = level; if level { d.dev.lock().unwrap().deselect(); } }
                }
                SpiSlave::Card(c) => {
                    if pin != c.cs && !(rising && !c.cs_level) { continue; }
                    let mut slot = c.card.lock().unwrap();
                    let present = alive.card && slot.is_some();
                    if pin == c.cs {
                        ours = true;
                        c.cs_level = level; c.nbits = 0; c.shift = 0;
                        match &mut *slot { Some(card) if level => card.deselect(), Some(card) if present => c.out = card.peek(), _ => c.out = 0xff }
                    }
                    if rising && !c.cs_level {
                        c.shift = (c.shift << 1) | mosi as u8;
                        c.nbits += 1;
                        if c.nbits == 8 {
                            let byte = c.shift;
                            c.nbits = 0; c.shift = 0;
                            c.out = match &mut *slot { Some(card) if present => { card.xfer(byte); card.peek() } _ => 0xff };
                        }
                    }
                }
            }
        }
        if ours { self.update_miso(alive, edges); self.update_busy(edges); }
    }

    /// A pin starts being driven (its output enable went on) at `level`: the lines that hold a
    /// level — D/C, the selects — take it, without a clock edge. Firmware that sets a D/C pin low
    /// right after configuring it as an output changes no level, only the enable.
    pub fn pin_driven(&mut self, pin: u8, level: bool) {
        if pin == self.sclk { self.sclk_level = level; }
        if pin == self.mosi { self.mosi_level = level; }
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Panel(p) => {
                    if pin == p.dc { p.panel.set_dc(level); }
                    if pin == p.cs && p.cs_level != level { p.cs_level = level; if level { p.panel.deselect(); } }
                }
                SpiSlave::Card(c) => if pin == c.cs { c.cs_level = level; },
                SpiSlave::Device(d) => if pin == d.cs { d.cs_level = level; },
            }
        }
    }

    /// MISO as the selected slave drives it; pulled high when nobody does.
    fn update_miso(&mut self, alive: Alive, edges: &mut Vec<(u8, bool)>) {
        let Some(pin) = self.miso else { return };
        let mut level = true;
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Card(c) if !c.cs_level && alive.card && c.card.lock().unwrap().is_some() => { level = c.out & (0x80 >> c.nbits) != 0; break; }
                SpiSlave::Panel(p) if !p.cs_level && p.panel.reading() => { level = p.panel.out_level(); break; }
                _ => {}
            }
        }
        if level != self.miso_level { self.miso_level = level; edges.push((pin, level)); }
    }

    /// The BUSY outputs of the panels that have one, as they are now.
    pub fn update_busy(&mut self, edges: &mut Vec<(u8, bool)>) {
        for slave in &mut self.slaves {
            if let SpiSlave::Panel(PanelPort { panel, busy: Some(pin), busy_level, .. }) = slave {
                let level = panel.busy().unwrap_or(false);
                if level != *busy_level { *busy_level = level; edges.push((*pin, level)); }
            }
            if let SpiSlave::Device(DevicePort { dev, busy: Some(pin), busy_level, .. }) = slave {
                let level = dev.lock().unwrap().busy();
                if level != *busy_level { *busy_level = level; edges.push((*pin, level)); }
            }
        }
    }
    /// Levels the bus's slaves drive on input pins: MISO, BUSY.
    pub fn input_levels(&self, v: &mut Vec<(u8, bool)>) {
        if let Some(pin) = self.miso { v.push((pin, self.miso_level)); }
        for slave in &self.slaves {
            if let SpiSlave::Panel(PanelPort { busy: Some(pin), busy_level, .. }) = slave { v.push((*pin, *busy_level)); }
            if let SpiSlave::Panel(PanelPort { te: Some(pin), te_level, .. }) = slave { v.push((*pin, *te_level)); }
            if let SpiSlave::Device(DevicePort { busy: Some(pin), busy_level, .. }) = slave { v.push((*pin, *busy_level)); }
        }
    }
    /// Time passes for the panels (refreshes in progress finish).
    pub fn advance(&mut self, now_ns: u64, edges: &mut Vec<(u8, bool)>) {
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Panel(p) => p.panel.advance(now_ns),
                SpiSlave::Device(d) => d.dev.lock().unwrap().advance(now_ns),
                SpiSlave::Card(_) => {}
            }
        }
        self.update_busy(edges);
    }

    /// A transaction of the SoC's i80 LCD controller; false when it is not for this bus. The
    /// panel takes each phase's words as bytes on its D0..D7 with D/C at the phase's level,
    /// where the controller drives the D/C pin (else at the level the pin holds as a GPIO).
    pub fn exchange_i80(&mut self, t: &I80Transfer, alive: Alive) -> bool {
        if self.parallel.is_empty() || self.sclk >= 64 || t.pins.wr & (1u64 << self.sclk) == 0 { return false; }
        let target = self.slaves.iter().position(|s| matches!(s, SpiSlave::Panel(p) if p.cs == NO_PIN || (p.cs < crate::EXT_PIN && t.pins.cs & (1u64 << p.cs) != 0)))
            .or_else(|| self.slaves.iter().position(|s| matches!(s, SpiSlave::Panel(p) if held(p.cs, p.cs_level))));
        let Some(SpiSlave::Panel(p)) = target.and_then(|i| self.slaves.get_mut(i)) else { return false };
        if !alive.panel { return true; }
        let dc_driven = p.dc < 64 && t.pins.dc & (1u64 << p.dc) != 0;
        for phase in t.phases {
            if dc_driven { p.panel.set_dc(phase.dc); }
            let bytes: Vec<u8> = phase.words.iter().map(|&w| t.pins.on_lines(w, &self.parallel) as u8).collect();
            p.panel.write_bits(&bytes, bytes.len() * 8);
        }
        // the controller's select goes high when the transaction ends
        if p.cs_level { p.panel.deselect(); }
        true
    }

    /// A transaction of an SPI controller. `None` when it is not for a slave of this bus.
    pub fn exchange(&mut self, t: &SpiTransfer, alive: Alive) -> Option<Vec<u8>> {
        if !self.parallel.is_empty() { return None; }
        // a clock an expander drives (from `EXT_PIN` up) is on no pin of the SoC's controllers
        if t.pins.sclk != 0 && (self.sclk >= crate::EXT_PIN || t.pins.sclk & (1u64 << self.sclk) == 0) { return None; }
        let rx_bytes = t.rx_bits.div_ceil(8);
        let cs_of = |s: &SpiSlave| match s { SpiSlave::Panel(p) => (p.cs, p.cs_level), SpiSlave::Card(c) => (c.cs, c.cs_level), SpiSlave::Device(d) => (d.cs, d.cs_level) };
        // a slave without a select pin (tied low) takes every transfer on its bus
        let target = self.slaves.iter().position(|s| { let cs = cs_of(s).0; cs == NO_PIN || driven(t, cs) })
            // a select the controller drives that reaches no slave here (its CS signal routed to
            // a pin nothing on this bus listens to) leaves the held one selected
            .or_else(|| self.slaves.iter().position(|s| { let (cs, level) = cs_of(s); held(cs, level) }));
        let Some(target) = target else { return None };
        if let Some(slave) = self.slaves.get_mut(target) {
            match slave {
                SpiSlave::Panel(p) => {
                    if !alive.panel { return Some(vec![0xff; rx_bytes]); }
                    let panel = &mut p.panel;
                    // a full-duplex transfer while the panel answers a read command is the master clocking
                    // the answer in: what it shifts out meanwhile is filler, not a command
                    let rx = if t.full_duplex && t.rx_bits > 0 && panel.dc() && panel.reading() {
                        panel.read_bits(t.rx_bits)
                    } else {
                        panel.write_bits(t.pre, t.pre_bits);
                        if t.dummy_bits > 0 { panel.read_bits(t.dummy_bits); }
                        panel.write_bits(t.tx, t.tx_bits);
                        if t.rx_bits > 0 && !t.full_duplex { panel.read_bits(t.rx_bits) } else { vec![0; rx_bytes] }
                    };
                    // a chip select the controller drives itself is released when the transaction ends,
                    // unless it is told to keep it
                    if p.cs_level && !t.cs_keep { p.panel.deselect(); }
                    return Some(rx);
                }
                SpiSlave::Device(d) => {
                    if esp_periph::audit::coverage() { esp_periph::audit::note_part(d.chip, 1); }
                    let mut tx = t.pre[..(t.pre_bits / 8).min(t.pre.len())].to_vec();
                    tx.extend(std::iter::repeat_n(0xff, t.dummy_bits / 8));
                    tx.extend_from_slice(&t.tx[..(t.tx_bits / 8).min(t.tx.len())]);
                    let mut dev = d.dev.lock().unwrap();
                    // in full duplex the data phase's bytes come back, not the command's and address's
                    let skip = tx.len() - (t.tx_bits / 8).min(t.tx.len());
                    let rx = if t.full_duplex {
                        // a read with no data to send clocks out zeros for as long as it reads
                        if tx.len() < skip + rx_bytes { tx.resize(skip + rx_bytes, 0); }
                        let all = dev.transfer(&tx, tx.len(), true);
                        let mut rx: Vec<u8> = all.into_iter().skip(skip).take(rx_bytes).collect();
                        rx.resize(rx_bytes, 0xff);
                        rx
                    } else { dev.transfer(&tx, rx_bytes, false) };
                    // a select the controller drives ends the transaction with it
                    if d.cs_level && !t.cs_keep { dev.deselect(); }
                    return Some(rx);
                }
                SpiSlave::Card(c) => {
                    let software_cs = !c.cs_level;
                    let mut slot = c.card.lock().unwrap();
                    let Some(card) = slot.as_mut().filter(|_| alive.card) else { return Some(vec![0xff; rx_bytes]) };
                    for &b in &t.pre[..(t.pre_bits / 8).min(t.pre.len())] { card.xfer(b); }
                    for _ in 0..t.dummy_bits / 8 { card.xfer(0xff); }
                    let tx = &t.tx[..(t.tx_bits / 8).min(t.tx.len())];
                    let mut rx = Vec::with_capacity(rx_bytes);
                    if t.full_duplex {
                        for i in 0..tx.len().max(rx_bytes) {
                            let r = card.xfer(tx.get(i).copied().unwrap_or(0xff));
                            if i < rx_bytes { rx.push(r); }
                        }
                    } else {
                        for &b in tx { card.xfer(b); }
                        for _ in 0..rx_bytes { rx.push(card.xfer(0xff)); }
                    }
                    if !software_cs && !t.cs_keep { card.deselect(); }
                    return Some(rx);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::SpiPins;
    const ON: Alive = Alive { panel: true, card: true };
    fn transfer<'a>(cs: u8, tx: &'a [u8], cs_keep: bool) -> SpiTransfer<'a> {
        SpiTransfer { host: 2, pins: SpiPins { sclk: 1 << 11, mosi: 1 << 4, miso: None, cs: 1 << cs }, pre: &[], pre_bits: 0, dummy_bits: 0,
                      tx, tx_bits: tx.len() * 8, rx_bits: 0, full_duplex: false, cs_keep }
    }

    #[test]
    fn a_qspi_header_and_its_data_are_one_selection_while_cs_is_kept() {
        let mut bus = SpiBus::new(11, 4, None).panel(chips::display::co5300::CO5300, 12, NO_PIN);
        for (hdr, data) in [([0x02, 0, 0x11, 0], &[][..]), ([0x02, 0, 0x29, 0], &[]), ([0x02, 0, 0x51, 0], &[0xff]), ([0x02, 0, 0x3a, 0], &[0x55]), ([0x32, 0, 0x2c, 0], &[0xf8, 0x00])] {
            // esp_lcd: the header with CS_KEEP_ACTIVE, then the data, which releases it
            bus.exchange(&transfer(12, &hdr, !data.is_empty()), ON).unwrap();
            if !data.is_empty() { bus.exchange(&transfer(12, data, false), ON).unwrap(); }
        }
        let p = bus.panel_ref().unwrap();
        assert_eq!(p.frame()[0], 0xf800);
        // without the kept select the data would have been a header of its own
        bus.exchange(&transfer(12, &[0x02, 0, 0x28, 0], false), ON);
        bus.exchange(&transfer(12, &[0x02, 0, 0x29, 0], false), ON);
        assert!(bus.panel_ref().unwrap().status().on);
    }

    #[test]
    fn a_select_an_expander_holds_low_takes_the_controller_s_transfers() {
        let (cs, dc) = (crate::EXT_PIN + 3, 5u8);
        let mut bus = SpiBus::new(11, 4, None).panel(chips::display::ILI9342C, cs, dc);
        let mut t = transfer(0, &[0x29], false);
        t.pins.cs = 0;                                             // the controller drives no select
        bus.pin_change(dc, false, ON, &mut Vec::new());
        assert!(bus.exchange(&t, ON).is_none(), "deselected: not ours");
        bus.pin_change(cs, false, ON, &mut Vec::new());
        assert!(bus.exchange(&t, ON).is_some());
        assert!(bus.panel_ref().unwrap().status().on, "DISPON reached the panel");
    }

    /// The Korvo-2: the controller's CS signal still goes to pins of the SoC that nothing on
    /// this bus listens to, while the expander holds the panel's select low.
    #[test]
    fn a_held_select_takes_transfers_whose_controller_select_reaches_no_slave() {
        let (cs, dc) = (crate::EXT_PIN + 3, 5u8);
        let mut bus = SpiBus::new(11, 4, None).panel(chips::display::ILI9342C, cs, dc);
        let mut t = transfer(0, &[0x29], false);
        t.pins.cs = (1 << 2) | (1 << 46);
        bus.pin_change(dc, false, ON, &mut Vec::new());
        bus.pin_change(cs, false, ON, &mut Vec::new());
        assert!(bus.exchange(&t, ON).is_some());
        assert!(bus.panel_ref().unwrap().status().on, "DISPON reached the panel");
    }

    /// The 3-wire SPI of an expander hears no transaction of the SoC's controllers, whatever pin
    /// their clock is on, and one whose clock is the pin a wrapped shift would name.
    #[test]
    fn a_bus_on_an_expander_hears_no_controller() {
        let mut bus = SpiBus::new(crate::EXT_PIN + 11, crate::EXT_PIN + 4, None).panel(chips::display::ILI9342C, NO_PIN, NO_PIN);
        let t = transfer(12, &[0x29], false);
        assert_eq!(t.pins.sclk, 1 << 11);
        assert!(bus.exchange(&t, ON).is_none());
        assert!(!bus.panel_ref().unwrap().status().on);
    }

    #[test]
    fn a_panel_pulses_te_once_a_frame_after_teon() {
        let mut bus = SpiBus::new(11, 4, None).panel(chips::display::co5300::CO5300, 12, NO_PIN).te(13);
        let mut edges = Vec::new();
        bus.update_te(0, ON, &mut edges);
        assert!(edges.is_empty() && bus.next_te_edge(0, ON).is_none(), "TE stays low until it is switched on");
        for hdr in [[0x02, 0, 0x11, 0], [0x02, 0, 0x35, 0]] { bus.exchange(&transfer(12, &hdr, true), ON).unwrap(); bus.exchange(&transfer(12, &[0], false), ON); }
        bus.update_te(100, ON, &mut edges);
        assert_eq!(edges, [(13, true)], "high in the blanking at the start of a frame");
        let fall = bus.next_te_edge(100, ON).unwrap();
        bus.update_te(fall, ON, &mut edges);
        assert_eq!(edges.last(), Some(&(13, false)));
        assert_eq!(bus.next_te_edge(fall, ON), Some(chips::display::TE_FRAME_NS), "and high again a frame later");
    }

    /// A select tied low: the panel takes the transactions without a CS pin (Freenove's 1.14"
    /// media board) and keeps its command state between them.
    #[test]
    fn a_panel_without_a_select_line_takes_every_transaction() {
        let dc = 5u8;
        let mut bus = SpiBus::new(11, 4, None).panel(chips::display::st7789::ST7789, NO_PIN, dc);
        let mut edges = Vec::new();
        let none = SpiTransfer { host: 3, pins: SpiPins { sclk: 1 << 11, mosi: 1 << 4, miso: None, cs: 0 }, pre: &[], pre_bits: 0, dummy_bits: 0, tx: &[0x11], tx_bits: 8, rx_bits: 0, full_duplex: false, cs_keep: false };
        bus.pin_change(dc, false, ON, &mut edges);
        assert!(bus.exchange(&none, ON).is_some());
        bus.exchange(&SpiTransfer { tx: &[0x29], ..none }, ON);
        // the clock's level changing between transactions shifts nothing in
        bus.pin_change(11, true, ON, &mut edges); bus.pin_change(11, false, ON, &mut edges);
        assert!(bus.panel_ref().unwrap().status().on);
    }

    #[test]
    fn an_epaper_drives_busy_while_it_refreshes() {
        let (dc, busy) = (5u8, 6u8);
        let mut bus = SpiBus::new(11, 4, None).panel_with_busy(chips::display::ssd1681::SSD1681, 12, dc, busy);
        let mut edges = Vec::new();
        let send = |bus: &mut SpiBus, c: u8, params: &[u8], edges: &mut Vec<(u8, bool)>| {
            bus.pin_change(dc, false, ON, edges); bus.exchange(&transfer(12, &[c], false), ON);
            bus.pin_change(dc, true, ON, edges); if !params.is_empty() { bus.exchange(&transfer(12, params, false), ON); }
            bus.update_busy(edges);
        };
        send(&mut bus, 0x22, &[0xf7], &mut edges);
        send(&mut bus, 0x20, &[], &mut edges);
        assert_eq!(edges, [(busy, true)]);
        let mut v = Vec::new(); bus.input_levels(&mut v);
        assert!(v.contains(&(busy, true)));
        edges.clear();
        bus.advance(3_000_000_000, &mut edges);
        assert_eq!(edges, [(busy, false)]);
    }
}
