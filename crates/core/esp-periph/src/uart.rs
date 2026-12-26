//! UART: TX to the host console, RX from it through the 128-byte receive FIFO. The register
//! map differs a little between the chips — field widths, where rxfifo_rst sits — so the chip
//! crate picks a [`UartLayout`].
//!
//! What is written is sent at once unless the chip crate gives the UART its source clock
//! ([`Uart::set_tx_clock`]): then each byte takes its frame's time on the line (start bit, CONF0
//! `bit_num` data bits, the parity bit, `stop_bit_num` stop bits) at the baud of CLKDIV and
//! CLKDIV_FRAG, and STATUS `txfifo_cnt` (bits 16 and up on every chip) counts the bytes behind the
//! one on the line, whose frame ST_UTX_OUT shows. TXFIFO_EMPTY is raised while that count is at or
//! under CONF1 `txfifo_empty_thrhd`; TX_DONE is raised by the end of the last frame and cleared by
//! INT_CLR (the ESP32's ROM clears it, waits for the FIFO and then for TX_DONE to be down:
//! `uart_tx_wait_idle`).
use std::collections::VecDeque;
use crate::device::{Device, WriteEffect};
use crate::fabric::{Edge, PadDevice, When, MAX_EDGES};
use crate::regram::RegRam;
use crate::Gpio;

const RX_FIFO_SIZE: usize = 128;
/// What the transmitter holds: its FIFO of 128 and the byte on the line.
const TX_HOLDS: u64 = 128 + 1;
const INT_RXFIFO_FULL: u32 = 1 << 0;
const INT_TXFIFO_EMPTY: u32 = 1 << 1;
pub const INT_FRM_ERR: u32 = 1 << 3;
const INT_RXFIFO_OVF: u32 = 1 << 4;
/// RXFIFO_TOUT (bit 8 on the S3/C3/C6 maps): silicon raises it once the line has been idle for
/// rx_tout_thrhd symbols with bytes still in the FIFO. The IDF / Arduino drivers rely on it to
/// pick up short messages below rxfifo_full_thrhd (a one-character command). Modelled as a level
/// with no idle delay: raised while the FIFO holds bytes, so the driver's ISR drains them — but not
/// while a UART of the chip is still sending more (`hear`): the line is not idle then.
const INT_RXFIFO_TOUT: u32 = 1 << 8;
const INT_TX_DONE: u32 = 1 << 14;

/// What differs between the chips' UART register maps (IDF `uart_reg.h` per chip).
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct UartLayout {
    /// CONF1 rxfifo_full_thrhd: mask of the field at bit 0; txfifo_empty_thrhd starts right above it
    pub thrhd_mask: u32,
    /// CONF0 (CONF0_SYNC on the C6) rxfifo_rst bit
    pub rxfifo_rst: u32,
    /// STATUS rxfifo_cnt: mask of the field at bit 0
    pub rxfifo_cnt_mask: u32,
    /// the baud detector: its enable (register, bit), LOWPULSE, HIGHPULSE, RXD_CNT, POSPULSE and
    /// NEGPULSE, and the largest time they hold
    pub autobaud: (u32, u32, [u32; 5], u32),
    /// CONF0.LOOPBACK: what is sent comes back
    pub loopback: u32,
    /// the register with ST_UTX_OUT: STATUS (bits 24 to 27) or FSM_STATUS (bits 4 to 7)
    pub fsm: u32,
    /// clock ticks a pulse on the detector's registers is shorter than on the line (`Uart::input`)
    pub pulse_short: u32,
}
impl UartLayout {
    pub const S3: UartLayout = UartLayout { thrhd_mask: 0x3ff, rxfifo_rst: 1 << 17, rxfifo_cnt_mask: 0x3ff, autobaud: (0x20, 1 << 27, [0x28, 0x2c, 0x30, 0x70, 0x74], 0xfff), loopback: 1 << 14, fsm: 0x6c, pulse_short: 1 };
    pub const C3: UartLayout = UartLayout { thrhd_mask: 0x1ff, rxfifo_rst: 1 << 17, rxfifo_cnt_mask: 0x3ff, autobaud: (0x20, 1 << 27, [0x28, 0x2c, 0x30, 0x70, 0x74], 0xfff), loopback: 1 << 14, fsm: 0x6c, pulse_short: 1 };
    pub const C6: UartLayout = UartLayout { thrhd_mask: 0xff, rxfifo_rst: 1 << 22, rxfifo_cnt_mask: 0xff, autobaud: (0x20, 1 << 19, [0x7c, 0x80, 0x84, 0x74, 0x78], 0xfff), loopback: 1 << 12, fsm: 0x70, pulse_short: 1 };
}

