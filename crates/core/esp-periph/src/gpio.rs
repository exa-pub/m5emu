//! GPIO matrix: output/enable/input words, per-pin config and interrupt types, the function
//! selection tables, and the edge queues the SoC hands to its board and pulse counters.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

// ------------------------------------------------------------------ GPIO
/// The most pins a chip's matrix has (the S31's 62); `Gpio::pins` says how many this one has.
pub const MAX_PINS: usize = 64;

#[derive(emu_snap::Snap)]
pub struct Gpio {
    pub out: u64, pub enable: u64, pub input: u64, pub status: u64, pub pin: [u32; MAX_PINS],
    pub func_in_sel: [u32; 256], pub func_out_sel: [u32; MAX_PINS], ram: RegRam,
    /// how many pads the chip has: 49 on the S3 (whose register layout `read` and `write`
    /// decode), 55 on the P4, 62 on the S31 (their wrappers reach the pins above 48 through
    /// `pin_config`/`set_pin_config`)
    pins: u8,
    pub input_changes: Vec<(u8, bool)>,
    /// (pin, level) changes of enabled outputs since last drain
    pub changes: Vec<(u8, bool)>,
    /// GPIO_STRAPPING as software reads it, and what the pads said when a chip reset last ended:
    /// a reset that forces the download mode overwrites the first (`reset_straps`)
    pub strap: u32, pub strap_latched: u32,
    pull_up: u64, pull_down: u64,
    /// pins a resistor on the board pulls up (an I2C bus's lines) or down: their level while
    /// nothing drives them, whatever weak pull the pad has
    board_pull_up: u64, board_pull_down: u64,
    /// pads wires on the board connect, a mask for each wire: they have one level
    wires: Vec<u64>,
    /// pins whose output is open drain (PAD_DRIVER): driven high, they are released
    open_drain: u64,
    external_mask: u64, external_levels: u64,
    pub int_ena_pins: u64,
    /// pins enabled for each of the block's interrupts (bits 13 to 16 of GPIO_PINn's INT_ENA), and
    /// the low- and high-level triggered pins, kept with the pin configuration for `irq`
    irq_ena: [u64; 4], irq_low: u64, irq_high: u64,
    /// pads whose level changes go into `input_changes`: those the fabric follows
    recorded: u64,
    /// GPIO matrix input-select bit: 6 on C3, 7 on S3/C6.
    pub input_select: u32,
    /// the bits of a pad's output signal in GPIO_FUNCn_OUT_SEL: 9 on the ESP32, S3 and P4, 8 on
    /// the C3 and C6; above them OUT_INV_SEL, OEN_SEL and OEN_INV_SEL
    pub output_mask: u32,
    /// the input selection that is a constant one (`GPIO_MATRIX_CONST_ONE_INPUT`); the others
    /// beyond the pads are zero
    pub constant_one: u32,
    /// pads a peripheral signal drives (`fabric`), and the levels it puts on them
    signal_pads: u64, signal_levels: u64,
    /// the output signals (first, last) whose peripheral keeps its output enable off
    /// (`with_quiet_signals`), and the pads that select one with OEN_SEL 0: nothing drives them
    quiet: (u32, u32), quiet_pads: u64,
    /// pads whose input buffer is on (FUN_IE); the others read 0
    input_enable: u64,
    /// pads the RTC domain has (`rtc_io`), and what it does with them
    rtc_pads: u64, rtc: PadDrive,
    /// pads held as they were when their hold bit was set
    held_pads: u64, held: PadDrive,
}
/// What the logic behind the pads does with them, a bit a pad: the output level, the output
/// driver on, the pulls, the input buffer.
#[derive(Clone, Copy, Default, emu_snap::Snap)]
pub struct PadDrive { pub out: u64, pub driving: u64, pub up: u64, pub down: u64, pub input: u64 }
impl PadDrive {
    /// These pads from `other`.
    fn take(self, pads: u64, other: Self) -> Self {
        let mix = |a: u64, b: u64| (a & !pads) | (b & pads);
        PadDrive { out: mix(self.out, other.out), driving: mix(self.driving, other.driving), up: mix(self.up, other.up), down: mix(self.down, other.down), input: mix(self.input, other.input) }
    }
}
impl Gpio {
    pub fn new() -> Self { Self::with_pins(49) }
    /// A matrix of `pins` pads (at most `MAX_PINS`).
    pub fn with_pins(pins: u8) -> Self { let pins = pins.min(MAX_PINS as u8); Gpio { pins, out: 0, enable: 0, input: Self::mask_of(pins), status: 0, pin: [0; MAX_PINS], func_in_sel: [0x3c; 256], func_out_sel: [0x100; MAX_PINS], ram: RegRam::new(), changes: Vec::new(), strap: 0x0f, strap_latched: 0x0f, input_changes: Vec::new(), pull_up: 0, pull_down: 0, board_pull_up: 0, board_pull_down: 0, wires: Vec::new(), open_drain: 0, external_mask: 0, external_levels: 0, int_ena_pins: 0, irq_ena: [0; 4], irq_low: 0, irq_high: 0, recorded: 0, input_select: 0x80, output_mask: 0x1ff, constant_one: 0x38, signal_pads: 0, signal_levels: 0, quiet: (u32::MAX, 0), quiet_pads: 0, input_enable: u64::MAX, rtc_pads: 0, rtc: PadDrive::default(), held_pads: 0, held: PadDrive::default() } }
    /// The output signals `first..=last` leave their pad alone although GPIO_ENABLE is set: with
    /// OEN_SEL 0 the enable is the peripheral's, and these only drive in a mode whose levels no
    /// model puts on the pads. Used for SPI2's IO4 to IO7: 106 to 109 on the ESP32-S3, 58 to 61 on
    /// the P4 (https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32s3/include/soc/gpio_sig_map.h
    /// and esp32p4). That SPI2 enables them only while it moves data on eight lines is a guess
    /// from firmware: xiaozhi v2.6.0 for Waveshare's AMOLED boards routes IO7 to GPIO 0 and reads
    /// its BOOT key there.
    pub fn with_quiet_signals(mut self, first: u32, last: u32) -> Self { self.quiet = (first, last); self }
    /// Report every pin whose driven level changed: `out & enable` before against after. Both
    /// words matter — a driver that toggles the output *enable* to produce a level (IDF 5.5's
    /// esp_lcd releases the D/C line after each colour transfer and re-enables it before the
    /// next) changes what a board sees just as much as one that toggles `out`.
    fn mask_of(pins: u8) -> u64 { if pins >= 64 { u64::MAX } else { (1u64 << pins) - 1 } }
    /// The bits of the chip's pads.
    pub fn pin_mask(&self) -> u64 { Self::mask_of(self.pins) }
    pub fn pins(&self) -> u8 { self.pins }
    fn note_out(&mut self, (old_out, old_enable): (u64, u64)) {
        let (out, enable) = self.driven();
        let vis = out & enable; let oldvis = old_out & old_enable;
        if crate::audit::coverage() {
            let mut on = enable & self.pin_mask() & ((out ^ old_out) | !old_enable);
            while on != 0 {
                let p = on.trailing_zeros() as u8;
                crate::audit::note_pins(self.pins, |n| *n.driven.entry(p).or_default() |= if out & (1 << p) != 0 { 2 } else { 1 });
                on &= on - 1;
            }
        }
        let mut diff = (vis ^ oldvis) & self.pin_mask();
        while diff != 0 {
            let p = diff.trailing_zeros() as u8;
            self.changes.push((p, vis & (1u64 << p) != 0));
            diff &= diff - 1;
        }
    }
    /// Levels and enables of the pads software drives as plain outputs, from the GPIO registers,
    /// the RTC domain's or a hold.
    pub fn driven(&self) -> (u64, u64) {
        let enable = self.enable & !self.quiet_pads;
        if self.rtc_pads | self.held_pads == 0 { return (self.out, enable); }
        let d = PadDrive { out: self.out, driving: enable, ..Default::default() }.take(self.rtc_pads, self.rtc).take(self.held_pads, self.held);
        (d.out, d.driving)
    }
    /// The logic behind every pad, holds included.
    fn drive(&self) -> PadDrive {
        let out = (self.out & !self.signal_pads) | (self.signal_levels & self.signal_pads);
        // an open-drain output only pulls low: driven high, it is released to the pulls
        PadDrive { out, driving: self.output_enabled() & !(self.open_drain & out), up: self.pull_up, down: self.pull_down, input: self.input_enable }
            .take(self.rtc_pads, self.rtc).take(self.held_pads, self.held)
    }
    /// What an ADC finds on the pads no analog source drives, as masks: at the supply (an output
    /// or an external level that is high, a pull-up), half way (both pulls), at ground (low, a
    /// pull-down). A pad in none of them floats.
    pub fn analog_levels(&self) -> (u64, u64, u64) {
        let d = self.drive();
        let set = self.external_mask | d.driving;
        let level = (self.external_levels & self.external_mask) | (d.out & d.driving & !self.external_mask);
        let board = self.board_pull_up | self.board_pull_down;
        let (up, down) = (self.board_pull_up | (d.up & !board), self.board_pull_down | (d.down & !board));
        ((set & level) | (!set & up & !down), !set & up & down, (set & !level) | (!set & down & !up))
    }
    /// The pads the RTC domain has now, and what it does with them (an open-drain output that is
    /// high comes as not driving).
    pub fn set_rtc_pads(&mut self, pads: u64, drive: PadDrive) {
        let (old, before) = (self.rtc_pads, self.driven());
        self.rtc_pads = pads & self.pin_mask();
        self.rtc = drive;
        self.note_out(before);
        self.resolve(old | self.rtc_pads);
    }
    /// The pads held: they keep the output, the pulls and the input buffer they had when the hold
    /// came, whatever the registers say.
    pub fn set_held_pads(&mut self, pads: u64) {
        let pads = pads & self.pin_mask();
        if pads == self.held_pads { return; }
        let before = self.driven();
        let new = pads & !self.held_pads;
        self.held = self.held.take(new, self.drive());
        let changed = self.held_pads ^ pads;
        self.held_pads = pads;
        self.note_out(before);
        self.resolve(changed);
    }
    /// Drive an input; returns whether its resolved level changed.
    pub fn set_input(&mut self, pin: u8, level: bool) -> bool {
        if pin >= self.pins { return false; }
        let mask = 1u64 << pin;
        self.external_mask |= mask;
        if level { self.external_levels |= mask; } else { self.external_levels &= !mask; }
        self.resolve(mask)
    }
    /// The level the world outside the chip gives a pad: what drives it, else the board's resistor;
    /// `None` when it floats.
    pub fn level_outside(&self, pin: u8) -> Option<bool> {
        if pin >= self.pins { return None; }
        let mask = 1u64 << pin;
        if self.external_mask & mask != 0 { return Some(self.external_levels & mask != 0); }
        if self.board_pull_up & mask != 0 { Some(true) } else if self.board_pull_down & mask != 0 { Some(false) } else { None }
    }
    /// The strapping word as latched.
    pub fn latch_straps(&mut self, word: u32) { self.strap = word; self.strap_latched = word; }
    /// The strapping word after a reset that leaves the latches alone: as latched, or with the bits of
    /// `forced` (mask, value) overwritten by the hardware.
    pub fn reset_straps(&mut self, forced: Option<(u32, u32)>) {
        self.strap = forced.map_or(self.strap_latched, |(mask, value)| self.strap_latched & !mask | value);
    }
    /// Stop driving a pin externally; return whether output/pull resolution changed its level.
    pub fn release_input(&mut self, pin: u8) -> bool {
        if pin >= self.pins { return false; }
        let mask = 1u64 << pin;
        self.external_mask &= !mask;
        self.resolve(mask)
    }
    /// IDF v5.5.4 components/soc/esp32{c3,c6,s3}/register/soc/io_mux_reg.h:42-50.
    pub fn set_pad(&mut self, pin: u8, v: u32) {
        self.set_pulls(pin, v & (1 << 8) != 0, v & (1 << 7) != 0);
    }
    pub fn set_pulls(&mut self, pin: u8, up: bool, down: bool) {
        if pin >= self.pins { return; }
        let mask = 1u64 << pin;
        self.pull_up = (self.pull_up & !mask) | if up { mask } else { 0 };
        self.pull_down = (self.pull_down & !mask) | if down { mask } else { 0 };
        self.resolve(mask);
    }
    /// The pins the board's own resistors pull up and down; returns whether a level changed.
    pub fn set_board_pulls(&mut self, up: u64, down: u64) -> bool {
        let changed = (self.board_pull_up ^ up) | (self.board_pull_down ^ down);
        self.board_pull_up = up;
        self.board_pull_down = down;
        self.resolve(changed)
    }
    /// The wires of the board between pads, each as the mask of the pads it connects; returns
    /// whether a level changed.
    pub fn set_board_wires(&mut self, wires: Vec<u64>) -> bool {
        if wires == self.wires { return false; }
        let pads = wires.iter().chain(&self.wires).fold(0, |m, w| m | w);
        self.wires = wires;
        self.resolve(pads)
    }
    /// The pads that have `pin`'s level: itself and those a wire connects it to.
    pub fn wired(&self, pin: u8) -> u64 { self.wires.iter().filter(|w| *w & 1 << pin != 0).fold(1 << pin, |m, w| m | w) }
    /// Preserve host drives across a chip reset, without retaining pad configuration or edges.
    pub fn restore_external(&mut self, old: &Self) {
        self.board_pull_up = old.board_pull_up;
        self.board_pull_down = old.board_pull_down;
        self.wires = old.wires.clone();
        self.external_mask = old.external_mask;
        (self.strap, self.strap_latched) = (old.strap, old.strap_latched);
        self.external_levels = old.external_levels;
        self.held_pads = old.held_pads;                      // a hold is in the RTC domain or outlasts the reset
        self.held = old.held;
        self.resolve(u64::MAX);
        self.input_changes.clear();
    }
    // INT_TYPE/INT_ENA: IDF v5.5.4 components/soc/esp32s3/register/soc/gpio_reg.h:278-301.
    // C3/C6 use the same fields; see docs/evidence/gpio-input-feedback/README.md.
    fn resolve(&mut self, mask: u64) -> bool {
        let mut mask = mask & self.pin_mask();
        // Host-driven levels are ideal digital sources; opposing output drivers do not
        // model electrical contention. A floating pad reads HIGH; with both weak pulls on it
        // reads low (ESP-IDF's test `GPIO_io_pull_up/down_function` expects so on every chip); a
        // board's resistor (a few kΩ) wins over the pad's weak pulls (about 45 kΩ).
        let mut d = self.drive();
        let (mut external, mut outside) = (self.external_mask, self.external_levels);
        let (mut up, mut down) = (self.board_pull_up, self.board_pull_down);
        for &w in &self.wires {
            if mask & w == 0 { continue; }
            mask |= w;
            // of two that drive a wire against each other the low one wins (a guess)
            let spread = |on: &mut u64, high: &mut u64| if *on & w != 0 { *high = if *on & w & !*high == 0 { *high | w } else { *high & !w }; *on |= w; };
            spread(&mut external, &mut outside);
            spread(&mut d.driving, &mut d.out);
            for pull in [&mut up, &mut down, &mut d.down] { if *pull & w != 0 { *pull |= w; } }
        }
        let passive = up | (!down & !d.down);
        let driven = (d.out & d.driving) | (passive & !d.driving);
        let levels = ((outside & external) | (driven & !external)) & d.input;
        let mut changed = (self.input ^ levels) & mask;
        self.input = (self.input & !mask) | (levels & mask);
        let input_changed = changed != 0;
        while changed != 0 {
            let pin = changed.trailing_zeros() as u8;
            let bit = 1u64 << pin;
            let level = self.input & bit != 0;
            if self.recorded & bit != 0 { self.input_changes.push((pin, level)); }
            let typ = (self.pin[pin as usize] >> 7) & 7;
            if (level && typ == 1) || (!level && typ == 2) || typ == 3 {
                self.status |= bit;
            }
            changed &= changed - 1;
        }
        input_changed
    }
    /// Pads whose output driver is on: by GPIO_ENABLE, or for a pad with a peripheral signal and
    /// OEN_SEL 0 by the peripheral, whose output enable is taken as always on ("0: use output
    /// enable signal from peripheral; 1: force the output enable signal to be sourced from
    /// GPIO_ENABLE_REG", ESP32-S3 TRM, GPIO_FUNCn_OUT_SEL_CFG_REG).
    fn output_enabled(&self) -> u64 {
        let mut on = self.enable & !self.quiet_pads;
        let mut pads = self.signal_pads;
        while pads != 0 {
            let pin = pads.trailing_zeros();
            pads &= pads - 1;
            let sel = self.func_out_sel[pin as usize];
            let (oen_sel, oen_inv) = ((self.output_mask + 1) << 1, (self.output_mask + 1) << 2);
            let enabled = (sel & oen_sel == 0 || on & 1 << pin != 0) ^ (sel & oen_inv != 0);
            on = (on & !(1 << pin)) | u64::from(enabled) << pin;
        }
        on
    }
    /// The pads a peripheral signal drives now; the others go back to the output register.
    pub fn set_signal_pads(&mut self, pads: u64) {
        let changed = self.signal_pads ^ pads;
        // a route's output-enable bits count too, so the pads that stay are looked at again
        let old = self.signal_pads;
        self.signal_pads = pads;
        self.resolve(changed | old);
    }
    /// The level a peripheral signal puts on `pin`.
    pub fn set_signal_level(&mut self, pin: u8, level: bool) {
        let bit = 1u64 << pin;
        if (self.signal_levels & bit != 0) == level { return; }
        self.signal_levels ^= bit;
        self.resolve(bit);
    }
    /// Keep the level changes of these pads in `input_changes`.
    pub fn record_pads(&mut self, pads: u64) { self.recorded = pads; }
    /// The pad's input buffer (FUN_IE of its IO_MUX register): off, it reads 0, as ESP-IDF's gpio.h
    /// says of `gpio_get_level` (docs/risks.md, R36).
    pub fn set_input_enable(&mut self, pin: u8, on: bool) {
        if pin >= self.pins { return; }
        let bit = 1u64 << pin;
        if (self.input_enable & bit != 0) == on { return; }
        self.input_enable ^= bit;
        self.resolve(bit);
    }
    pub fn output_signal_mask(&self) -> u32 { self.output_mask }
    /// Where the matrix takes input signal `sig` from: a pad, or 0xff for a constant, and whether
    /// it inverts it (GPIO_FUNCn_IN_SEL: SIG_IN_SEL, IN_INV_SEL, IN_SEL). `None` when the matrix
    /// does not route it (it comes through the IO MUX).
    pub fn input_route(&self, sig: u32) -> Option<(u8, bool)> {
        let sel = *self.func_in_sel.get(sig as usize)?;
        let invert = self.input_select / 2;
        if sel & self.input_select == 0 { return None; }
        let from = sel & (invert - 1);
        let pin = if from < self.pins as u32 { from as u8 } else { 0xff };
        Some((pin, sel & invert != 0))
    }
    /// Whether input signal `input` comes, not inverted, from a pad that output signal `output`
    /// drives, or from one a wire connects to it: a peripheral looped back to itself or to another.
    pub fn loops(&self, input: u32, output: u32) -> bool {
        let Some((pin, invert)) = self.input_route(input).filter(|r| r.0 < self.pins) else { return false };
        let output = output | if invert { self.output_mask + 1 } else { 0 };
        let mut pads = self.wired(pin);
        while pads != 0 {
            if self.func_out_sel[pads.trailing_zeros() as usize] & (self.output_mask * 2 + 1) == output { return true; }
            pads &= pads - 1;
        }
        false
    }
    /// The level of peripheral input `sig` where a GPIO output of the chip holds the line it comes
    /// from (the pad, or one a wire connects to it); `None` where the board decides.
    pub fn held_line(&self, sig: u32) -> Option<bool> {
        let (pin, _) = self.input_route(sig).filter(|r| r.0 < self.pins)?;
        let (mut pads, plain) = (self.wired(pin) & self.drive().driving & !self.signal_pads, (self.output_mask + 1) / 2);
        while pads != 0 {
            if self.func_out_sel[pads.trailing_zeros() as usize] & self.output_mask == plain { return self.input_level(sig); }
            pads &= pads - 1;
        }
        None
    }
    /// The level of peripheral input signal `sig` as the GPIO matrix routes it; `None` as in
    /// `input_route`.
    pub fn input_level(&self, sig: u32) -> Option<bool> {
        let (pin, invert) = self.input_route(sig)?;
        Some(invert ^ if pin == 0xff { self.func_in_sel[sig as usize] & (self.input_select / 2 - 1) == self.constant_one } else { self.level(pin) })
    }
    /// The same for a chip whose constant inputs are `one` and `zero`.
    pub fn signal_in(&self, sig: usize, one: u32, zero: u32) -> Option<bool> {
        let sel = *self.func_in_sel.get(sig)?;
        if sel & 0x80 == 0 { return None; }
        let level = match sel & 0x3f { s if s == one => true, s if s == zero => false, pin => self.level(pin as u8) };
        Some(level ^ (sel & 0x40 != 0))
    }
    /// The pin the matrix routes peripheral output signal `sig` to, if any.
    pub fn pin_for_signal(&self, sig: u32) -> Option<u8> {
        self.func_out_sel.iter().position(|&s| s & 0x1ff == sig).map(|p| p as u8)
    }
    pub fn level(&self, pin: u8) -> bool {
        if pin as usize >= self.pin.len() { return false; }
        self.input & (1u64 << pin) != 0
    }
    /// GPIO_STATUS as software reads it: the latched edges, and the pins whose level-type
    /// interrupt condition holds now. IDF's `gpio_intr_service` reads PCPU_INT to find the
    /// handlers to call, and drivers that wake on a level (esp-iot-solution's `button` in power
    /// save, which then disables the pin's interrupt and polls) rely on finding their pin there;
    /// without it the interrupt was taken and dispatched to no one, over and over. That the bit
    /// follows the level and a write to W1TC does not clear it while the level lasts is a guess.
    pub fn status_now(&self) -> u64 { self.status | (self.irq_low & !self.input) | (self.irq_high & self.input) }
    /// The pins that ask for interrupt `n` of the block, INT_ENA bit 13 + `n`: 0 is the CPU's
    /// (GPIO_INTR0); 1 is GPIO_INTR1 on the P4 and S31, which esp-hal gives to core 1
    /// (<https://github.com/esp-rs/esp-hal/blob/e985953ba69e9c3f10d237aa27df217d6da9bc7b/esp-hal/src/gpio/low_level/v3.rs#L31-L36>),
    /// and the non-maskable interrupt on the S3, C3 and C6; 2 and 3 exist on the P4 and S31.
    pub fn interrupt_status(&self, n: usize) -> u64 { self.status_now() & self.irq_ena[n] }
    pub fn irq(&self) -> bool {
        // level-type interrupts on current input, plus latched edge status, gated by INT_ENA (bits 13..17, bit 13 = core0)
        debug_assert_eq!(self.irq_ena[0], (0..self.pins as usize).fold(0, |m, p| m | (((self.pin[p] >> 13) & 1) as u64) << p), "pin configuration changed without write()");
        let ena = self.irq_ena[0];
        if crate::audit::mutated(crate::audit::Mutation::GpioIrq) { return false; }
        self.status & ena != 0 || ena & self.irq_low & !self.input != 0 || ena & self.irq_high & self.input != 0
    }
    /// GPIO_PINn: the pin's interrupt type and enable and its pad driver.
    pub fn pin_config(&self, pin: u8) -> u32 { self.pin.get(pin as usize).copied().unwrap_or(0) }
    pub fn set_pin_config(&mut self, pin: u8, v: u32) {
        if pin >= self.pins { return; }
        let pin = pin as usize;
        self.pin[pin] = v;
        let enabled = v & (0xf << 13) != 0 && matches!((v >> 7) & 7, 1..=5);
        self.int_ena_pins = (self.int_ena_pins & !(1 << pin)) | (u64::from(enabled) << pin);
        let (bit, typ) = (1u64 << pin, (v >> 7) & 7);
        let set = |mask: &mut u64, on: bool| *mask = (*mask & !bit) | if on { bit } else { 0 };
        for (n, ena) in self.irq_ena.iter_mut().enumerate() { set(ena, v & (1 << (13 + n)) != 0); }
        set(&mut self.irq_low, typ == 4);
        set(&mut self.irq_high, typ == 5);
        // GPIO_PINn_PAD_DRIVER (bit 2): open drain
        let was = self.open_drain;
        set(&mut self.open_drain, v & (1 << 2) != 0);
        if was != self.open_drain { self.resolve(bit); }
    }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x4 => self.out as u32, 0x10 => (self.out >> 32) as u32,
            0x20 => self.enable as u32, 0x2c => (self.enable >> 32) as u32,
            0x38 => self.strap,
            0x3c => self.input as u32, 0x40 => (self.input >> 32) as u32,
            0x44 => self.status_now() as u32, 0x50 => (self.status_now() >> 32) as u32,
            // PCPU_INT: the interrupt status seen by core 0, gated by its enable
            0x5c => self.interrupt_status(0) as u32, 0x68 => (self.interrupt_status(0) >> 32) as u32,
            // PCPU_NMI_INT
            0x60 => self.interrupt_status(1) as u32, 0x6c => (self.interrupt_status(1) >> 32) as u32,
            0x74..=0x134 => self.pin[((off - 0x74) / 4) as usize],
            0x154..=0x550 => self.func_in_sel[((off - 0x154) / 4) as usize],
            0x554..=0x614 => self.func_out_sel[((off - 0x554) / 4) as usize],
            0x6fc => 0x2006130,
            _ => self.ram.fallback_read(off),
        }
    }
    /// GPIO_FUNCn_OUT_SEL: the peripheral signal the pin puts out (a chip's register layout may
    /// reach pins here that `write` does not decode).
    pub fn set_out_sel(&mut self, pin: u8, v: u32) {
        let Some(sel) = self.func_out_sel.get_mut(pin as usize) else { return };
        *sel = v;
        let (signal, enables) = (v & self.output_mask, (self.output_mask + 1) * 6);
        let quiet = (self.quiet.0..=self.quiet.1).contains(&signal) && v & enables == 0;
        if quiet != (self.quiet_pads & 1 << pin != 0) {
            let before = self.driven();
            self.quiet_pads ^= 1 << pin;
            self.note_out(before);
            self.resolve(1 << pin);
        }
        if crate::audit::coverage() { crate::audit::note_pins(self.pins, |p| { p.outputs.insert((pin, v & 0x1ff)); }); }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        let (old, old_enable) = (self.out, self.enable);
        let before = self.driven();
        match off {
            0x4 => self.out = (self.out & !0xffff_ffff) | v as u64,
            0x8 => self.out |= v as u64,
            0xc => self.out &= !(v as u64),
            0x10 => self.out = (self.out & 0xffff_ffff) | ((v as u64 & (self.pin_mask() >> 32)) << 32),
            0x14 => self.out |= (v as u64) << 32,
            0x18 => self.out &= !((v as u64) << 32),
            0x20 => { self.enable = (self.enable & !0xffff_ffff) | v as u64; }
            0x24 => self.enable |= v as u64,
            0x28 => self.enable &= !(v as u64),
            0x2c => self.enable = (self.enable & 0xffff_ffff) | ((v as u64 & (self.pin_mask() >> 32)) << 32),
            0x30 => self.enable |= (v as u64) << 32,
            0x34 => self.enable &= !((v as u64) << 32),
            0x44 => self.status = (self.status & !0xffff_ffff) | v as u64,
            0x48 => self.status |= v as u64,
            0x4c => self.status &= !(v as u64),
            0x50 => self.status = (self.status & 0xffff_ffff) | ((v as u64) << 32),
            0x54 => self.status |= (v as u64) << 32,
            0x58 => self.status &= !((v as u64) << 32),
            0x74..=0x134 => self.set_pin_config(((off - 0x74) / 4) as u8, v),
            0x154..=0x550 => {
                self.func_in_sel[((off - 0x154) / 4) as usize] = v;
                if crate::audit::coverage() && v & self.input_select != 0 {
                    let pin = (v & (self.input_select / 2 - 1)) as u8;
                    if pin < self.pins { crate::audit::note_pins(self.pins, |p| { p.inputs.insert((pin, (off - 0x154) / 4)); }); }
                }
            }
            0x554..=0x614 => self.set_out_sel(((off - 0x554) / 4) as u8, v),
            _ => self.ram.fallback_write(off, v),
        }
        // enable changes also change what's visible on pins
        if matches!(off, 0x4 | 0x8 | 0xc | 0x10 | 0x14 | 0x18 | 0x20 | 0x24 | 0x28 | 0x2c | 0x30 | 0x34) { self.note_out(before); self.resolve((old ^ self.out) | (old_enable ^ self.enable)); }
    }
}

