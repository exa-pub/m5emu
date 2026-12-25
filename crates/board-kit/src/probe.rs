//! A board's fingerprint (`m5emu --probe`): what it is made of and how it answers a fixed,
//! seeded sequence of random stimuli, taken only through what any `Board` has, so that a board
//! built by Rust and the same board built from data (`crate::data`) give the same fingerprint
//! exactly when they behave the same.
//!
//! `structure` lists the buses with their chips (address and model type), the SPI slaves, the
//! keys, strips, audio ports, camera, UARTs and the rest, each sorted so that the order a board
//! was put together in does not count. `episodes` are runs on a fresh board: each step drives a
//! random SoC pin (a level, release or PWM), writes a random register of a random chip on an
//! I2C bus, presses or lets go a key, touches the panel or plugs the power, then lets 1 ms pass,
//! and records what changed of what the board shows: rails, input levels the SoC sees, edges,
//! analog pads, load, camera and bus lines, selects and the host state. A board that loses its
//! supply is built again. Each chip's registers are read out at the start and end.
use crate::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Steps of one episode.
pub const STEPS: usize = 1500;
/// The seed of the first episode.
pub const SEED: u64 = 0x5eed_0f_b0a2d;

/// splitmix64: small, and the same everywhere.
#[derive(Clone)]
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 { if n == 0 { 0 } else { self.next() % n } }
    /// An index by weight.
    fn pick(&mut self, weights: &[u64]) -> usize {
        let mut r = self.below(weights.iter().sum());
        for (i, &w) in weights.iter().enumerate() { if r < w { return i; } r -= w; }
        weights.len() - 1
    }
}

fn round(x: f64) -> Value { json!((x * 1e4).round() / 1e4) }

/// The SoC's pins by the device's SoC.
fn pin_count(soc: &str) -> u8 {
    match soc { "esp32" => 40, "esp32c3" => 22, "esp32c6" => 31, "esp32c5" => 29, "esp32p4" => 55, _ => 49 }
}

/// The fingerprint of the boards `build` makes.
pub fn fingerprint(build: &dyn Fn() -> Board) -> Value {
    let board = build();
    let structure = structure(&board);
    // pins only; chips mostly; everything, twice
    let plans = [Plan::Random([70, 20, 0, 5, 0, 0, 5]), Plan::Random([15, 5, 75, 0, 0, 0, 5]), Plan::Random([35, 10, 30, 10, 5, 5, 5]),
                 Plan::Random([35, 10, 30, 10, 5, 5, 5]), Plan::Sweep(false), Plan::Sweep(true)];
    let episodes: Vec<Value> = plans.iter().enumerate().map(|(e, p)| episode(build, SEED.wrapping_add(e as u64 * 0x1000_0001), p)).collect();
    json!({"id": board.info.id, "soc": board.info.chip.soc, "structure": structure, "episodes": episodes})
}

fn sorted(mut v: Vec<Value>) -> Vec<Value> { v.sort_by_key(|x| x.to_string()); v }