/// The baud detector (AUTOBAUD_EN): counts the edges of the receive line and keeps the shortest
/// low and high pulse and the shortest time between two rising and two falling edges, in ticks
/// of the UART's clock.
#[derive(Clone, Copy, emu_snap::Snap)]
struct Autobaud {
    on: bool,
    /// what the five registers read
    min: [u32; 5],
    /// bus cycle of the last edge, the last rising and the last falling one
    last: Option<u64>, rise: Option<u64>, fall: Option<u64>,
}
impl Autobaud { fn reset(on: bool, max: u32) -> Autobaud { Autobaud { on, min: [max, max, 0, max, max], last: None, rise: None, fall: None } } }

// ------------------------------------------------------------------ UART
#[derive(emu_snap::Snap)]
pub struct Uart {
    pub tx_out: Vec<u8>, pub int_raw: u32, pub int_ena: u32, layout: UartLayout, rx: VecDeque<u8>, ram: RegRam,
    /// (UART source clock, rate of the `Systimer` clock domain) in Hz, when transmission takes time
    tx_clock: Option<(u64, u64)>,
    /// `Systimer` ticks until the bytes in the transmit FIFO have left, and each byte's share
    tx_busy: u64, tx_byte_ticks: u64,
    /// ticks until an uncovered RXFIFO_FULL is an interrupt (`uncover`)
    settle: u64,
    autobaud: Autobaud,
    /// bus cycles in a tick of the UART's clock, for the baud detector (three: 80 MHz of 240)
    pub cycles_per_tick: f64,
    /// bytes in the transmit FIFO somebody listens to: the UART itself (LOOPBACK) or, while
    /// `tapped`, receivers whose input the matrix takes from its transmit pad; those get `left`
    flight: VecDeque<u8>, pub tapped: bool, pub left: Vec<u8>,
    /// somebody follows TXD edge by edge, and the edges for them
    followed: bool, edges: Vec<Edge>,
    /// the receive line carries more bytes of a sender on this chip
    rx_busy: bool,
    /// what a host at the other end of the line gets, each byte with the baud it was sent at;
    /// `None` while nobody is there
    #[snap(skip)]
    line: Option<Vec<(u8, u32)>>,
}
impl Uart {
    pub fn new(layout: UartLayout) -> Self {
        Uart { tx_out: Vec::new(), int_raw: 0, int_ena: 0, layout, rx: VecDeque::new(), ram: RegRam::new(), tx_clock: None, tx_busy: 0, tx_byte_ticks: 0, settle: 0, autobaud: Autobaud::reset(false, layout.autobaud.3), cycles_per_tick: 3.0, flight: VecDeque::new(), tapped: false, left: Vec::new(), followed: false, edges: Vec::new(), rx_busy: false, line: None }
    }
    /// The source clock `clock` selects of `sources`, after its divider (UART_CLK_CONF on the S3 and
    /// C3, PCR_UARTn_SCLK_CONF on the C5 and C6: SCLK_DIV_NUM 19:12, _A 11:6, _B 5:0, SCLK_SEL 21:20).
    pub fn sclk_hz(clock: u32, sources: [u64; 4]) -> u64 {
        let (den, num, whole) = ((clock & 63) as u64, (clock >> 6 & 63) as u64, (clock >> 12 & 255) as u64 + 1);
        let source = sources[(clock >> 20 & 3) as usize];
        if den == 0 { source / whole } else { source * den / (whole * den + num) }
    }
    fn listened(&self) -> bool { self.tapped || self.followed || self.ram.read(0x20) & self.layout.loopback != 0 }
    /// The bytes that have left the FIFO by now reach who listens.
    fn land(&mut self) {
        while self.flight.len() > self.tx_line() as usize {
            let b = self.flight.pop_front().unwrap();
            if self.followed { self.frame_edges(b); }
            if self.ram.read(0x20) & self.layout.loopback != 0 { self.hear(&[b], !self.flight.is_empty()); }
            if self.tapped { self.left.push(b); }
        }
    }
    /// The edges of byte `b`, which has just left with those after it in `flight` still to go: the
    /// start bit low, the data bits from the lowest, the line high again (parity is left out).
    fn frame_edges(&mut self, b: u8) {
        let Some((_, tick_hz)) = self.tx_clock else { return };
        let bits = 5 + (self.ram.read(0x20) >> 2 & 3);
        let line = (b as u32 & ((1 << bits) - 1)) << 1 | 1 << (bits + 1);
        // the frame ended this many ticks ago; a bit's time of the whole frame's
        let end = (self.flight.len() as u64 * self.tx_byte_ticks).saturating_sub(self.tx_busy);
        let frame = bits as u64 + 2;
        let mut level = true;
        for bit in 0..frame {
            let next = line >> bit & 1 != 0;
            if next != level && self.edges.len() < MAX_EDGES {
                let ago = end as u128 * frame as u128 + ((frame - bit) * self.tx_byte_ticks) as u128;
                self.edges.push(Edge { ago_ps: (ago * 1_000_000_000_000 / (frame as u128 * tick_hz as u128)) as u64, out: 0, level: next });
                level = next;
            }
        }
    }
    /// Transmission takes time from now on: `sclk_hz` is the UART's source clock after the
    /// chip's divider, `tick_hz` the rate of the `Systimer` clock domain the bus ticks it in.
    pub fn set_tx_clock(&mut self, sclk_hz: u64, tick_hz: u64) { self.tx_clock = (sclk_hz > 0 && tick_hz > 0).then_some((sclk_hz, tick_hz)); }
    /// The UART runs from a clock of `sclk_hz`, after the chip's divider, on a bus of `bus_hz` whose
    /// `Systimer` domain divides it by `systimer`: how long a byte takes, and the baud detector's ticks.
    pub fn set_source(&mut self, sclk_hz: u64, bus_hz: u64, systimer: u64) {
        self.set_tx_clock(sclk_hz, bus_hz / systimer);
        self.cycles_per_tick = bus_hz as f64 / sclk_hz.max(1) as f64;
    }
    /// The baud the divider makes of the source clock; `None` without either.
    pub fn line_baud(&self) -> Option<u32> {
        let (sclk, _) = self.tx_clock?;
        let div = self.ram.read(0x14);
        let div16 = (div & 0xf_ffff) as u64 * 16 + ((div >> 20) & 15) as u64;
        (div16 != 0).then(|| (sclk * 16 / div16) as u32)
    }
    /// The bytes sent since the last call, with the baud of each, for a host on the line; the first
    /// call puts it there.
    pub fn take_line(&mut self) -> Vec<(u8, u32)> { std::mem::take(self.line.get_or_insert_with(Vec::new)) }
    /// The host has gone.
    pub fn leave_line(&mut self) { self.line = None; }
    /// A frame came in without its stop bit.
    pub fn framing_error(&mut self) { self.int_raw |= INT_FRM_ERR; }
    /// A byte from outside ends its frame (8 data bits, one stop bit) at bus cycle `end`: its edges
    /// for the baud detector. The character itself comes through `host_input`.
    pub fn line_edges(&mut self, byte: u8, baud: u32, bus_hz: u64, end: u64) {
        if !self.autobaud.on || baud == 0 { return; }
        let bit = |n: u64| end.saturating_sub((10 - n) * bus_hz / baud as u64);
        let line = (byte as u32) << 1 | 1 << 9;
        let mut level = true;
        for n in 0..10 {
            let next = line >> n & 1 != 0;
            if next != level { self.input(0, next, When { at: bit(n), ago_ps: 0 }); level = next; }
        }
    }
    /// `Systimer` ticks one byte takes on the line: the frame (start, data, parity and stop bits
    /// of CONF0) at sclk × 16 / (CLKDIV × 16 + CLKDIV_FRAG).
    fn byte_ticks(&self) -> u64 {
        let Some((sclk, tick)) = self.tx_clock else { return 0 };
        let div = self.ram.read(0x14);
        // CLKDIV has 20 bits on the ESP32, 12 after it with the rest reserved
        let div16 = (div & 0xf_ffff) as u64 * 16 + ((div >> 20) & 15) as u64;
        if div16 == 0 { return 0; }
        let conf0 = self.ram.read(0x20);
        // half bits: start, 5..8 data bits, parity, 1 / 1.5 / 2 stop bits
        let stop = match (conf0 >> 4) & 3 { 2 => 3, 3 => 4, _ => 2 };
        let half_bits = 2 + 2 * (5 + ((conf0 >> 2) & 3) as u64) + 2 * ((conf0 >> 1) & 1) as u64 + stop;
        (half_bits * tick * div16).div_ceil(2 * 16 * sclk)
    }
    /// Bytes not yet sent, the one on the line included.
    fn tx_line(&self) -> u32 { if self.tx_byte_ticks == 0 { 0 } else { self.tx_busy.div_ceil(self.tx_byte_ticks).min(TX_HOLDS) as u32 } }
    /// Bytes in the transmit FIFO, behind the one on the line.
    fn tx_count(&self) -> u32 { self.tx_line().saturating_sub(1) }
    /// ST_UTX_OUT: the transmitter's state, 0 when it is idle (else shown as in its first data bit).
    fn tx_state(&self) -> u32 { if self.tx_busy > 0 { 2 } else { 0 } }
    fn tx_empty_threshold(&self) -> u32 { (self.ram.read(0x24) >> self.layout.thrhd_mask.count_ones()) & self.layout.thrhd_mask }
    fn raw(&self) -> u32 { self.int_raw | if self.tx_count() <= self.tx_empty_threshold() { INT_TXFIFO_EMPTY } else { 0 } }
    /// Bytes from the host into the receive FIFO; what does not fit is dropped and flagged RXFIFO_OVF.
    pub fn host_input(&mut self, data: &[u8]) { self.hear(data, false); }
    /// Bytes into the receive FIFO; `more` of them follow at once.
    fn hear(&mut self, data: &[u8], more: bool) {
        self.rx_busy = more;
        for &b in data {
            if self.rx.len() >= RX_FIFO_SIZE { self.int_raw |= INT_RXFIFO_OVF; break; }
            self.rx.push_back(b);
        }
        if data.is_empty() { self.refresh_rx_tout() } else { self.refresh_rx_full() }
    }
    /// CONF1 rxfifo_full_thrhd (the layout says how wide); the silicon reset value is 0x60, a
    /// driver that wants every byte sets 1. RXFIFO_FULL is a level at the threshold: INT_CLR takes it
    /// down only once the count is below ("this bit can be set only when data in Rx_FIFO is less than
    /// UART_RXFIFO_FULL_THRHD", ESP32 TRM v5.9, UART_INT_CLR_REG; taken for the others too).
    fn rx_full_threshold(&self) -> usize { ((self.ram.read(0x24) & self.layout.thrhd_mask) as usize).max(1) }
    fn refresh_rx_full(&mut self) {
        if self.rx.len() >= self.rx_full_threshold() { self.int_raw |= INT_RXFIFO_FULL; }
        self.refresh_rx_tout();
    }
    /// A register write that uncovers a waiting RXFIFO_FULL reaches the CPU as an interrupt after
    /// `WAY_NS`, and what the CPU does next comes first. The ESP32's mask ROM counts on it:
    /// `uart_buff_switch` enables the interrupt of a UART with bytes waiting one instruction before
    /// it notes the UART as the current one, and its handler loses what it reads from another.
    /// The time is a guess; other interrupts of the UART come at once.
    fn uncover(&mut self, was: bool) {
        const WAY_NS: u64 = 250;
        if !was && self.rx_full_line() { self.settle = self.tx_clock.map_or(0, |(_, tick_hz)| (WAY_NS * tick_hz).div_ceil(1_000_000_000) + 1); }
    }
    fn rx_full_line(&self) -> bool { self.int_raw & self.int_ena & INT_RXFIFO_FULL != 0 }
    fn refresh_rx_tout(&mut self) {
        if !self.rx.is_empty() && !self.rx_busy { self.int_raw |= INT_RXFIFO_TOUT; }
    }
    /// Configured baud, including the fractional UART and source-clock dividers.
    /// `clock` is CLK_CONF on S3/C3 or PCR_UARTn_SCLK_CONF on C6.
    pub fn baud(&self, clock: u32, rc_hz: u32) -> Option<u32> {
        let source = match (clock >> 20) & 3 { 1 => 80_000_000u64, 2 => rc_hz as u64, 3 => 40_000_000, _ => return None };
        let div = self.ram.read(0x14);
        let uart_div = (div & 0xfff) as u64 * 16 + ((div >> 20) & 15) as u64;
        if uart_div == 0 { return None; }
        let denominator = (clock & 63) as u64;
        let numerator = ((clock >> 6) & 63) as u64;
        let integer = ((clock >> 12) & 255) as u64 + 1;
        let (n, d) = if denominator == 0 { (integer, 1) } else { (integer * denominator + numerator, denominator) };
        Some((source * 16 * d / (n * uart_div)) as u32)
    }
    pub fn clock_config(&self) -> u32 { self.ram.read(0x78) }
    /// A register as last written (the layout's offsets are the chip's).
    pub fn reg(&self, off: u32) -> u32 { self.ram.read(off) }
    pub fn rx_pending(&self) -> usize { self.rx.len() }
    /// Classic ESP32 has a 20-bit divider and selects APB or the 1 MHz reference tick.
    /// ESP-IDF v5.5.4: components/soc/esp32/register/soc/uart_reg.h
    /// (UART_CLKDIV, UART_CLKDIV_FRAG, UART_TICK_REF_ALWAYS_ON) and
    /// components/soc/esp32/include/soc/soc.h (APB_CLK_FREQ, REF_CLK_FREQ).
    /// These fields match v4.4.8, where uart_reg.h is under include/soc/.
    /// Uses the nominal 80 MHz APB clock.
    pub fn classic_baud(&self) -> Option<u32> {
        let div = self.ram.read(0x14);
        let divisor = u64::from(div & 0xfffff) * 16 + u64::from((div >> 20) & 15);
        let source = if self.ram.read(0x20) & (1 << 27) != 0 { 80_000_000u64 } else { 1_000_000 };
        (divisor != 0).then(|| (source * 16 / divisor) as u32)
    }
    pub fn read(&mut self, off: u32) -> u32 {
        if let Some(i) = self.layout.autobaud.2.iter().position(|&o| o == off) { return self.autobaud.min[i]; }
        match off {
            0x0 => self.rx.pop_front().map_or(0, u32::from),
            0x4 => self.raw(),
            0x8 => self.raw() & self.int_ena,
            0xc => self.int_ena,
            // STATUS: rxfifo_cnt, txfifo_cnt, TXD/RTSN/DSRN idle levels as on silicon
            0x1c => 0xe000_c000 | (self.rx.len() as u32 & self.layout.rxfifo_cnt_mask) | self.tx_count() << 16 | if self.layout.fsm == 0x1c { self.tx_state() << 24 } else { 0 },
            o if o == self.layout.fsm => self.tx_state() << 4,
            0x98 => 0,                              // REG_UPDATE (C6 and later): the driver sets it and spins until hardware clears it
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        let (reg, bit, _, max) = self.layout.autobaud;
        if off == reg && (v & bit != 0) != self.autobaud.on { if v & bit != 0 { self.autobaud = Autobaud::reset(true, max); } else { self.autobaud.on = false; } }
        match off {
            0x0 => {
                self.tx_out.push(v as u8);
                if self.line.is_some() { let baud = self.line_baud().unwrap_or(0); self.line.as_mut().unwrap().push((v as u8, baud)); }
                let t = self.byte_ticks();
                if t > 0 { self.tx_byte_ticks = t; self.tx_busy = (self.tx_busy + t).min(t * TX_HOLDS); } else { self.int_raw |= INT_TX_DONE; }
                if self.listened() { self.flight.push_back(v as u8); self.land(); } else { self.flight.clear(); }
            }
            0xc => { let was = self.rx_full_line(); self.int_ena = v; self.uncover(was); }
            0x10 => { self.int_raw &= !v; self.refresh_rx_full(); }
            0x20 => {
                if v & self.layout.rxfifo_rst != 0 { self.rx.clear(); }                                 // CONF0 rxfifo_rst, txfifo_rst
                if v & self.layout.rxfifo_rst << 1 != 0 { self.flight.clear(); self.tx_busy = 0; self.rx_busy = false; }
                self.ram.write(off, v);
            }
            0x24 => { self.ram.write(off, v); self.refresh_rx_full(); }
            _ => self.ram.fallback_write(off, v),
        }
    }
    pub fn irq(&self) -> bool { self.raw() & self.int_ena & if self.settle > 0 { !INT_RXFIFO_FULL } else { !0 } != 0 }
}
/// The UARTs of a chip as pads connect them: one receives what another, or itself, transmits when
/// the matrix takes its RXD from a pad that carries the other's TXD. `signals`: UART n's RXD input
/// and TXD output, which have one number on every chip (`soc/gpio_sig_map.h`, UnRXD_IN_IDX and
/// UnTXD_OUT_IDX).
pub struct UartPads<'a, const N: usize> { pub uarts: [&'a mut Uart; N], pub gpio: &'a Gpio, pub signals: [u32; N] }
impl<const N: usize> UartPads<'_, N> {
    /// The matrix changed: which UARTs somebody hears (`Uart::tapped`).
    pub fn route(self) {
        for (uart, tx) in self.uarts.into_iter().zip(self.signals) {
            uart.tapped = self.signals.iter().any(|&rx| self.gpio.loops(rx, tx));
            uart.rx_busy = false;
        }
    }
    /// The bytes that have left a UART reach the receivers that hear it; whether any did.
    pub fn deliver(self) -> bool {
        let mut any = false;
        for from in 0..N {
            if self.uarts[from].left.is_empty() { continue; }
            any = true;
            let bytes = std::mem::take(&mut self.uarts[from].left);
            let more = !self.uarts[from].flight.is_empty();
            for to in 0..N { if self.gpio.loops(self.signals[to], self.signals[from]) { self.uarts[to].hear(&bytes, more); } }
        }
        any
    }
}
/// Output 0 is TXD, for who counts its edges (only of a pad the GPIO matrix drives: the console's,
/// a function of the IO MUX, shows none); input 0 is RXD, for the baud detector. The bytes
/// themselves come through `host_input` and go through `UartPads`.
impl PadDevice for Uart {
    fn level(&self, _: u32) -> bool { true }
    fn follow(&mut self, _: u32, every: Option<u32>) { self.followed = every.is_some(); }
    fn edges(&mut self) -> Option<&mut Vec<Edge>> { Some(&mut self.edges) }
    fn needs(&self, _: u32) -> Option<u32> { self.autobaud.on.then_some(1 << 20) }
    fn input(&mut self, _: u32, level: bool, When { at, .. }: When) {
        let (per, max) = (self.cycles_per_tick, self.layout.autobaud.3);
        let a = &mut self.autobaud;
        if !a.on { return; }
        let since = |t: Option<u64>| t.map_or(max, |t| ((at.saturating_sub(t) as f64 / per) as u64).min(max as u64) as u32);
        // a rising edge ends a low pulse; the first edge has none before it
        let pulse = usize::from(!level);
        // The registers show less than the pulse lasted: ESP-IDF adds 1 to each ("to always over-count
        // instead of under-count", uart_detect_bitrate_stop), as the ROMs from the S3 on do; the
        // ESP32's ROM adds 9 with GLITCH_FILT at 4 (uart_baudrate_detect), taken as twice the filter
        // and 1.
        let short = self.layout.pulse_short;
        a.min[pulse] = a.min[pulse].min(since(a.last).saturating_sub(short));
        a.min[2] = (a.min[2] + 1).min(0x3ff);
        a.last = Some(at);
        let same = if level { &mut a.rise } else { &mut a.fall };
        let between = since(*same);
        *same = Some(at);
        let k = if level { 3 } else { 4 };
        a.min[k] = a.min[k].min(between);
    }
}

