//! What a page, the API, a script or a damaged snapshot may hand a machine of every SoC: messages
//! of the protocol with wrong, extreme and missing members, script lines of random words, a
//! snapshot with bytes changed. The machine refuses what it cannot take and never panics (the
//! `regress-checked` profile also checks overflow). `M5EMU_HOSTILE_ROUNDS` gives a longer campaign.
use crate::chip::Chip;
use crate::devices;
use board_kit::BOARD_COMMANDS;
use esp_soc::{protocol, web::WebServer, Machine};
use world::SplitMix64;

fn env(name: &str) -> Option<u64> { std::env::var(name).ok()?.parse().ok() }
fn rounds() -> u64 { env("M5EMU_HOSTILE_ROUNDS").unwrap_or(1500) }
fn below(r: &mut SplitMix64, n: u64) -> u64 { r.next_u64() % n.max(1) }
fn pick<'a, T: ?Sized>(r: &mut SplitMix64, of: &[&'a T]) -> &'a T { of[below(r, of.len() as u64) as usize] }

/// A device per SoC, with the parts most commands need.
const DEVICES: &[&str] = &["core2-v1.3", "cores3", "kevin-c3", "esp32-c5-touch-lcd-1.69", "esp32-c6-touch-amoled-2.16", "tab5", "tab5-p4x", "esp32-s31-korvo-1"];

/// A JSON value of any kind, often at the edge of what a number or a text may be.
fn value(r: &mut SplitMix64, depth: u32) -> String {
    match below(r, if depth > 2 { 12 } else { 14 }) {
        0 => below(r, 400).to_string(),
        1 => below(r, 2).to_string(),
        2 => pick(r, &["-1", "0", "63", "64", "255", "65535", "65536", "4294967295", "4294967296", "9223372036854775807", "-9223372036854775808"]).into(),
        3 => pick(r, &["1e308", "-1e308", "1e-308", "0.5", "-0.0", "1e19", "18446744073709551616"]).into(),
        4 => pick(r, &["true", "false", "null"]).into(),
        5 => format!("\"{}\"", pick(r, &["", "a", "power", "boot", "user", "eject", "insert", "test", "image", "ILI9342E", "on", "../../etc/passwd", "\\u0000", "\\ud83d\\ude80"])),
        6 => format!("\"{}\"", "x".repeat(below(r, 5000) as usize)),
        7..=11 => (r.next_u64() as i64 >> below(r, 64)).to_string(),
        12 => format!("[{}]", (0..below(r, 5)).map(|_| value(r, depth + 1)).collect::<Vec<_>>().join(",")),
        _ => format!("{{\"t\":{}}}", value(r, depth + 1)),
    }
}
const MEMBERS: &[&str] = &["x", "y", "down", "line", "data", "src", "action", "pin", "raw", "level", "release", "ssid", "psk", "channel", "internet", "profile", "what", "id",
                           "usb", "bus5v", "present", "temperature", "name", "steps", "accel", "gyro", "humidity", "pressure", "gas", "lux", "infrared", "proximity", "field", "unix",
                           "megabytes", "path", "read_only", "variant", "source"];

fn message(r: &mut SplitMix64) -> String {
    let members = |r: &mut SplitMix64| (0..below(r, 7)).map(|_| format!(",\"{}\":{}", pick(r, MEMBERS), value(r, 0))).collect::<String>();
    match below(r, 5) {
        // the kinds that name a file on the host or reach its network stay out: `wifi` only closed
        0 | 1 => { let kinds: Vec<&str> = protocol::MESSAGES.iter().map(|m| m.0).filter(|k| *k != "wifi").collect(); format!("{{\"t\":\"{}\"{}}}", pick(r, &kinds), members(r)) }
        2 => format!("{{\"t\":\"wifi\",\"internet\":false{}}}", members(r).replace("\"internet\"", "\"x\"")),
        _ => format!("{{\"t\":\"board\",\"cmd\":{{\"t\":\"{}\"{}}}}}", pick(r, BOARD_COMMANDS), members(r)),
    }
}