impl Default for Gpio { fn default() -> Self { Self::new() } }

impl Device for Gpio {
    fn read(&mut self, off: u32) -> u32 { Gpio::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Gpio::write(self, off, v); WriteEffect::NONE }
    /// Bit `n`: interrupt `n` of the block (`interrupt_status`).
    fn irq_sources(&self) -> u64 { (1..4).fold(self.irq() as u64, |m, n| m | u64::from(self.irq_ena[n] != 0 && self.interrupt_status(n) != 0) << n) }
}

#[cfg(test)]
mod wide_tests {
    use super::*;
    /// A pad given to a signal whose peripheral does not enable its output stays an input,
    /// whatever GPIO_ENABLE and GPIO_OUT say; OEN_SEL gives the enable back to GPIO_ENABLE.
    #[test]
    fn a_signal_that_is_not_enabled_leaves_its_pad_to_the_outside() {
        let mut g = Gpio::new().with_quiet_signals(106, 109);
        g.write(0x24, 1);
        assert!(!g.level(0), "GPIO_OUT is 0");
        g.write(0x554, 109);
        assert!(g.level(0), "released to the pull");
        assert_eq!(g.driven().1 & 1, 0);
        g.set_input(0, false);
        assert!(!g.level(0));
        g.release_input(0);
        g.write(0x554, 109 | 1 << 10);
        assert!(!g.level(0));
        g.write(0x554, 105);
        assert!(!g.level(0));
    }
    #[test]
    fn a_matrix_of_62_pads_drives_and_reads_the_pins_above_48() {
        let mut g = Gpio::with_pins(62);
        g.write(0x2c, 1 << (61 - 32));                            // ENABLE1: pin 61 an output
        g.write(0x14, 1 << (61 - 32));                            // OUT1_W1TS
        assert_eq!(g.changes, vec![(61, true)]);
        assert!(g.read(0x40) & 1 << (61 - 32) != 0, "IN1 reads the driven level");
        g.set_pin_config(54, 1 << 13 | 2 << 7);                   // falling-edge interrupt on pin 54
        g.write(0x2c, 0);
        assert!(g.set_input(54, false) && g.irq(), "an edge on pin 54 interrupts");
        assert!(!Gpio::new().set_input(54, false), "the S3's 49 pads end at 48");
    }
}