fn structure(b: &Board) -> Value {
    let i2c = sorted(b.i2c.iter().map(|bus| {
        let mut chips = bus.chips();
        chips.sort();
        json!({"sda": bus.sda, "scl": bus.scl, "chips": chips.iter().map(|(a, t, gated)| json!([format!("{a:#04x}"), t, gated])).collect::<Vec<_>>()})
    }).collect());
    let spi = sorted(b.spi.iter().map(|bus| bus.probe(false)).collect());
    let type_of = |ptr: usize| b.part_types.iter().find(|p| p.0 == ptr).map_or("", |p| p.1);
    let audio_in = sorted(b.audio_in.iter().map(|p| json!([p.pin, type_of(std::sync::Arc::as_ptr(&p.chip) as *const () as usize)])).collect());
    let audio_out = sorted(b.audio_out.iter().map(|p| json!([p.pin, type_of(std::sync::Arc::as_ptr(&p.chip) as *const () as usize)])).collect());
    let mut part_types: Vec<&str> = b.part_types.iter().map(|p| p.1).collect();
    part_types.sort();
    let keys = sorted(b.keys.iter().map(|k| json!([k.id, if k.expander.is_some() { Value::Null } else { json!(k.pin) }, k.expander.as_ref().map(|e| e.1)])).collect());
    let ladder_keys = sorted(b.ladder_keys.iter().map(|k| json!([k.0, k.1, round(k.2 as f64)])).collect());
    let pmic = b.pmic.as_ref().map(|p| p.lock().unwrap().status().chip);
    let mut pulls = b.pulls.clone();
    pulls.sort();
    let (up, down) = b.board_pulls();
    let expander_lines = sorted(b.expander_lines.iter().map(|(_, l)| json!(l.iter().map(|x| [x.0, x.1]).collect::<Vec<_>>())).collect());
    json!({
        "i2c": i2c, "spi": spi, "i2c_controllers": b.i2c_controllers,
        "pmic": pmic, "rtc": b.rtc.is_some(), "imu": b.imu.is_some(), "env": b.env.is_some(), "light": b.light.is_some(), "mag": b.mag.is_some(),
        "touch": b.touch.as_ref().map(|t| json!({"int": t.int_pin, "size": [t.width, t.height], "mount": format!("{:?}", t.mount)})),
        "display_chip": b.display_chip.as_ref().map(|d| format!("{:?}", d.lock().unwrap().spec())),
        "display_turns": b.display_turns,
        "hub75": b.hub75.as_ref().map(|h| h.pins.to_vec()),
        "keys": keys, "ladder_keys": ladder_keys, "ladders": sorted(b.ladders.iter().map(|l| json!([l.0, round(l.1 as f64)])).collect()),
        "battery_pads": sorted(b.battery_pads.iter().map(|l| json!([l.0, round(l.1 as f64)])).collect()),
        "touch_keys": sorted(b.touch_keys.iter().map(|k| json!([k.0, k.1])).collect()),
        "strips": sorted(b.strips.iter().map(|s| json!([s.id, s.pin, s.strip.leds.len()])).collect()),
        "led_chips": b.led_chips.len(),
        "encoders": sorted(b.encoders.iter().map(|e| json!([e.id, e.clk, e.dt])).collect()),
        "pulls": pulls, "board_pulls": [format!("{up:#x}"), format!("{down:#x}")],
        "speaker_pin": b.speaker_pin, "audio_in": audio_in, "audio_out": audio_out,
        "references": sorted(b.references.iter().map(|r| json!([r.0, r.1])).collect()),
        "audio_reference_inputs": b.audio_references(),
        "camera": b.camera.as_ref().map(|c| json!({"chip": c.chip.lock().unwrap().chip(), "pwdn": c.pwdn_pin, "reset": c.reset_pin, "dvp": c.dvp.map(|d| format!("{d:?}"))})),
        "expander_lines": expander_lines,
        "uarts": sorted(b.uarts.iter().map(|u| json!({"tx": u.soc_tx, "rx": u.soc_rx, "part": u.part.lock().unwrap().summary(), "lines": u.lines})).collect()),
        "usb": b.usb.as_ref().map(|u| u.lock().unwrap().summary()),
        "coprocessor": b.coprocessor.as_ref().map(|c| format!("{c:?}")),
        "sd_host": sorted(b.sd_host.iter().map(|(p, s)| json!([format!("{p:?}"), s.lock().unwrap().as_ref().map(|c| c.size_bytes())])).collect()),
        "watched_by_camera": b.camera.as_ref().map(|c| c.pin_mask()),
        "part_types": part_types,
    })
}