fn binary(r: &mut SplitMix64) -> Vec<u8> {
    let mut b = vec![pick(r, &[&3u8, &7, &9, &9, &0, &255]).to_owned()];
    let mut n = |r: &mut SplitMix64| { let v = match below(r, 5) { 0 => 0, 1 => u32::MAX, 2 => 8000, 3 => 4, _ => r.next_u64() as u32 }; b.extend_from_slice(&v.to_le_bytes()); };
    n(r); n(r);
    b.extend((0..below(r, 200)).map(|_| r.next_u64() as u8));
    b
}

fn script(r: &mut SplitMix64) -> String {
    const COMMANDS: &[&str] = &["press", "release", "gpio", "poke", "touch", "serial", "world", "bt", "mic", "micwav", "key", "adc", "adcwave", "board", "uart0", "uart1", "knob", "stop", "waituart0", "fly", ""];
    const WORDS: &[&str] = &["0", "1", "-1", "5", "40", "63", "64", "255", "256", "1e999", "nan", "inf", "0x", "0x3ff44004", "ffffffffff", "cw", "ccw", "power", "\\xff", "\\x41", "\\", "{\"t\":\"key\"}", "{", "device", "at", "3,0", "rssi", "||", "é"];
    (0..1 + below(r, 6)).map(|_| {
        let words = (0..below(r, 5)).map(|_| pick(r, WORDS)).collect::<Vec<_>>().join(" ");
        format!("{} {} {words}\n", pick(r, &["0", "0.001", "1", "-1", "nan", "1e30", "x"]), pick(r, COMMANDS))
    }).collect()
}

fn machine<C: Chip>(device: &str) -> Machine<C> {
    let d = devices::find(device).unwrap();
    let mut m = C::machine([2, 0, 0, 0, 0, 1], &d.info.chip, (d.build)()).unwrap();
    m.bus_set_world();
    m
}
trait World { fn bus_set_world(&mut self); }
impl<C: Chip> World for Machine<C> { fn bus_set_world(&mut self) { esp_soc::SocBus::set_world(&mut self.bus, &world::Clock::new(1, 1_765_200_000_000)); } }

/// `f` on the machine of `device`.
macro_rules! on {
    ($device:expr, $f:ident) => {
        match devices::find($device).unwrap().info.chip.soc.as_str() {
            "esp32" => $f::<esp32::Esp32>($device), "esp32s3" => $f::<esp32s3::S3>($device), "esp32c3" => $f::<esp32c3::C3>($device), "esp32c5" => $f::<esp32c5::C5>($device),
            "esp32c6" => $f::<esp32c6::C6>($device), "esp32p4" if $device.ends_with("x") => $f::<esp32p4::P4X>($device), "esp32p4" => $f::<esp32p4::P4>($device), "esp32s31" => $f::<esp32s31::S31>($device), o => panic!("{o}"),
        }
    };
}

fn messages<C: Chip>(device: &str) {
    let mut m = machine::<C>(device);
    let web = WebServer::queued();
    m.web = Some(web.clone());
    let mut r = SplitMix64::new(0x4057 ^ device.len() as u64);
    for n in 0..rounds() {
        let text = message(&mut r);
        web.push_incoming(text.clone());
        if below(&mut r, 8) == 0 { web.push_incoming_bin(binary(&mut r)); }
        // said before it is applied: a panic then names the message that caused it
        println!("{device} {n}: {}", text.chars().take(300).collect::<String>());
        m.host_idle();
        // an answer names no secret and the log does not grow without bound
        web.take_outbox();
        m.host.requests.clear();
        assert!(esp_soc::json::parse_json(&m.state_message()).is_ok(), "{device}: after {text}: {}", m.state_message());
    }
}

fn scripts<C: Chip>(device: &str) {
    let mut m = machine::<C>(device);
    let mut r = SplitMix64::new(0x5c21);
    let mut taken = 0;
    for _ in 0..rounds() {
        let text = script(&mut r);
        println!("{device}: {text}");
        if m.load_script(&text).is_ok() { taken += 1; }
    }
    assert!(taken > 0, "{device}: every script was refused");
}

