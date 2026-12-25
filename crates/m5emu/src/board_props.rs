//! What must hold of every device's board, whatever its parts are, driven through the same
//! `BoardModel` the SoCs use: firmware's side (transactions with every chip, pins, PWM) and the
//! page's side (keys, touches, power) from a seeded random plan.
//!
//! - Time: a board looked at only when it asks to be (`next_deadline`) and one looked at all the
//!   time give the same edges at the same cycles and end in the same state, bit for bit. The
//!   SoCs' lazy device time rests on it.
//! - Snapshots: a board saved in the middle and loaded into a fresh one goes on as if nothing had
//!   happened.
//! - Power: a board switched off and on again has every part as a fresh board has it (but for its
//!   power chip and clock, which the cells feed), whatever firmware told it before.
//!
//! `M5EMU_BOARD_SEED` and `M5EMU_BOARD_ROUNDS` give a longer campaign.
use crate::devices;
use board_kit::Board;
use esp_soc::board::{BoardEdge, BoardModel};
use esp_soc::json::parse_json;
use world::SplitMix64;

/// Something firmware or the page does at a cycle.
#[derive(Clone, Debug)]
enum Act { I2c { chip: usize, bytes: Vec<u8>, read: usize }, Pin(u8, bool), Release(u8), Pwm(u8, Option<(f64, f64)>), Host(String), Touch(u16, u16, bool) }

fn env(name: &str, default: u64) -> u64 { std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default) }
fn below(r: &mut SplitMix64, n: u64) -> u64 { r.next_u64() % n.max(1) }