/// The chips on the I2C buses, each with a name for the record, in an order that does not
/// depend on how the board was put together.
fn endpoints(b: &Board) -> Vec<(String, Box<dyn I2cDevice>)> {
    let mut v = Vec::new();
    for bus in &b.i2c {
        let mut eps = Vec::new();
        bus.endpoints(0, &mut eps);
        for (_, addr, ep) in eps { v.push((format!("i2c{}/{}@{addr:02x}", bus.sda, bus.scl), ep)); }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn read_reg(ep: &mut dyn I2cDevice, reg: u8) -> Option<u8> {
    if !ep.start(false) { ep.stop(); return None; }
    ep.write(reg);
    ep.stop();
    if !ep.start(true) { ep.stop(); return None; }
    let b = ep.read();
    ep.stop();
    Some(b)
}

/// Every register of every chip, as hex ("--" where the chip did not answer).
fn registers(eps: &mut [(String, Box<dyn I2cDevice>)]) -> Value {
    let mut m = Map::new();
    for (name, ep) in eps.iter_mut() {
        let s: String = (0..=255u8).map(|r| read_reg(&mut **ep, r).map_or("--".into(), |b| format!("{b:02x}"))).collect();
        m.insert(name.clone(), json!(s));
    }
    Value::Object(m)
}

/// The SoC's view of its pins: the level each was last given by the board, `r` once released.
type SocView = BTreeMap<u8, char>;

fn observe(b: &mut Board, soc: &mut SocView) -> BTreeMap<String, Value> {
    let mut o = BTreeMap::new();
    for e in b.take_edges() { soc.insert(e.pin, if e.level { '1' } else { '0' }); }
    for p in b.released_inputs() { soc.insert(p, 'r'); }
    o.insert("soc".into(), json!(soc.iter().map(|(p, l)| format!("{p}:{l}")).collect::<Vec<_>>().join(" ")));
    let r = b.rails.clone();
    o.insert("rails.powered".into(), json!(r.powered));
    o.insert("rails.panel_power".into(), json!(r.panel_power));
    o.insert("rails.panel_reset".into(), json!(r.panel_reset));
    o.insert("rails.card_power".into(), json!(r.card_power));
    o.insert("rails.touch_reset".into(), json!(r.touch_reset));
    o.insert("rails.audio_in_power".into(), json!(r.audio_in_power));
    o.insert("rails.audio_out_power".into(), json!(r.audio_out_power));
    o.insert("rails.audio_in_analog".into(), json!(r.audio_in_analog));
    o.insert("rails.audio_out_analog".into(), json!(r.audio_out_analog));
    o.insert("rails.backlight".into(), round(r.backlight));
    o.insert("rails.outputs".into(), json!(r.outputs.iter().map(|(n, v)| json!([n, round(*v)])).collect::<Vec<_>>()));
    o.insert("powered".into(), json!(BoardModel::powered(b)));
    let alive = b.alive();
    o.insert("alive".into(), json!([alive.panel, alive.card]));
    let mut inputs = b.input_levels();
    inputs.sort();
    inputs.dedup();
    o.insert("inputs".into(), json!(inputs.iter().map(|(p, l)| format!("{p}:{}", *l as u8)).collect::<Vec<_>>().join(" ")));
    let mut analog = b.analog_levels();
    analog.sort_by(|a, c| a.0.cmp(&c.0));
    o.insert("analog".into(), json!(analog.iter().map(|(p, v)| json!([p, round(*v as f64)])).collect::<Vec<_>>()));
    o.insert("load_ma".into(), round(b.wiring.load_ma(&b.rails)));
    o.insert("camera_lines".into(), json!(b.wiring.camera_lines(&b.rails)));
    o.insert("camera_pins".into(), json!(b.camera.as_ref().map(|c| c.lines())));
    let mut ext = b.wiring.ext_lines();
    ext.sort();
    o.insert("ext_lines".into(), json!(ext));
    o.insert("uart_power".into(), json!(b.uart_powered));
    o.insert("coprocessor_enable".into(), json!(BoardModel::coprocessor_enable(b)));
    o.insert("spi".into(), json!(sorted(b.spi.iter().map(|s| s.probe(true)).collect())));
    o.insert("expander_lines".into(), json!(sorted(b.expander_lines.iter().map(|(_, l)| json!(l.iter().map(|x| [x.0 as u32, x.1 as u32, x.2 as u32]).collect::<Vec<_>>())).collect())));
    let pins: Vec<u8> = b.audio_in.iter().map(|p| p.pin).collect();
    let audio: Vec<Value> = pins.into_iter().map(|pin| json!([pin, b.i2s_input(pin, 16000, 1, 4).is_some()])).collect();
    o.insert("audio_in".into(), json!(sorted(audio)));
    match serde_json::from_str::<Value>(&format!("{{{}}}", b.host_state())) {
        Ok(Value::Object(m)) => { for (k, v) in m { o.insert(format!("state.{k}"), v); } }
        _ => { o.insert("state".into(), json!(b.host_state())); }
    }
    o
}

/// What one step does, described for the record.
fn step(b: &mut Board, rng: &mut Rng, weights: &[u64; 7], pins: u8, eps: &mut [(String, Box<dyn I2cDevice>)], keys: &[String],
        drive: &mut (u64, u64), cycle: &mut u64, errors: &mut u64) -> String {
    let ms = b.cycles_per_second() / 1000;
    let what = match rng.pick(weights) {
        0 => {
            let pin = rng.below(pins as u64) as u8;
            let bit = 1u64 << pin;
            let (en, out) = *drive;
            let (d, level) = match rng.below(3) { 0 => ("high", Some(true)), 1 => ("low", Some(false)), _ => ("release", None) };
            let (en2, out2) = match level { Some(true) => (en | bit, out | bit), Some(false) => (en | bit, out & !bit), None => (en & !bit, out) };
            let changes: Vec<(u8, bool)> = match level { Some(l) if en & bit == 0 || (out & bit != 0) != l => vec![(pin, l)], _ => vec![] };
            *drive = (en2, out2);
            b.gpio_output_at(*cycle, &changes, en2, out2);
            format!("gpio{pin} {d}")
        }
        1 => {
            let pin = rng.below(pins as u64) as u8;
            let signal = match rng.below(6) { 0 => None, n => Some((1000.0 * (1 + rng.below(20)) as f64, (n - 1) as f64 / 4.0)) };
            b.pwm_changed(pin, signal);
            match signal { Some((hz, duty)) => format!("gpio{pin} pwm {hz} Hz {duty}"), None => format!("gpio{pin} pwm off") }
        }
        2 if !eps.is_empty() => {
            let n = rng.below(eps.len() as u64) as usize;
            let reg = if rng.below(2) == 0 { rng.below(256) } else { rng.below(64) } as u8;
            let val = rng.below(256) as u8;
            let (name, ep) = &mut eps[n];
            let ack = ep.start(false) && ep.write(reg) && ep.write(val);
            ep.stop();
            format!("{name} [{reg:#04x}] = {val:#04x}{}", if ack { "" } else { " nack" })
        }
        3 if !keys.is_empty() => {
            let key = &keys[rng.below(keys.len() as u64) as usize];
            let down = rng.below(2) == 0;
            let cmd = if b.encoders.iter().any(|e| e.id == key.as_str()) {
                format!("{{\"t\":\"encoder\",\"name\":\"{key}\",\"steps\":{}}}", if down { 1 } else { -1 })
            } else { format!("{{\"t\":\"key\",\"name\":\"{key}\",\"down\":{down}}}") };
            command(b, &cmd, errors)
        }
        4 => {
            let (x, y, down) = (rng.below(480) as u16, rng.below(480) as u16, rng.below(2) == 0);
            b.touch(x, y, down);
            format!("touch {x} {y} {down}")
        }
        5 => {
            let cmd = match rng.below(4) {
                0 => format!("{{\"t\":\"power\",\"usb\":{}}}", rng.below(2) == 0),
                1 => format!("{{\"t\":\"power\",\"bus5v\":{}}}", rng.below(2) == 0),
                2 => format!("{{\"t\":\"battery\",\"present\":{}}}", rng.below(2) == 0),
                _ => format!("{{\"t\":\"battery\",\"level\":{}}}", rng.below(101)),
            };
            command(b, &cmd, errors)
        }
        _ => { *cycle += 49 * ms; "wait 50 ms".into() }
    };
    *cycle += ms;
    b.advance_to(*cycle);
    what
}

fn command(b: &mut Board, cmd: &str, errors: &mut u64) -> String {
    let j = esp_soc::json::parse_json(cmd).expect("a probe command parses");
    match b.host_command(&j) { Ok(()) => cmd.to_string(), Err(e) => { *errors += 1; format!("{cmd}: {e}") } }
}

/// What an episode does: random steps by the weights of `step`'s kinds; or every bit of every
/// register of every I2C chip flipped in turn (and put back after the step), with the SoC's
/// pins released or (`true`) at random levels.
enum Plan { Random([u64; 7]), Sweep(bool) }

/// Flip bit `bit` of register `reg` of `ep`.
fn flip(ep: &mut dyn I2cDevice, reg: u8, bit: u8) -> (u8, bool) {
    let old = read_reg(ep, reg).unwrap_or(0);
    let ack = ep.start(false) && ep.write(reg) && ep.write(old ^ 1 << bit);
    ep.stop();
    (old, ack)
}

/// One run on a fresh board: the steps after which something changed, with what changed.
fn episode(build: &dyn Fn() -> Board, seed: u64, plan: &Plan) -> Value {
    let mut rng = Rng(seed);
    let mut b = build();
    let pins = pin_count(&b.info.chip.soc);
    let mut keys: Vec<String> = b.info.look.keys.iter().map(|k| k.id.clone()).chain(b.encoders.iter().map(|e| e.id.to_string())).collect();
    if b.pmic.is_some() { keys.push("power".into()); }
    keys.sort();
    keys.dedup();
    let mut eps = endpoints(&b);
    let start = registers(&mut eps);
    let (mut drive, mut cycle, mut errors, mut rebuilt) = ((0u64, 0u64), 0u64, 0u64, 0u32);
    let mut soc = SocView::new();
    let mut last = observe(&mut b, &mut soc);
    last.insert("errors".into(), json!(0));
    let mut log = vec![json!({"step": 0, "do": "build", "set": last})];
    let steps = match plan { Plan::Random(_) => STEPS, Plan::Sweep(_) => eps.len() * 256 * 8 };
    // the SoC's pins at random levels, for the whole sweep (and again after a rebuild)
    let levels = |b: &mut Board, rng: &mut Rng, cycle: u64| -> (u64, u64) {
        let (mut en, mut out) = (0u64, 0u64);
        for pin in 0..pins { match rng.below(3) { 0 => { en |= 1 << pin; out |= 1 << pin } 1 => en |= 1 << pin, _ => {} } }
        let changes: Vec<(u8, bool)> = (0..pins).filter(|p| en & 1 << p != 0).map(|p| (p, out & 1 << p != 0)).collect();
        b.gpio_output_at(cycle, &changes, en, out);
        (en, out)
    };
    let pin_seed = Rng(seed ^ 0xa5a5);
    if let Plan::Sweep(true) = plan { drive = levels(&mut b, &mut pin_seed.clone(), cycle); }
    for n in 1..=steps {
        // as last seen: putting a bit back after the last step may have cut the supply too
        let was_powered = last.get("powered") == Some(&json!(true));
        let mut what = match plan {
            Plan::Random(weights) => step(&mut b, &mut rng, weights, pins, &mut eps, &keys, &mut drive, &mut cycle, &mut errors),
            Plan::Sweep(_) => {
                let (i, reg, bit) = ((n - 1) / 2048, ((n - 1) / 8 % 256) as u8, ((n - 1) % 8) as u8);
                let (name, ep) = &mut eps[i];
                let (old, ack) = flip(&mut **ep, reg, bit);
                let what = format!("{name} [{reg:#04x}] bit {bit} of {old:#04x}{}", if ack { "" } else { " nack" });
                cycle += b.cycles_per_second() / 1000;
                b.advance_to(cycle);
                what
            }
        };
        if was_powered && !BoardModel::powered(&b) && rebuilt < 20 {
            // the supply went away for good: start again on a new board, the SoC's pins released
            rebuilt += 1;
            b = build();
            eps = endpoints(&b);
            drive = (0, 0);
            soc.clear();
            if let Plan::Sweep(true) = plan { drive = levels(&mut b, &mut pin_seed.clone(), cycle); }
            b.advance_to(cycle);
            what += "; supply lost, built again";
        }
        let mut now = observe(&mut b, &mut soc);
        now.insert("errors".into(), json!(errors));
        let changed: Map<String, Value> = now.iter().filter(|(k, v)| last.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let gone: Vec<&String> = last.keys().filter(|k| !now.contains_key(*k)).collect();
        if !changed.is_empty() || !gone.is_empty() {
            let mut e = json!({"step": n, "do": what, "set": changed});
            if !gone.is_empty() { e["unset"] = json!(gone); }
            log.push(e);
        }
        last = now;
        if let Plan::Sweep(_) = plan {
            // put the bit back, for the next
            let (i, reg) = ((n - 1) / 2048, ((n - 1) / 8 % 256) as u8);
            if let Some((_, ep)) = eps.get_mut(i) {
                let now = read_reg(&mut **ep, reg).unwrap_or(0);
                let bit = ((n - 1) % 8) as u8;
                if ep.start(false) && ep.write(reg) { ep.write(now ^ 1 << bit); }
                ep.stop();
            }
        }
    }
    let end = registers(&mut eps);
    json!({"seed": format!("{seed:#x}"), "registers_at_start": start, "log": log, "registers_at_end": end})
}