fn snapshots<C: Chip>(device: &str) {
    let mut m = machine::<C>(device);
    let mut s = emu_snap::Snapper::saver();
    emu_snap::Snap::snap(&mut m, &mut s);
    let state = s.finish().unwrap();
    let mut r = SplitMix64::new(0x5a9);
    for n in 0..rounds() / 50 {
        let mut d = state.clone();
        for _ in 0..1 + below(&mut r, 4) { let at = below(&mut r, d.len() as u64) as usize; d[at] = r.next_u64() as u8; }
        if n % 5 == 0 { d.truncate(below(&mut r, state.len() as u64) as usize); }
        // a failed load ends the run, so each starts from a machine as built
        let mut fresh = machine::<C>(device);
        let mut l = emu_snap::Snapper::loader(d);
        emu_snap::Snap::snap(&mut fresh, &mut l);
        let _ = l.finish();
    }
}

/// A key's edge reaches the SoC's pin as time passes, whether or not the firmware reads the pins:
/// an interrupt on the pin is all that a sleeping firmware has.
fn keys<C: Chip>(device: &str) {
    use emu_core::Bus as _;
    use esp_soc::SocBus as _;
    let mut m = machine::<C>(device);
    let info = devices::find(device).unwrap().info;
    let mut tried = 0;
    for k in info.wiring.as_ref().unwrap().key.iter().filter(|k| k.active.is_none() && !k.toggle && !k.latch) {
        let Some(pin) = k.pin else { continue };
        for down in [true, false] {
            let cmd = esp_soc::json::parse_json(&format!(r#"{{"t":"key","name":"{}","down":{down}}}"#, k.id)).unwrap();
            m.bus.board_command(&cmd).unwrap();
            for _ in 0..40 { m.bus.tick((C::CPU_HZ / 20_000) as u32); }
            assert_eq!(m.bus.gpio_input() >> pin & 1 == 0, down, "{device}: key {} on GPIO{pin}, down {down}", k.id);
        }
        tried += 1;
    }
    assert!(tried > 0, "{device} has no key on a pin");
}
#[test]
fn a_key_reaches_its_pin_without_a_read() { for d in ["atom-echo", "cardputer", "kevin-c3", "esp32-c5-touch-lcd-1.69", "esp32-c6-touch-amoled-2.16", "esp32-p4-function-ev-board", "esp32-s31-korvo-1"] { on!(d, keys); } }

/// A board that loses its supply stops its chip without a page being there, and time goes on for
/// the parts that need none of it, until it is switched on.
#[test]
fn a_board_switches_its_chip_off_and_on_without_a_page() {
    use esp_soc::{HostRequest, SocBus as _};
    let mut m = machine::<esp32::Esp32>("core2-v1.3");
    let mut say = |m: &mut Machine<esp32::Esp32>, c: &str| m.bus.board_command(&esp_soc::json::parse_json(c).unwrap()).unwrap();
    let run = |m: &mut Machine<esp32::Esp32>, ms: u64| { m.max_cycles = m.bus.cycles() + ms * esp32::periph::CPU_HZ / 1000; m.run_switched_off(); std::mem::take(&mut m.host.requests) };
    assert_eq!(run(&mut m, 5), [], "on USB it stays on");
    say(&mut m, r#"{"t":"battery","present":false}"#);
    say(&mut m, r#"{"t":"power","usb":false,"bus5v":false}"#);
    assert_eq!(run(&mut m, 5), [HostRequest::Power(false)]);
    let (at, resets) = (m.bus.cycles(), m.reboots);
    m.switch_off();
    assert_eq!(run(&mut m, 50), []);
    assert_eq!((m.bus.cycles() - at, m.reboots), (50 * esp32::periph::CPU_HZ / 1000, resets), "time passes, and no reset is counted");
    say(&mut m, r#"{"t":"power","usb":true}"#);
    assert_eq!(run(&mut m, 5), [HostRequest::Power(true)]);
}

#[test]
fn no_message_from_a_page_panics_a_machine() { for d in DEVICES { on!(*d, messages); } }
#[test]
fn no_script_panics_a_machine() { for d in DEVICES { on!(*d, scripts); } }
#[test]
fn no_damaged_snapshot_panics_a_machine() { for d in DEVICES { on!(*d, snapshots); } }