impl Device for Uart {
    fn read(&mut self, off: u32) -> u32 { Uart::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Uart::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn clock(&self) -> Option<emu_core::ClockDomain> { (self.tx_busy > 0 || self.settle > 0).then_some(emu_core::ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) {
        self.settle = self.settle.saturating_sub(ticks);
        if self.tx_busy > 0 && self.tx_busy <= ticks { self.int_raw |= INT_TX_DONE; }
        self.tx_busy = self.tx_busy.saturating_sub(ticks);
        if !self.flight.is_empty() { self.land(); }
    }
    /// Of the transmitter only while its interrupt is enabled: polled output needs no deadline.
    fn has_deadline(&self) -> bool { self.settle > 0 || self.tx_busy > 0 && (self.int_ena & (INT_TXFIFO_EMPTY | INT_TX_DONE) != 0 || !self.flight.is_empty()) }
    /// When TXFIFO_EMPTY (the count falls to the threshold) or TX_DONE (the line falls idle) next rises.
    fn next_deadline(&self) -> Option<u64> {
        let settled = (self.settle > 0).then_some(self.settle);
        if self.tx_busy == 0 { return settled; }
        // each byte that leaves is one that arrives
        let sent = if !self.flight.is_empty() { (self.tx_busy - 1) % self.tx_byte_ticks + 1 } else {
            let empty_at = self.tx_busy.saturating_sub((self.tx_empty_threshold() as u64 + 1) * self.tx_byte_ticks);
            if self.int_ena & INT_TXFIFO_EMPTY != 0 && empty_at > 0 { empty_at } else { self.tx_busy }
        };
        Some(settled.map_or(sent, |t| t.min(sent)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_followed_transmitter_shows_its_frame() {
        let mut u = Uart::new(UartLayout::S3);
        for (off, v) in [(0x14, 694), (0x20, 3 << 2 | 1 << 4)] { u.write(off, v); }
        u.set_source(80_000_000, 240_000_000, 15);
        u.follow(0, Some(1));
        u.write(0, 0x05);
        let frame = Device::next_deadline(&u).unwrap();
        Device::tick(&mut u, frame);
        // start, 1, 0, 1, then five zeros, stop: 10 bits of 8.7 us
        let bit = |e: &Edge| ((frame * 62_500 - e.ago_ps) as f64 / (frame as f64 * 6_250.0)).round() as u32;
        assert_eq!(u.edges.iter().map(|e| (bit(e), e.level)).collect::<Vec<_>>(), [(0, false), (1, true), (2, false), (3, true), (4, false), (9, true)]);
    }
    /// ESP-IDF's "uart tx with ringbuffer test": the receive timeout waits for the end of what comes.
    #[test]
    fn bytes_looped_back_time_out_only_after_the_last() {
        let mut u = Uart::new(UartLayout::S3);
        for (off, v) in [(0x14, 694), (0x20, 1 << 14 | 3 << 2 | 1 << 4), (0x24, 100)] { u.write(off, v); }
        u.set_source(80_000_000, 240_000_000, 15);
        for b in *b"abc" { u.write(0, b as u32); }
        let byte = Device::next_deadline(&u).unwrap();
        Device::tick(&mut u, 2 * byte);
        assert_eq!((u.rx_pending(), u.read(4) & INT_RXFIFO_TOUT), (2, 0));
        Device::tick(&mut u, byte);
        assert_eq!((u.rx_pending(), u.read(4) & INT_RXFIFO_TOUT), (3, INT_RXFIFO_TOUT));
    }
    #[test]
    fn classic_baud_uses_its_divider_and_clock_source() {
        let mut u = Uart::new(UartLayout::S3);
        u.write(0x14, 0);
        assert_eq!(u.classic_baud(), None);
        u.write(0x20, 1 << 27);
        u.write(0x14, 694);
        assert_eq!(u.classic_baud(), Some(115273));
        u.write(0x20, 0);
        u.write(0x14, (2 << 20) | 104);
        assert_eq!(u.classic_baud(), Some(9603));
        u.write(0x20, 1 << 27);
        u.write(0x14, 1 << 16);
        assert_eq!(u.classic_baud(), Some(1220));
    }

    /// The Linux esp32_uart driver's receive path: threshold 1, RXFIFO_FULL enabled, count from
    /// STATUS, pop the FIFO, then INT_CLR — and the line must drop only once the FIFO is empty.
    #[test]
    fn receive_fifo_drives_rxfifo_full_as_a_level() {
        let mut u = Uart::new(UartLayout::S3);
        u.write(0x24, 1); u.write(0xc, INT_RXFIFO_FULL);
        assert!(!u.irq());
        u.host_input(b"ro");
        assert!(u.irq()); assert_eq!(u.read(0x1c) & 0x3ff, 2);
        u.write(0x10, INT_RXFIFO_FULL);          // cleared early: still two bytes waiting
        assert!(u.irq());
        assert_eq!([u.read(0x0), u.read(0x0)], [b'r', b'o'].map(u32::from));
        assert!(u.irq());
        u.write(0x10, INT_RXFIFO_FULL);
        assert!(!u.irq()); assert_eq!(u.read(0x1c) & 0x3ff, 0); assert_eq!(u.read(0x0), 0);
    }
    /// A console that writes while the FIFO has room waits once it is full: 128 bytes behind the one
    /// on the line, and room for one more with every frame sent.
    #[test]
    fn a_full_transmit_fifo_reads_as_full() {
        let mut u = Uart::new(UartLayout::C6);
        u.set_tx_clock(80_000_000, 16_000_000);
        u.write(0x14, 694 | 7 << 20);
        let count = |u: &mut Uart| u.read(0x1c) >> 16 & 0xff;
        for _ in 0..129 { u.write(0x0, 0x55); }
        assert_eq!(count(&mut u), 128);
        Device::tick(&mut u, 1389);
        assert_eq!(count(&mut u), 127);
    }
    /// The ESP32 ROM's switch to a UART whose bytes wait: enabled, it interrupts a moment later; a
    /// byte that arrives with the interrupt enabled does so at once.
    #[test]
    fn an_uncovered_rxfifo_full_takes_its_way() {
        let mut u = Uart::new(UartLayout::S3);
        u.set_tx_clock(80_000_000, 16_000_000);
        u.write(0x24, 1);
        u.host_input(b"a");
        u.write(0x10, !0);
        u.write(0xc, INT_RXFIFO_FULL);
        assert!(!u.irq());
        assert_eq!(u.next_deadline(), Some(5));
        u.tick(5);
        assert!(u.irq() && u.next_deadline().is_none());
        u.read(0x0); u.write(0x10, !0);
        assert!(!u.irq());
        u.host_input(b"b");
        assert!(u.irq());
    }
    #[test]
    fn receive_fifo_overflow_is_flagged_and_reset_by_conf0() {
        let mut u = Uart::new(UartLayout::S3);
        u.host_input(&[b'x'; RX_FIFO_SIZE + 3]);
        assert_eq!(u.read(0x1c) & 0x3ff, RX_FIFO_SIZE as u32);
        assert_ne!(u.read(0x4) & INT_RXFIFO_OVF, 0);
        u.write(0x20, 1 << 17);
        assert_eq!(u.read(0x1c) & 0x3ff, 0);
    }
    /// The C6 map: the IDF driver's default txfifo_empty_thrhd of 10 sits in bits 15:8 of CONF1,
    /// right above an 8-bit rxfifo_full_thrhd, and rxfifo_rst is bit 22 of CONF0_SYNC.
    #[test]
    fn c6_layout_reads_its_own_fields() {
        let mut u = Uart::new(UartLayout::C6);
        u.write(0x24, (10 << 8) | 1); u.write(0xc, INT_RXFIFO_FULL);
        u.host_input(b"x");
        assert!(u.irq());
        u.write(0x20, 1 << 17);   // the S3's rxfifo_rst bit means nothing here
        assert_eq!(u.read(0x1c) & 0xff, 1);
        u.write(0x20, 1 << 22);
        assert_eq!(u.read(0x1c) & 0xff, 0);
    }

    /// A one-character command (below rxfifo_full_thrhd) still wakes the IDF / Arduino driver:
    /// RXFIFO_TOUT is up while bytes wait, and drops once the FIFO is drained and cleared.
    #[test]
    fn short_message_raises_rx_timeout() {
        let mut u = Uart::new(UartLayout::S3);
        u.write(0x24, 120); u.write(0xc, INT_RXFIFO_TOUT);
        u.host_input(b"?");
        assert!(u.irq() && u.read(0x4) & INT_RXFIFO_FULL == 0);
        let _ = u.read(0x0);                      // the driver drains the byte
        u.write(0x10, INT_RXFIFO_TOUT);
        assert!(!u.irq());
    }

    /// With a source clock, 8N1 at 115200 baud from 80 MHz (CLKDIV 694, FRAG 7: 80e6 × 16 / 11111 =
    /// 115202) takes 86.8 µs a byte: the FIFO count rises with each byte written after the one on the
    /// line and falls as device time passes, TXFIFO_EMPTY follows the threshold, TX_DONE comes with
    /// the end of the last frame and goes with INT_CLR.
    #[test]
    fn transmission_takes_its_time_on_the_line() {
        let mut u = Uart::new(UartLayout::C6);
        u.write(0x14, 694 | 7 << 20); u.write(0x20, 3 << 2 | 1 << 4); u.write(0x24, 2 << 8);
        u.write(0x0, b'a' as u32);
        assert_eq!(u.read(0x1c) >> 16 & 0xff, 0, "no clock given: the line is instant");
        u.write(0x10, INT_TX_DONE);
        let tx = INT_TXFIFO_EMPTY | INT_TX_DONE;
        u.set_tx_clock(80_000_000, 16_000_000);
        for &b in b"hello" { u.write(0x0, b as u32); }
        assert_eq!(u.tx_byte_ticks, 1389, "10 bits at 115202 baud in 16 MHz ticks");
        assert_eq!(u.read(0x1c) >> 16 & 0xff, 4);
        assert_ne!(u.read(0x70), 0, "ST_UTX_OUT");
        assert_eq!(u.read(0x4) & tx, 0);
        u.write(0xc, INT_TXFIFO_EMPTY);
        assert_eq!(Device::next_deadline(&u), Some(2 * 1389));
        Device::tick(&mut u, 2 * 1389);
        assert_eq!(u.read(0x1c) >> 16 & 0xff, 2);
        assert_eq!(u.read(0x4) & tx, INT_TXFIFO_EMPTY);
        assert!(u.irq() && !Device::has_deadline(&Uart::new(UartLayout::C6)));
        assert_eq!(Device::next_deadline(&u), Some(3 * 1389));
        Device::tick(&mut u, 2 * 1389);
        assert_eq!((u.read(0x1c) >> 16 & 0xff, u.read(0x4) & tx), (0, INT_TXFIFO_EMPTY), "the last byte is on the line");
        Device::tick(&mut u, 1389);
        assert_eq!((u.read(0x4) & tx, u.read(0x70)), (tx, 0));
        u.write(0x10, tx);
        assert_eq!(u.read(0x4) & tx, INT_TXFIFO_EMPTY);
        assert_eq!(u.tx_out, b"ahello");
    }
}
