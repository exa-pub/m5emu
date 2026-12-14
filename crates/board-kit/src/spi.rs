//! An SPI bus of a board: clock and data pins, and the slaves on it with their select pins.
//! Firmware reaches the slaves two ways and uses both: through an SPI controller (one
//! `SpiTransfer` per transaction), and by toggling the pins as GPIOs — display drivers
//! identify the panel that way, and wake a storage card that way, before any controller is
//! configured. A display that answers on its data pin (3-wire) is read back on MOSI.
use chips::display::{Panel, PanelSpec};
use chips::storage::sdcard::SdCard;
use esp_soc::board::SpiTransfer;

pub struct PanelPort { pub panel: Panel, pub cs: u8, pub dc: u8, cs_level: bool }
pub struct CardPort { pub card: Option<SdCard>, pub cs: u8, cs_level: bool, shift: u8, nbits: u8, out: u8 }
pub enum SpiSlave { Panel(PanelPort), Card(CardPort) }

/// Which slaves have power and are out of reset right now.
#[derive(Clone, Copy)]
pub struct Alive { pub panel: bool, pub card: bool }

pub struct SpiBus {
    pub sclk: u8,
    pub mosi: u8,
    pub miso: Option<u8>,
    pub slaves: Vec<SpiSlave>,
    sclk_level: bool,
    mosi_level: bool,
    pub miso_level: bool,
}

impl SpiBus {
    pub fn new(sclk: u8, mosi: u8, miso: Option<u8>) -> Self { SpiBus { sclk, mosi, miso, slaves: Vec::new(), sclk_level: false, mosi_level: false, miso_level: true } }
    pub fn panel(mut self, spec: PanelSpec, cs: u8, dc: u8) -> Self { self.slaves.push(SpiSlave::Panel(PanelPort { panel: Panel::new(spec), cs, dc, cs_level: true })); self }
    pub fn card(mut self, cs: u8, card: Option<SdCard>) -> Self { self.slaves.push(SpiSlave::Card(CardPort { card, cs, cs_level: true, shift: 0, nbits: 0, out: 0xff })); self }

    pub fn panel_ref(&self) -> Option<&Panel> { self.slaves.iter().find_map(|s| match s { SpiSlave::Panel(p) => Some(&p.panel), _ => None }) }
    pub fn panel_mut(&mut self) -> Option<&mut Panel> { self.slaves.iter_mut().find_map(|s| match s { SpiSlave::Panel(p) => Some(&mut p.panel), _ => None }) }
    pub fn card_slot(&mut self) -> Option<&mut Option<SdCard>> { self.slaves.iter_mut().find_map(|s| match s { SpiSlave::Card(c) => Some(&mut c.card), _ => None }) }
    pub fn card_ref(&self) -> Option<&Option<SdCard>> { self.slaves.iter().find_map(|s| match s { SpiSlave::Card(c) => Some(&c.card), _ => None }) }

    /// A line driven as a GPIO changed. What the slaves drive back is appended to `edges`.
    pub fn pin_change(&mut self, pin: u8, level: bool, alive: Alive, edges: &mut Vec<(u8, bool)>) {
        let mut ours = pin == self.sclk || pin == self.mosi;
        let rising = pin == self.sclk && level && !self.sclk_level;
        if pin == self.sclk { self.sclk_level = level; }
        if pin == self.mosi { self.mosi_level = level; }
        let (mosi, mosi_pin) = (self.mosi_level, self.mosi);
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Panel(p) => {
                    if pin == p.cs { ours = true; p.cs_level = level; if level { p.panel.deselect(); } }
                    if pin == p.dc { ours = true; p.panel.dc = level; }
                    if rising && !p.cs_level && alive.panel {
                        // the panel answers on its data line as well as on SDO: firmware reads either
                        if let Some(out) = p.panel.clock(mosi) { edges.push((mosi_pin, out)); }
                    }
                }
                SpiSlave::Card(c) => {
                    let present = alive.card && c.card.is_some();
                    if pin == c.cs {
                        ours = true;
                        c.cs_level = level; c.nbits = 0; c.shift = 0;
                        match &mut c.card { Some(card) if level => card.deselect(), Some(card) if present => c.out = card.peek(), _ => c.out = 0xff }
                    }
                    if rising && !c.cs_level {
                        c.shift = (c.shift << 1) | mosi as u8;
                        c.nbits += 1;
                        if c.nbits == 8 {
                            let byte = c.shift;
                            c.nbits = 0; c.shift = 0;
                            c.out = match &mut c.card { Some(card) if present => { card.xfer(byte); card.peek() } _ => 0xff };
                        }
                    }
                }
            }
        }
        if ours { self.update_miso(alive, edges); }
    }

    /// MISO as the selected slave drives it; pulled high when nobody does.
    fn update_miso(&mut self, alive: Alive, edges: &mut Vec<(u8, bool)>) {
        let Some(pin) = self.miso else { return };
        let mut level = true;
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Card(c) if !c.cs_level && alive.card && c.card.is_some() => { level = c.out & (0x80 >> c.nbits) != 0; break; }
                SpiSlave::Panel(p) if !p.cs_level && p.panel.reading() => { level = p.panel.out_level(); break; }
                _ => {}
            }
        }
        if level != self.miso_level { self.miso_level = level; edges.push((pin, level)); }
    }

    /// A transaction of an SPI controller. `None` when it is not for a slave of this bus.
    pub fn exchange(&mut self, t: &SpiTransfer, alive: Alive) -> Option<Vec<u8>> {
        if t.pins.sclk != 0 && t.pins.sclk & (1u64 << self.sclk) == 0 { return None; }
        let rx_bytes = t.rx_bits.div_ceil(8);
        for slave in &mut self.slaves {
            match slave {
                SpiSlave::Panel(p) if t.pins.cs & (1u64 << p.cs) != 0 => {
                    if !alive.panel { return Some(vec![0xff; rx_bytes]); }
                    // a full-duplex transfer while the panel answers a read command is the master clocking
                    // the answer in: what it shifts out meanwhile is filler, not a command
                    let rx = if t.full_duplex && t.rx_bits > 0 && p.panel.dc && p.panel.reading() {
                        p.panel.read_bits(t.rx_bits)
                    } else {
                        panel_write(&mut p.panel, t.pre, t.pre_bits);
                        if t.dummy_bits > 0 { p.panel.read_bits(t.dummy_bits); }
                        panel_write(&mut p.panel, t.tx, t.tx_bits);
                        if t.rx_bits > 0 && !t.full_duplex { p.panel.read_bits(t.rx_bits) } else { vec![0; rx_bytes] }
                    };
                    // a chip select the controller drives itself is released when the transaction ends
                    if p.cs_level { p.panel.deselect(); }
                    return Some(rx);
                }
                SpiSlave::Card(c) if t.pins.cs & (1u64 << c.cs) != 0 => {
                    let software_cs = !c.cs_level;
                    let Some(card) = c.card.as_mut().filter(|_| alive.card) else { return Some(vec![0xff; rx_bytes]) };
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
                    if !software_cs { card.deselect(); }
                    return Some(rx);
                }
                _ => {}
            }
        }
        None
    }
}

fn panel_write(panel: &mut Panel, bytes: &[u8], bits: usize) {
    if bits == 0 { return; }
    if bits % 8 == 0 {
        let data = &bytes[..(bits / 8).min(bytes.len())];
        if panel.dc { panel.write_data(data); } else { for &b in data { panel.write_byte(b); } }
    } else {
        for i in 0..bits.min(bytes.len() * 8) { panel.clock(bytes[i / 8] & (0x80 >> (i % 8)) != 0); }
    }
}