/// The pins that carry one of the board's buses: toggled by the plan they would only make noise.
fn plan(info: &board_kit::DeviceInfo, chips: usize, r: &mut SplitMix64, rounds: u64) -> Vec<(u64, Act)> {
    let keys: Vec<&str> = info.look.keys.iter().map(|k| k.id.as_str()).chain(["power"]).collect();
    let mut at = 0;
    (0..rounds).map(|_| {
        // from right after each other to tens of milliseconds apart
        at += match below(r, 4) { 0 => below(r, 500), 1 => below(r, 60_000), 2 => below(r, 900_000), _ => below(r, 12_000_000) };
        let act = match below(r, 12) {
            0..=5 if chips > 0 => {
                let n = 1 + below(r, 4) as usize;
                Act::I2c { chip: below(r, chips as u64) as usize, bytes: (0..n).map(|_| r.next_u64() as u8).collect(), read: below(r, 12) as usize }
            }
            0..=6 => Act::Pin(below(r, 49) as u8, below(r, 2) == 0),
            7 => Act::Release(below(r, 49) as u8),
            8 => Act::Pwm(below(r, 49) as u8, (below(r, 3) != 0).then(|| (1000.0, below(r, 101) as f64 / 100.0))),
            9 => Act::Touch(below(r, 480) as u16, below(r, 480) as u16, below(r, 3) != 0),
            10 => Act::Host(format!(r#"{{"t":"key","name":"{}","down":{}}}"#, keys[below(r, keys.len() as u64) as usize], below(r, 2) == 0)),
            _ => Act::Host([r#"{"t":"imu","accel":[0.1,-0.9,0.3],"gyro":[10,0,-5]}"#, r#"{"t":"env","temperature":31.5}"#, r#"{"t":"light","lux":20,"proximity":0.7}"#,
                            r#"{"t":"battery","level":35}"#, r#"{"t":"power","usb":true}"#, r#"{"t":"rtc","unix":1765238395}"#][below(r, 6) as usize].into()),
        };
        (at, act)
    }).collect()
}

struct Run { board: Board, enabled: u64, output: u64, cycle: u64, edges: Vec<BoardEdge> }
impl Run {
    fn new(d: &board_kit::Device) -> Run { let mut b = (d.build)(); b.set_time_base(240_000_000); Run { board: b, enabled: 0, output: 0, cycle: 0, edges: Vec::new() } }
    fn look(&mut self, cycle: u64) { self.cycle = cycle; self.board.advance_to(cycle); self.edges.append(&mut self.board.take_edges()); self.board.released_inputs(); }
    /// On to `cycle`, looking when the board asks for it, and also at `extra`'s random cycles.
    fn run_to(&mut self, cycle: u64, mut extra: Option<&mut SplitMix64>) {
        while self.cycle < cycle {
            let due = self.board.next_deadline().map_or(cycle, |d| d.max(self.cycle + 1)).min(cycle);
            let at = match &mut extra { Some(r) => due.min(self.cycle + 1 + below(r, 40_000)), None => due };
            self.look(at);
        }
    }
    fn act(&mut self, a: &Act) {
        match a {
            Act::I2c { chip, bytes, read } => {
                let mut all = self.board.i2c_devices();
                let dev = &mut all[*chip].2;
                if dev.start(false) { for &b in bytes { dev.write(b); } if *read > 0 && dev.start(true) { for _ in 0..*read { dev.read(); } } }
                dev.stop();
            }
            Act::Pin(p, level) => { self.enabled |= 1 << p; if *level { self.output |= 1 << p } else { self.output &= !(1 << p) } self.board.gpio_output_at(self.cycle, &[(*p, *level)], self.enabled, self.output); }
            Act::Release(p) => { self.enabled &= !(1 << p); self.board.gpio_output_at(self.cycle, &[], self.enabled, self.output); }
            Act::Pwm(p, s) => self.board.pwm_changed(*p, *s),
            Act::Touch(x, y, down) => self.board.touch(*x, *y, *down),
            Act::Host(c) => { let _ = self.board.host_command(&parse_json(c).unwrap()); }
        }
        // after an access every SoC looks at its board in the next round
        let next = self.cycle + 64;
        self.look(next);
    }
    fn state(&mut self) -> (Vec<u8>, Vec<(usize, &'static str)>) {
        let mut s = emu_snap::Snapper::traced_saver();
        emu_snap::Snap::snap(&mut self.board, &mut s);
        let map = s.map().iter().map(|(at, n)| (*at as usize, *n)).collect();
        (s.finish().unwrap(), map)
    }
}

/// Where two states first differ, by the structure that holds the byte.
fn difference(a: &(Vec<u8>, Vec<(usize, &'static str)>), b: &(Vec<u8>, Vec<(usize, &'static str)>)) -> Option<String> {
    if a.0 == b.0 { return None; }
    let at = a.0.iter().zip(&b.0).position(|(x, y)| x != y).unwrap_or(a.0.len().min(b.0.len()));
    let inside = a.1.iter().rev().filter(|(start, _)| *start <= at).take(3).map(|(start, n)| format!("{n} at {}", at - start)).collect::<Vec<_>>().join(", in or after ");
    Some(format!("byte {at} of {} and {}: {inside}", a.0.len(), b.0.len()))
}

fn seeds() -> (u64, u64) { (env("M5EMU_BOARD_SEED", 1), env("M5EMU_BOARD_ROUNDS", 60)) }

/// Every device, `f` returning what is wrong with it.
fn every_device(f: impl Fn(&board_kit::Device, SplitMix64) -> Option<String>) {
    let (seed, _) = seeds();
    let all = devices::all();
    let wrong: Vec<String> = all.iter().enumerate().filter_map(|(i, d)| f(d, SplitMix64::new(seed.wrapping_mul(0x9e37_79b9) ^ i as u64)).map(|e| format!("{}: {e}", d.id()))).collect();
    assert!(wrong.is_empty(), "{} of {} devices:\n{}", wrong.len(), all.len(), wrong.join("\n"));
}

#[test]
fn a_board_does_the_same_however_often_it_is_looked_at() {
    every_device(|d, mut r| {
        let (mut asked, mut always) = (Run::new(d), Run::new(d));
        let plan = plan(d.info, asked.board.i2c_devices().len(), &mut r, seeds().1);
        for (n, (at, act)) in plan.iter().enumerate() {
            let at = *at + 64 * n as u64;
            asked.run_to(at, None);
            always.run_to(at, Some(&mut r));
            let (a, b) = (std::mem::take(&mut asked.edges), std::mem::take(&mut always.edges));
            if format!("{a:?}") != format!("{b:?}") { return Some(format!("before act {n} at cycle {at}: edges {a:?} and {b:?}")); }
            asked.act(act);
            always.act(act);
        }
        difference(&asked.state(), &always.state())
    });
}

/// What the board drives has settled: asked again with nothing changed, it drives the same. A line
/// that depends on the order of the parts, or on how many are between it and its source, does not.
#[test]
fn the_lines_settle_whatever_the_order_of_the_parts() {
    every_device(|d, mut r| {
        let mut run = Run::new(d);
        let plan = plan(d.info, run.board.i2c_devices().len(), &mut r, seeds().1);
        for (n, (at, act)) in plan.iter().enumerate() {
            run.run_to(*at + 64 * n as u64, None);
            run.act(act);
            run.edges.clear();
            let before = run.board.rails.clone();
            // no line has this name: it only asks the wiring again
            run.board.force_line("", None);
            let edges = run.board.take_edges();
            if !edges.is_empty() || run.board.rails != before { return Some(format!("after act {n} {act:?}: {edges:?}, rails {before:?} then {:?}", run.board.rails)); }
        }
        None
    });
}

#[test]
fn a_board_saved_and_loaded_goes_on_as_if_nothing_had_happened() {
    every_device(|d, mut r| {
        let mut straight = Run::new(d);
        let plan = plan(d.info, straight.board.i2c_devices().len(), &mut r, seeds().1);
        let mut loaded: Option<Run> = None;
        let save = below(&mut r, plan.len() as u64) as usize;
        for (n, (at, act)) in plan.iter().enumerate() {
            let at = *at + 64 * n as u64;
            straight.run_to(at, None);
            if let Some(l) = &mut loaded {
                l.run_to(at, None);
                let (a, b) = (std::mem::take(&mut straight.edges), std::mem::take(&mut l.edges));
                if format!("{a:?}") != format!("{b:?}") { return Some(format!("saved before act {save}, at act {n}: edges {a:?} and {b:?}")); }
                l.act(act);
            }
            straight.act(act);
            if n == save {
                let mut fresh = Run::new(d);
                let mut l = emu_snap::Snapper::loader(straight.state().0);
                emu_snap::Snap::snap(&mut fresh.board, &mut l);
                if let Err(e) = l.finish() { return Some(format!("does not load: {e}")); }
                (fresh.enabled, fresh.output, fresh.cycle) = (straight.enabled, straight.output, straight.cycle);
                straight.edges.clear();
                loaded = Some(fresh);
            }
        }
        difference(&straight.state(), &loaded.unwrap().state())
    });
}

/// What every chip on the buses answers, register by register, with its address: not the power
/// chips' and clocks', which keep their state.
fn registers(b: &mut Board) -> Vec<(u8, Vec<u8>)> {
    let kept: Vec<u8> = b.info.wiring.as_ref().unwrap().part.iter()
        .filter(|p| p.cell_mah.is_some() || ["axp192", "axp2101", "ip5306", "sy6970", "m5pm1", "eta6098", "bm8563", "pcf8563", "pcf85063a", "rx8130ce"].contains(&p.chip.as_str()))
        .flat_map(|p| p.address.into_iter().chain(p.addresses.iter().copied())).collect();
    b.i2c_devices().into_iter().filter(|d| d.0 == 0 && !kept.contains(&d.1)).map(|(_, addr, mut dev)| {
        let mut v = Vec::new();
        for r in 0..=255u8 {
            if !dev.start(false) { break; }
            dev.write(r);
            if dev.start(true) { v.push(dev.read()); }
            dev.stop();
        }
        (addr, v)
    }).collect()
}

#[test]
fn a_board_switched_off_and_on_has_its_parts_as_new() {
    let switched = std::sync::atomic::AtomicUsize::new(0);
    every_device(|d, mut r| {
        let (mut used, mut fresh) = (Run::new(d), Run::new(d));
        let plan = plan(d.info, used.board.i2c_devices().len(), &mut r, seeds().1);
        for (n, (at, act)) in plan.iter().enumerate() {
            used.run_to(*at + 64 * n as u64, None);
            // what the page says of the world outlives the supply: only firmware's side here
            if matches!(act, Act::I2c { .. } | Act::Pin(..) | Act::Release(_) | Act::Pwm(..)) { used.act(act); }
        }
        let host = |r: &mut Run, on: bool| {
            // a supply that goes: no USB, no cell
            for c in [format!(r#"{{"t":"battery","present":{on}}}"#), format!(r#"{{"t":"power","usb":{on},"bus5v":false}}"#)] { let _ = r.board.host_command(&parse_json(&c).unwrap()); }
            let next = r.cycle + 3 * 240_000; r.run_to(next, None);
        };
        for run in [&mut used, &mut fresh] {
            // the SoC drives nothing while it is off
            (run.enabled, run.output) = (0, 0);
            host(run, false);
            if run.board.powered() || run.board.rails.powered { return None; }
            run.board.gpio_output_at(run.cycle, &[], 0, 0);
            for p in 0..49 { run.board.pwm_changed(p, None); }
            host(run, true);
        }
        if !used.board.rails.powered || !fresh.board.rails.powered { return Some("does not come back".into()); }
        switched.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let end = used.cycle.max(fresh.cycle) + 50 * 240_000;
        used.run_to(end, None);
        fresh.run_to(end, None);
        if used.board.rails != fresh.board.rails { return Some(format!("rails {:?}, a fresh board's {:?}", used.board.rails, fresh.board.rails)); }
        let (a, b) = (registers(&mut used.board), registers(&mut fresh.board));
        a.iter().zip(&b).find(|(a, b)| a != b).map(|(a, b)| {
            let at = a.1.iter().zip(&b.1).position(|(x, y)| x != y).unwrap_or(a.1.len().min(b.1.len()));
            format!("chip {:#04x}: register {at:#04x} reads {:02x?}, a fresh one's {:02x?}", a.0, a.1.get(at), b.1.get(at))
        })
    });
    let n = switched.into_inner();
    assert!(n >= 30, "{n} boards have a supply the test can switch");
}

/// A board that is left alone boots from flash, and its USB port's auto-reset circuit does with DTR
/// and RTS what esptool counts on: DTR alone holds BOOT low (the download mode at the next reset),
/// RTS alone holds EN low, both together do nothing.
#[test]
fn a_board_boots_from_flash_until_dtr_holds_boot_low() {
    every_device(|d, _| {
        let straps = match d.info.chip.soc.as_str() {
            "esp32" => esp32::soc::STRAPS, "esp32s3" => esp32s3::soc::STRAPS, "esp32c3" => esp32c3::soc::STRAPS, "esp32c5" => esp32c5::soc::STRAPS,
            "esp32c6" => esp32c6::soc::STRAPS, "esp32p4" => esp32p4::soc::STRAPS, "esp32s31" => esp32s31::soc::STRAPS,
            soc => return Some(format!("no strapping pins known for {soc}")),
        };
        let mut board = Run::new(d).board;
        // the levels a SoC hands to its pads before it latches the straps
        let word = |board: &mut Board| {
            let mut pads = esp_periph::Gpio::with_pins(64);
            let (up, down) = board.board_pulls();
            pads.set_board_pulls(up, down);
            pads.set_board_wires(board.board_wires());
            for (pin, level) in board.input_levels() { pads.set_input(pin, level); }
            straps.sample(&pads)
        };
        let alone = word(&mut board);
        if straps.downloads(alone) { return Some(format!("left alone its straps read {alone:#x}, the download mode")); }
        for (i, port) in board.serial_ports().iter().enumerate() {
            if port.link == esp_soc::board::SerialLink::Usb { continue; }
            let auto = d.info.usb_ports().iter().find(|p| p.port == port.id).is_some_and(|p| p.auto_reset);
            for (dtr, rts) in [(false, false), (true, true), (true, false), (false, true)] {
                let en_low = board.serial_lines(i, dtr, rts, straps.boot_pin());
                let boot_low = straps.downloads(word(&mut board));
                let want = (auto && rts && !dtr, auto && dtr && !rts);
                if (en_low, boot_low) != want { return Some(format!("port {}, DTR {dtr}, RTS {rts}: EN low {en_low}, BOOT low {boot_low}", port.id)); }
            }
            board.serial_lines(i, false, false, straps.boot_pin());
        }
        None
    });
}
