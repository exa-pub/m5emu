//! m5emu — ESP32 boards that run unmodified firmware and are operated from a web page.
//!
//!     m5emu firmware.bin                      # then open http://127.0.0.1:8080
//!
//! The firmware is a flash image as M5Burner or `esptool merge_bin` produces it (bootloader at
//! 0x1000, partition table at 0x8000), a bare application image (booted directly), or several
//! `OFFSET:FILE` pairs. Everything else — the display, touch, the power key, battery and USB,
//! the IMU, the SD card, sound in and out, the WiFi access point the board sees — is on the page.
use chip::Chip;
use emu_core::Core;
use esp_soc::{HostRequest, Machine, Soc, SocBus, Stop};
use std::time::Duration;

/// The web UI, compiled in so the binary is all there is to start.
const ASSETS: &[(&str, &[u8])] = &[
    ("/index.html", include_bytes!("../../../web/index.html")),
    ("/app.js", include_bytes!("../../../web/app.js")),
    ("/style.css", include_bytes!("../../../web/style.css")),
    ("/api/openapi.yaml", include_bytes!("../../../api/openapi.yaml")),
];

#[cfg(unix)]
mod branch;
mod chip;
mod devices;
#[cfg(feature = "profile")]
mod profile;
#[cfg(test)]
mod lockstep;
mod coproc;
mod snapshot;
mod crash;
#[cfg(test)]
mod api_spec;
#[cfg(test)]
mod board_props;
#[cfg(test)]
mod hostile;

/// The release version when the build was given one (CI sets `M5EMU_VERSION`), else the crate's.
const VERSION: &str = match option_env!("M5EMU_VERSION") { Some(v) => v, None => concat!(env!("CARGO_PKG_VERSION"), "-dev") };

// The mask ROMs built into the binary (`embed-rom` feature): `EMBEDDED_ROMS`, (file name, bytes).
include!(concat!(env!("OUT_DIR"), "/embedded_roms.rs"));

const USAGE: &str = "\
usage: m5emu [options] [FIRMWARE | OFFSET:FILE ...]

  FIRMWARE              flash image (merged, starts at offset 0) or application image
  OFFSET:FILE           raw data for the flash at OFFSET, e.g. 0x1000:bootloader.bin

options:
  --device NAME         which device to emulate (default core2-v1.3); --list-devices prints them all;
                        FILE.toml or FILE.toml:ID: a board described by a file in the schema of a device.toml
  --rom PATH            mask ROM ELF (esp32_rev300_rom.elf, esp32s3_rev0_rom.elf, ...) or the directory holding them
  --port N              web UI port (default 8080); --listen ADDR to bind elsewhere than 127.0.0.1
  --no-web              run without the web UI
  --serial-port [ID=]N  serve the board's USB serial port at rfc2217://127.0.0.1:N, for esptool, pyserial and
                        idf.py: the bytes, the baud rate, DTR and RTS; ID picks a connector (repeatable)
  --allow-host NAME     a host name the page and the API may be reached by, besides localhost and IP addresses
                        (repeatable; requests addressed to any other name are refused, against DNS rebinding)
  --files DIR           the directory files named by the page or the API (a card image, a camera picture) may
                        come from; without it they name none
  --wifi SPEC           access point the board sees: ssid=NAME,psk=PASS[,chan=N][,rssi=DBM][,profile=NAME][,rate=MBIT|mcs=N]
                        (default ssid=M5EMU,psk=m5emu-wifi, rssi=-40, profile=openwrt-ath9k with Minstrel-HT;
                        rate or mcs fixes the rate; profiles: openwrt-ath9k openwrt-mt7915 consumer-broadcom enterprise keenetic-kn1011 bench)
  --no-wifi             no access point
  --no-internet         keep the emulated network closed: no NAT to the host's network
  --seed N              the world's seed: the chip's random numbers come from it (default: drawn at random, printed)
  --epoch SECONDS       Unix time at the start of the run, for the RTC and NTP (default: the host's clock, printed)
  --record FILE         write the seed, the epoch and everything the host's network hands in to FILE
  --replay FILE         play FILE back instead of using the host's network: the run repeats the recorded one
  --pcap FILE           write the air (802.11, encrypted as it is there; BLE), the emulated networks and --ble's
                        HCI to FILE as pcapng, for Wireshark or tshark (scripts/pcap-check.py)
  --sd FILE             microSD card image (default: a blank 64 MB FAT16 card); --no-sd for an empty slot
  --flash FILE          keep the flash contents in FILE across runs (created when missing)
  --lcd NAME            display controller variant, for devices built with more than one (ILI9342C, ILI9342E)
  --chip-rev N          the ESP32-P4's silicon, for boards built with either: 1 (v1.x) or 3 (v3.x); default the device's
  --mac XX:XX:XX:XX:XX:XX   factory MAC address in the eFuses
  --elf FILE            symbols for traces and reports
  --ble                 replace the firmware's BLE controller by the packet-level model at its VHCI
                        (S3, C3, C5, C6; needs --elf); without it the S3's runs on its link-controller model
  --coprocessor FILE    firmware of the board's co-processor (an app image or a merged image)
  --seconds N           stop after N seconds of emulated time
  --fast                run as fast as the host allows instead of in real time (the network then lags)
  --timing MODEL        realistic (default): branches, calls and misses of the flash / PSRAM cache cost cycles;
                        ideal: every instruction takes one cycle at 240 MHz and all memory is equally fast
  --console LIST        print only these consoles of the guest to stdout: usb, uart0, uart1, uart2
                        (comma-separated; default all: firmware that logs to two prints twice)
  --no-jit              interpret instead of compiling the firmware to native code (same results, slower)
  --script FILE         timed input script (touch, serial ...); --screenshot FILE.png at exit
  --speaker-wav FILE    write what the speaker plays to FILE (16-bit PCM WAV), as a listener hears it: after
                        the parts on the line (an amplifier switched off is silence), at the rate and channels
                        of the first sound (later sound at another rate resampled to it), with silence for the
                        time nothing plays, from the run's start to its end; the microphones' counterpart is
                        the script's `micwav`; GET /api/speaker.wav serves the last seconds of the same stream
  --branches FILE       boot once, then fork a run for every branch FILE lists (one JSON object per line:
                        seconds, stdout, stderr, and optionally script, screenshot, at, name; - reads stdin);
                        each repeats the uninterrupted run with its script (docs/snapshots.md)
  --branch-jobs N       processes running at once with --branches, the trunk counted while it runs
                        (default 1: the branches one after the other)
  --save-snapshot [SECONDS:]FILE  save the whole machine to FILE at SECONDS of emulated time (default: at
                        --seconds), then go on; the run before it must not use the host's network (--no-internet)
  --load-snapshot FILE  start from a snapshot instead of booting: the same build, device, ROM, firmware and
                        options as the run that saved it; a --script's actions must come after its time
  --debug AREAS         comma-separated areas that print what they do: a device by name or prefix (spi covers
                        SPI0..3, i2c, wifi, usb_otg ...), or rom, net, wifi-frames, air, ble, bt (BR/EDR frames
                        and the phone's packets), aes, cache (S3 cache configuration), clock (each CPU clock
                        change), camera (each VSYNC), mmio (every register access), rt (real-time pacing),
                        irq (interrupts per line and source at exit), pcs (the hottest code), coproc (the
                        co-processor's registers and hot code), all
  --log-periph          report the first access to every register nothing models, in a block without a
                        model or in a modelled device's fallback storage (in model)
  --log-periph-touch    with --log-periph, also the first access to every register (scripts/census.py)
  --coverage FILE       write to FILE (JSON) which register blocks and board parts the run reached, the signals
                        it routed to pins, the outputs it drove and the I2C addresses it called
  --mutate KIND         break one kind of hardware on purpose, to see which proofs notice (repeatable):
                        i2c-corrupt i2c-absent gpio-irq display-blank touch-dead keys-dead wifi-off psram-late
  --web-dir DIR         serve the UI from DIR instead of the built-in copy
  --list-devices        print the devices and exit
  --wiring ID|all       print a device's wiring as JSON and exit: its buses, parts with their
                        addresses, selects and lines, keys, and the named lines with their sources
                        (`null` for a device still built by code), and `screen_rotation`, the degrees
                        clockwise that turn a screenshot the way the case holds the panel; `all`: every
                        device, an array
  --version             print the version and exit
  --dump-regs           print the CPU registers of both cores at exit
  --disasm ADDR[,N]     disassemble N instructions at ADDR when the run ends (with --seconds 0: right after loading)
  --debugger CMDLINE    a debugger on the chip's cores that serves semihosting, as probe-rs and OpenOCD do: the
                        guest reads CMDLINE, prints to stderr and ends the run (`semihosting exit STATUS` in
                        the log); any other breakpoint stops the run (scripts/esp-hal-tests.py)
  --profile-jit         where the host time goes, by phase of the run loop and by guest op (a build with the
                        `profile` feature)

script lines (--script): SECONDS COMMAND [ARGS], e.g. `5.0 touch 108 212 1`
  touch X Y 1|0         press or lift the touch panel
  serial TEXT           a line typed into the console on the USB connector (UART0 on the ESP32, USB
                        Serial/JTAG on the S3, C3 and C6, or the OTG CDC-ACM port when firmware switched to it)
  key TEXT              bytes typed there, with \\r \\n \\t \\\\ and \\xNN escapes (`key \\x03` is Ctrl-C)
  uart0 TEXT, uart1 TEXT   a line typed into that UART
  board JSON            a board command as the page sends it: {\"t\":\"key\",\"name\":\"a\",\"down\":true}
  press GPIO [MS], release GPIO, gpio GPIO 0|1   drive a pin; knob cw|ccw [N]   turn the encoder
  adc GPIO VOLTS, adcwave GPIO FILE RATE_HZ      a voltage on an analog pad
  mic HZ SECONDS [AMPLITUDE]                     a tone for the microphones (amplitude 1: 94 dB SPL)
  micwav FILE.wav [GAIN]                         a recording (16-bit PCM WAV) for the microphones;
                                                 what the speaker plays goes to --speaker-wav FILE
  poke ADDR VALUE                                a word into memory
  world COMMAND                                  the world around the device: positions, walls,
                                                 interference, access points, BLE peers
  ble COMMAND                                    the packet-level BLE peer (needs --ble)
  waituart0 TIMEOUT TEXT [|| TEXT ...]           wait up to TIMEOUT seconds for TEXT, or one of several,
                                                 on UART0
  coprocessor reset                              the board's second chip restarts; the main chip is not told
  stop                                           end the run
  bt inquire [S] | connect [ADDR] | pin DIGITS | spp | send TEXT | a2dp | play tone HZ SECONDS | stop | disconnect
                                                 the world's Bluetooth phone

console: the guest's console goes to stdout, the emulator's log to stderr.
";

/// The environment variables a run reads (`esp_soc::knobs`), for `--help`.
fn environment() -> String {
    let mut out = String::from("\nenvironment (results: may change what a run computes; exact: claimed not to, checked by\n\
                                scripts/regress.py --twice env:NAME=VALUE; output: what is printed or where files are found):\n");
    for k in esp_soc::knobs::KNOBS {
        let effect = match k.effect { esp_soc::knobs::Effect::Results => "results", esp_soc::knobs::Effect::Exact => "exact", esp_soc::knobs::Effect::Output => "output" };
        out.push_str(&format!("  {:<22} {:<8} {}\n", k.name, effect, k.what));
    }
    out
}

#[derive(Default)]
struct Options {
    board: String,
    rom: Option<String>,
    port: u16,
    listen: String,
    /// serial ports served over RFC 2217: the connector's id (none: the first) and the TCP port
    serial_ports: Vec<(Option<String>, u16)>,
    allow_hosts: Vec<String>,
    files: Option<String>,
    web: bool,
    wifi: Option<String>,
    internet: bool,
    seed: Option<u64>,
    epoch_ms: Option<u64>,
    record: Option<String>,
    replay: Option<String>,
    pcap: Option<String>,
    sd: Option<String>,
    no_sd: bool,
    flash_file: Option<String>,
    lcd: Option<String>,
    chip_rev: Option<u32>,
    mac: [u8; 6],
    elf: Option<String>,
    ble: bool,
    coprocessor: Option<String>,
    seconds: Option<f64>,
    fast: bool,
    ideal_timing: bool,
    no_jit: bool,
    /// the consoles printed, a mask as `Machine::console.mask`
    console: Option<u32>,
    profile_jit: bool,
    debugger: Option<String>,
    script: Option<String>,
    screenshot: Option<String>,
    speaker_wav: Option<String>,
    branches: Option<String>,
    branch_jobs: usize,
    save_snapshot: Option<(Option<f64>, String)>,
    load_snapshot: Option<String>,
    debug: Option<String>,
    log_periph: bool,
    coverage: Option<String>,
    mutations: Vec<esp_periph::audit::Mutation>,
    web_dir: String,
    disasm: Option<(u32, usize)>,
    dump_regs: bool,
    images: Vec<(Option<u32>, String)>,
}

fn parse_number(s: &str) -> Option<u32> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => s.parse().ok() }
}

fn parse_number64(s: &str) -> Option<u64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) { Some(hex) => u64::from_str_radix(hex, 16).ok(), None => s.parse().ok() }
}

/// The host's clock, in ms since the Unix epoch: the default epoch of a live run.
fn host_unix_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

/// A seed for a live run that names none: from the host's clock and process id, printed so the
/// run can be repeated.
fn random_seed() -> u64 {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    world::SplitMix64::new(nanos ^ (u64::from(std::process::id()) << 32)).next_u64()
}

/// The world's seed and epoch, and the host side of the NAT: live, recording or replaying.
fn world_setup(o: &Options) -> Result<(world::Clock, world::net::boundary::Boundary, Option<world::net::boundary::InputJournal>), String> {
    use world::net::boundary::{Boundary, Header, InputJournal};
    if let Some(path) = &o.replay {
        if o.record.is_some() { return Err("--record and --replay exclude each other".into()); }
        let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let (h, b, page) = Boundary::replay(std::io::BufReader::new(file)).map_err(|e| format!("{path}: {e}"))?;
        if o.seed.is_some_and(|s| s != h.seed) || o.epoch_ms.is_some_and(|e| e != h.epoch_ms) { return Err(format!("{path} was recorded with seed {} and epoch {} ms; --seed and --epoch must agree or be left out", h.seed, h.epoch_ms)); }
        return Ok((world::Clock::new(h.seed, h.epoch_ms), b, Some(InputJournal::Replay(page))));
    }
    let clock = world::Clock::new(o.seed.unwrap_or_else(random_seed), o.epoch_ms.unwrap_or_else(host_unix_ms));
    let (boundary, journal) = match &o.record {
        Some(path) => {
            let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
            let header = Header { seed: clock.seed, epoch_ms: clock.epoch_ms, resolver: world::net::nat::host_resolver() };
            let log: world::net::boundary::SharedLog = std::sync::Arc::new(std::sync::Mutex::new(Box::new(std::io::BufWriter::new(file))));
            (Boundary::record(log.clone(), header).map_err(|e| format!("{path}: {e}"))?, Some(InputJournal::Record(log)))
        }
        None => (Boundary::live(), None),
    };
    Ok((clock, boundary, journal))
}

fn parse_args() -> Result<Options, String> {
    let mut o = Options { board: "core2-v1.3".into(), port: 8080, listen: "127.0.0.1".into(), web: true, wifi: Some("ssid=M5EMU,psk=m5emu-wifi".into()), internet: true,
                          mac: [0x24, 0x0a, 0xc4, 0x4d, 0x35, 0x01], branch_jobs: 1, ..Default::default() };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "-h" | "--help" => { print!("{USAGE}{}", environment()); std::process::exit(0); }
            "--version" | "-V" => { println!("m5emu {VERSION}"); std::process::exit(0); }
            "--list-devices" | "--list-boards" => { print!("{}", devices::list()); std::process::exit(0); }
            "--wiring" => { println!("{}", devices::wiring(&value("--wiring")?)?); std::process::exit(0); }
            // for development (scripts/wiring_probe.py), not in the help
            "--probe" => { print!("{}", devices::probe(&value("--probe")?)?); std::process::exit(0); }
            "--device" | "--board" => o.board = value("--device")?,
            "--rom" => o.rom = Some(value("--rom")?),
            "--port" => o.port = value("--port")?.parse().map_err(|_| "--port needs a number")?,
            "--serial-port" => {
                let v = value("--serial-port")?;
                let (id, tcp) = v.split_once('=').map_or((None, v.as_str()), |(id, tcp)| (Some(id.to_string()), tcp));
                o.serial_ports.push((id, tcp.parse().map_err(|_| "--serial-port needs [ID=]PORT")?));
            }
            "--listen" => o.listen = value("--listen")?,
            "--allow-host" => o.allow_hosts.push(value("--allow-host")?),
            "--files" => o.files = Some(value("--files")?),
            "--no-web" => o.web = false,
            "--wifi" => o.wifi = Some(value("--wifi")?),
            "--no-wifi" => o.wifi = None,
            "--no-internet" => o.internet = false,
            "--seed" => o.seed = Some(parse_number64(&value("--seed")?).ok_or("--seed needs a number")?),
            "--epoch" => {
                let s: f64 = value("--epoch")?.parse().map_err(|_| "--epoch needs Unix seconds")?;
                if !(0.0..1e11).contains(&s) { return Err("--epoch needs Unix seconds".into()); }
                o.epoch_ms = Some((s * 1000.0).round() as u64);
            }
            "--pcap" => o.pcap = Some(value("--pcap")?),
            "--record" => o.record = Some(value("--record")?),
            "--replay" => o.replay = Some(value("--replay")?),
            "--sd" => o.sd = Some(value("--sd")?),
            "--no-sd" => o.no_sd = true,
            "--flash" => o.flash_file = Some(value("--flash")?),
            "--lcd" => o.lcd = Some(value("--lcd")?),
            "--chip-rev" => o.chip_rev = Some(match value("--chip-rev")?.as_str() { "1" => 1, "3" => 3, v => return Err(format!("--chip-rev {v}: 1 or 3")) }),
            "--mac" => {
                let v = value("--mac")?;
                let bytes: Result<Vec<u8>, _> = v.split(':').map(|b| u8::from_str_radix(b, 16)).collect();
                o.mac = bytes.unwrap_or_default().try_into().map_err(|_| format!("--mac {v}: expected six hexadecimal octets"))?;
            }
            "--elf" => o.elf = Some(value("--elf")?),
            "--ble" => o.ble = true,
            "--coprocessor" => o.coprocessor = Some(value("--coprocessor")?),
            "--seconds" => o.seconds = Some(value("--seconds")?.parse().ok().filter(|s| (0.0..1e9).contains(s)).ok_or("--seconds needs a number of seconds")?),
            "--fast" => o.fast = true,
            "--no-jit" => o.no_jit = true,
            "--console" => {
                let v = value("--console")?;
                o.console = Some(v.split(',').try_fold(0, |m, c| Ok::<u32, String>(m | match c { "usb" => 1, "uart0" => 2, "uart1" | "uart2" => 4, _ => return Err(format!("--console {v}: usb, uart0, uart1 or uart2, comma-separated")) }))?);
            }
            // a development build only (feature `profile`): see src/profile.rs
            "--profile-jit" => o.profile_jit = true,
            "--debugger" => o.debugger = Some(value("--debugger")?),
            "--timing" => o.ideal_timing = match value("--timing")?.as_str() { "realistic" => false, "ideal" => true, other => return Err(format!("--timing is realistic or ideal, not {other}")) },
            "--script" => o.script = Some(value("--script")?),
            "--screenshot" => o.screenshot = Some(value("--screenshot")?),
            "--speaker-wav" => o.speaker_wav = Some(value("--speaker-wav")?),
            "--branches" => o.branches = Some(value("--branches")?),
            "--branch-jobs" => o.branch_jobs = value("--branch-jobs")?.parse().ok().filter(|&n| n > 0).ok_or("--branch-jobs needs a positive number")?,
            "--save-snapshot" => o.save_snapshot = Some(snapshot::parse_save(&value("--save-snapshot")?)?),
            "--load-snapshot" => o.load_snapshot = Some(value("--load-snapshot")?),
            "--debug" => o.debug = Some(value("--debug")?),
            "--log-periph" => o.log_periph = true,
            "--log-periph-touch" => { o.log_periph = true; esp_periph::mmio::LOG_TOUCH.store(true, std::sync::atomic::Ordering::Relaxed); }
            "--coverage" => o.coverage = Some(value("--coverage")?),
            "--mutate" => o.mutations.push(esp_periph::audit::Mutation::parse(&value("--mutate")?)?),
            "--dump-regs" => o.dump_regs = true,
            "--web-dir" => o.web_dir = value("--web-dir")?,
            "--disasm" => {
                let v = value("--disasm")?;
                let (addr, n) = v.split_once(',').unwrap_or((&v, "32"));
                o.disasm = Some((parse_number(addr).ok_or("--disasm needs an address")?, n.parse().map_err(|_| "--disasm: bad count")?));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            image => match image.split_once(':').and_then(|(off, file)| parse_number(off).map(|off| (off, file))) {
                Some((off, file)) => o.images.push((Some(off), file.to_string())),
                None => o.images.push((None, image.to_string())),
            },
        }
    }
    Ok(o)
}

/// The mask ROM: where the option says, where the environment says, next to the working
/// directory, next to the executable, or where ESP-IDF's tools put it.
fn find_rom(option: Option<&str>, name: &str) -> Result<Vec<u8>, String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    let mut add = |p: std::path::PathBuf| { if p.is_dir() { candidates.push(p.join(name)); } else { candidates.push(p); } };
    if let Some(p) = option { add(p.into()); }
    if let Ok(p) = std::env::var("M5EMU_ROM") { add(p.into()); }
    // a ROM named explicitly comes before the one built in; the places searched come after it
    for c in &candidates { if let Ok(bytes) = std::fs::read(c) { eprintln!("[emu] mask ROM: {}", c.display()); return Ok(bytes); } }
    if let Some((_, rom)) = EMBEDDED_ROMS.iter().find(|(n, _)| *n == name) { return Ok(rom.to_vec()); }
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    let mut add = |p: std::path::PathBuf| { if p.is_dir() { candidates.push(p.join(name)); } else { candidates.push(p); } };
    for dir in ["rom", "."] { add(dir.into()); }
    if let Ok(exe) = std::env::current_exe() { for up in exe.ancestors().skip(1).take(4) { candidates.push(up.join("rom").join(name)); } }
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(entries) = std::fs::read_dir(format!("{home}/.espressif/tools/esp-rom-elfs")) {
            let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort(); dirs.reverse();
            for d in dirs { candidates.push(d.join(name)); }
        }
    }
    for c in &candidates { if let Ok(bytes) = std::fs::read(c) { eprintln!("[emu] mask ROM: {}", c.display()); return Ok(bytes); } }
    Err(format!("the mask ROM {name} was not found.\nIt is published by Espressif in github.com/espressif/esp-rom-elfs; run scripts/fetch-rom.sh, or point --rom at the file."))
}

/// How the chip comes up after a reset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Boot {
    /// from the reset vector: mask ROM, second-stage bootloader, application
    Rom,
    /// the application image at this flash offset, entered as the bootloader would
    App(usize),
    /// nothing bootable in flash
    Empty,
}

/// What kind of image this is, by its contents: a whole flash image has a bootloader at the
/// SoC's offset and a partition table at 0x8000 or, moved by `CONFIG_PARTITION_TABLE_OFFSET`
/// (the P4's rev-3 builds put it at 0x10000), at a later 4 KB boundary below 0x20000; anything
/// else that starts with the image magic is an application.
fn default_offset<S: Soc>(data: &[u8]) -> Result<u32, String> {
    // an entry's magic, followed by another entry's or the table's MD5 marker
    let table = (0x8000..0x20000).step_by(0x1000).any(|at| {
        data.get(at..at + 2) == Some(&[0xaa, 0x50][..]) && matches!(data.get(at + 32..at + 34), Some([0xaa, 0x50] | [0xeb, 0xeb]))
    });
    let merged = data.len() > 0x8002 && data[S::BOOTLOADER_OFFSET] == 0xe9 && table;
    if merged { Ok(0) } else if data.first() == Some(&0xe9) { Ok(0x1_0000) }
    else { Err(format!("not a flash image or application image for the {} (no image magic at {:#x}, no application header)", S::NAME, S::BOOTLOADER_OFFSET)) }
}

fn write_image<S: Soc>(m: &mut Machine<S>, offset: Option<u32>, data: &[u8]) -> Result<u32, String> {
    let offset = match offset { Some(o) => o, None => default_offset::<S>(data)? };
    m.write_flash(offset as usize, data).map_err(|e| format!("{e} ({} bytes at {:#x})", data.len(), offset))?;
    Ok(offset)
}

/// Decide how to boot from the straps and from what is in flash now. With a program at a serial
/// port a blank board runs its ROM, as one on a desk does: that is what the program talks to.
fn boot_mode<S: Soc>(m: &mut Machine<S>, serial: bool) -> Boot {
    let download = m.in_download_mode();
    let flash = m.bus.flash_image();
    if download || flash.get(S::BOOTLOADER_OFFSET) == Some(&0xe9) { Boot::Rom }
    else if flash.get(0x1_0000) == Some(&0xe9) { Boot::App(0x1_0000) }
    else if serial { Boot::Rom }
    else { Boot::Empty }
}

/// `enter` as the straps, the flash and the serial ports have it now; `waits`: for firmware to come.
fn enter_as_found<S: Soc>(m: &mut Machine<S>, o: &Options, waits: &mut bool) {
    let boot = boot_mode(m, !o.serial_ports.is_empty() || m.port_in_use());
    *waits = boot == Boot::Empty;
    enter(m, boot);
}

/// Bring the chip up after a reset has put the cores at the reset vector.
fn enter<S: Soc>(m: &mut Machine<S>, boot: Boot) {
    match boot {
        Boot::Rom => {}
        Boot::App(offset) => match m.boot_app(offset) {
            Ok(entry) => m.host_log(format!("application at {offset:#x} entered directly at {entry:#010x} (no bootloader in flash)")),
            Err(e) => { m.host_log(format!("cannot start the application at {offset:#x}: {e}")); m.host.paused = true; }
        },
        Boot::Empty => { m.host_log("the flash holds no firmware: drop an image on the page or pass one on the command line"); m.host.paused = true; }
    }
}

fn save_flash<S: Soc>(m: &Machine<S>, path: &str) {
    if let Err(e) = std::fs::write(path, m.bus.flash_image()) { eprintln!("[emu] {path}: {e}"); }
}

fn run() -> Result<(), String> {
    let o = parse_args()?;
    if let Some(areas) = &o.debug { std::env::set_var("ESP_EMU_DEBUG", areas); }
    let device = devices::find(&o.board)?;
    match device.info.chip.soc.as_str() {
        soc if soc != "esp32p4" && o.chip_rev.is_some() => Err(format!("--chip-rev: {} is not an ESP32-P4 board", device.id())),
        "esp32" => run_on::<esp32::Esp32>(o, device),
        "esp32s3" => run_on::<esp32s3::S3>(o, device),
        "esp32c3" => run_on::<esp32c3::C3>(o, device),
        "esp32c6" => run_on::<esp32c6::C6>(o, device),
        "esp32c5" => run_on::<esp32c5::C5>(o, device),
        // v3 silicon is named by its package: ESP32-P4X… (m5emu's convention, see the device files);
        // --chip-rev picks the other silicon for a board that was built with both
        "esp32p4" if o.chip_rev.map_or(device.info.chip.package.contains("P4X"), |r| r >= 3) => run_on::<esp32p4::P4X>(o, device),
        "esp32p4" => run_on::<esp32p4::P4>(o, device),
        "esp32s31" => run_on::<esp32s31::S31>(o, device),
        other => Err(format!("{}: the emulator has no {other} yet", device.id())),
    }
}

/// What a run that saves or loads a snapshot cannot have: state outside the machine that the file
/// cannot hold.
fn check_snapshot_options(o: &Options) -> Result<(), String> {
    let refuse = [(o.record.is_some(), "--record"), (o.replay.is_some(), "--replay"), (o.flash_file.is_some(), "--flash (a file written in place)"),
                  (o.sd.is_some(), "--sd FILE (a file written in place)"), (o.save_snapshot.is_some() && o.branches.is_some(), "--branches"),
                  (o.save_snapshot.is_some() && o.load_snapshot.as_ref().is_some_and(|l| o.save_snapshot.as_ref().is_some_and(|s| &s.1 == l)), "saving to the file it loads")];
    match refuse.iter().find(|(given, _)| *given) {
        Some((_, what)) => Err(format!("a snapshot cannot be saved or loaded with {what}")),
        None => Ok(()),
    }
}

/// A cold start: the chip comes out of power-on reset.
fn start<S: Soc>(m: &mut Machine<S>, o: &Options, waits: &mut bool) {
    m.bus.request_reset(chip::RST_POWERON);
    m.reboot();
    m.host.paused = false;
    enter_as_found(m, o, waits);
}

/// Run the machine until `limit` (bus cycles), until it pauses at `m.pause_at`, or until it stops
/// with nobody to resume it; meanwhile serve what the page asks for and reboot the chip when it
/// resets.
fn drive<C: Chip>(m: &mut Machine<C>, o: &Options, waits: &mut bool, limit: u64, saved_at: &mut std::time::Instant) -> Result<(), String> {
    loop {
        if !m.host.paused && m.host.powered && !m.host.held {
            m.max_cycles = limit;
            match m.run(u64::MAX) {
                Stop::SwReset => {
                    let button = m.take_button_reset();
                    let cause = m.reboot();
                    if !o.ideal_timing { C::realistic_timing(m, false)?; }
                    m.host_log(if button { "reset button".to_string() } else { format!("chip reset, cause {cause}") });
                    enter_as_found(m, o, waits);
                }
                Stop::Halted | Stop::MaxInsns => {}
                Stop::Unimplemented(pc, raw) => { m.host_log(format!("instruction {raw:#08x} at {pc:#010x} ({}) is not implemented: stopped; reset to restart", m.sym(pc))); m.host.paused = true; }
                Stop::Exit(status) => { m.host_log(format!("semihosting exit {status}")); m.host.paused = true; }
                other => { let regs = m.dump_regs(); m.host_log(format!("stopped: {other:?}\n{regs}")); m.host.paused = true; }
            }
        } else if !m.host.paused {
            m.max_cycles = limit;
            m.run_switched_off();
        } else {
            m.host_idle();
            std::thread::sleep(Duration::from_millis(20));
        }
        // what the page asked for between rounds
        for request in std::mem::take(&mut m.host.requests) {
            match request {
                HostRequest::Pause => { m.host.paused = true; m.host_log("paused"); }
                HostRequest::Resume => { m.host.paused = false; }
                HostRequest::Power(false) => { m.switch_off(); m.host_log("the board switched off"); }
                HostRequest::Power(true) => { m.host_log("the board switched on"); start(m, o, waits); }
                HostRequest::Enable(false) => { m.switch_off(); m.host_log("held in reset"); }
                HostRequest::Enable(true) => {
                    m.host.held = false;
                    start(m, o, waits);
                    let mode = if m.in_download_mode() { "out of reset, into the download mode" } else { "out of reset" };
                    m.host_log(mode);
                }
                HostRequest::PortOpened => if *waits { start(m, o, waits); },
                HostRequest::Flash { offset, data } => match write_image(m, offset, &data) {
                    Ok(at) => {
                        m.host_log(format!("{} bytes written to flash at {at:#x}; restarting", data.len()));
                        start(m, o, waits);
                    }
                    Err(e) => m.host_log(format!("flash image rejected: {e}")),
                },
            }
        }
        if m.bus.cycles() >= limit || m.bus.cycles() >= m.pause_at || m.script_ended() { break; }
        // with nobody to resume it, a stopped machine is the end of the run
        if !o.web && m.host.paused { break; }
        if let Some(path) = &o.flash_file { if saved_at.elapsed() > Duration::from_secs(5) { save_flash(m, path); *saved_at = std::time::Instant::now(); } }
    }
    Ok(())
}

fn run_on<C: Chip>(mut o: Options, device: board_kit::Device) -> Result<(), String> {
    // with branches, what the trunk prints is kept for the branches' logs
    #[cfg(unix)]
    let mut capture = match &o.branches {
        Some(_) => {
            branch::check_options(o.web, o.internet, o.wifi.is_some(), o.record.is_some(), o.replay.is_some(), o.flash_file.is_some(), o.sd.is_some(),
                                  o.seconds.is_some(), o.script.is_some(), o.screenshot.is_some())?;
            Some(branch::Capture::start()?)
        }
        None => None,
    };
    #[cfg(not(unix))]
    if o.branches.is_some() { return Err("--branches needs fork(), which this system does not have".into()); }
    if o.branches.is_some() && o.speaker_wav.is_some() { return Err("--speaker-wav and --branches exclude each other: every branch would write the one file".into()); }
    if o.branches.is_some() && o.pcap.is_some() { return Err("--pcap and --branches exclude each other: every branch would write the one file".into()); }
    let rom = find_rom(o.rom.as_deref(), C::ROM_ELF)?;
    // a snapshot to start from: its seed and epoch are the run's unless the options name them
    let mut loaded = match &o.load_snapshot {
        Some(path) => {
            let (id, state) = snapshot::read(path)?;
            let number = |k: &str| id.get(k).and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{path}: the header has no {k}"));
            o.seed = Some(o.seed.map_or_else(|| number("seed"), Ok)?);
            o.epoch_ms = Some(o.epoch_ms.map_or_else(|| number("epoch_ms"), Ok)?);
            Some((path.clone(), id, state))
        }
        None => None,
    };
    if o.save_snapshot.is_some() || loaded.is_some() { check_snapshot_options(&o)?; }
    // what the machine is built from, for a snapshot's header
    let mut id = snapshot::Identity::new();
    id.add("build", snapshot::build_id(VERSION));
    id.add("device", device.id());
    id.add("soc", C::NAME);
    id.add("rom", snapshot::digest(&rom));
    // the environment variables that change how the machine computes (esp_soc::knobs)
    let knobs = esp_soc::knobs::set();
    id.add("env", if knobs.is_empty() { "-".to_string() } else { knobs.join(" ") });
    if !knobs.is_empty() { eprintln!("[emu] environment: {} (esp_soc::knobs)", knobs.join(" ")); }
    // the audit's instruments act from the machine's construction on
    // (a trunk of branches records it for the branches that want it: they are forked from it)
    if o.coverage.is_some() || o.branches.is_some() { esp_periph::audit::enable_coverage(); }
    for &m in &o.mutations { esp_periph::audit::mutate(m); }
    id.add("mutate", o.mutations.iter().map(|m| m.name()).collect::<Vec<_>>().join(","));
    let board = (device.build)();
    let has_card = board.info.has_part("sd");
    let mut m = C::machine(o.mac, &device.info.chip, board).map_err(|e| format!("{}: {e}", device.id()))?;
    m.host.version = VERSION;
    if !o.mutations.is_empty() { m.host_log(format!("mutated on purpose: {}", o.mutations.iter().map(|m| m.name()).collect::<Vec<_>>().join(", "))); }
    if let Some(dir) = &o.files {
        if !std::path::Path::new(dir).is_dir() { return Err(format!("--files {dir}: not a directory")); }
        m.host.files = Some(dir.into());
    }
    if !o.ideal_timing { C::realistic_timing(&mut m, true)?; }
    for core in &mut m.cores { core.set_jit(!o.no_jit); }
    if let Some(mask) = o.console { m.console.mask = mask; }
    // (M5EMU_INTERPRET_BLOCKS keeps the RISC-V cores off native code on purpose)
    if !o.no_jit && m.cores[0].jit_available() && !m.cores[0].jit_active() && std::env::var_os("M5EMU_INTERPRET_BLOCKS").is_none() {
        m.host_log("no native code: the host refused executable memory, so the CPU is interpreted");
    }
    m.load_rom(&rom)?;
    if let Some(path) = &o.elf { m.add_symbols(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)?; }
    // M5EMU_TRACE=N: every instruction from the Nth on, with the core's registers, and every trap taken
    if let Ok(from) = std::env::var("M5EMU_TRACE") { m.add_observer(Box::new(esp_soc::observers::Trace { from: from.parse().unwrap_or(u64::MAX) })); }
    if o.ble {
        let path = o.elf.as_ref().ok_or("--ble needs --elf: the controller's entry points are found by name")?;
        let elf = esp_soc::elf::parse(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)?;
        m.bus.enable_ble(&elf)?;
    }
    // M5EMU_TRACE_FN=prefix,name$,...: print every call of these functions (needs --elf)
    if let Ok(patterns) = std::env::var("M5EMU_TRACE_FN") { for p in patterns.split(',').filter(|p| !p.is_empty()) { let n = m.trace_fns(p); m.host_log(format!("tracing {n} functions matching {p}")); } }
    m.bus.misc().log_unknown = o.log_periph;

    // flash: what was saved, then what was given
    if let Some(path) = &o.flash_file {
        match std::fs::read(path) {
            Ok(saved) => { let n = saved.len().min(m.bus.flash_image().len()); m.write_flash(0, &saved[..n])?; eprintln!("[emu] flash contents from {path}"); }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => eprintln!("[emu] {path} will be created with the flash contents"),
            Err(e) => return Err(format!("{path}: {e}")),
        }
    }
    for (n, (offset, path)) in o.images.iter().enumerate() {
        let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        id.add(&format!("image{n}"), format!("{} {}", offset.map_or("auto".to_string(), |o| format!("{o:#x}")), snapshot::digest(&data)));
        let at = write_image(&mut m, *offset, &data).map_err(|e| format!("{path}: {e}"))?;
        m.host_log(format!("{path}: {} bytes at {at:#x}", data.len()));
    }

    // what is in the slot and on the glass
    let board_command = |m: &mut Machine<C>, json: String| -> Result<(), String> {
        let cmd = esp_soc::json::parse_json(&json)?;
        m.bus.board_command(&cmd)
    };
    if !has_card { if o.no_sd || o.sd.is_some() { return Err(format!("{} has no card slot", device.id())); } }
    else if o.no_sd { board_command(&mut m, "{\"t\":\"sd\",\"action\":\"eject\"}".into())?; }
    else if let Some(path) = &o.sd { board_command(&mut m, format!("{{\"t\":\"sd\",\"action\":\"insert\",\"path\":\"{}\"}}", esp_soc::web::json_escape(path)))?; }
    if let Some(variant) = &o.lcd { board_command(&mut m, format!("{{\"t\":\"lcd\",\"variant\":\"{}\"}}", esp_soc::web::json_escape(variant)))?; }

    if let Some(path) = &o.pcap { world::capture::open(path).map_err(|e| format!("--pcap {path}: {e}"))?; }
    // the world: its seed and epoch, which the chip's RNG, the RTC and NTP take
    let (clock, boundary, journal) = world_setup(&o)?;
    m.host.input = journal;
    m.host_log(format!("world: seed {}, epoch {} ({} ms){}", clock.seed, clock.epoch_ms / 1000, clock.epoch_ms,
                       if o.replay.is_some() { ", replaying the host's network" } else if o.record.is_some() { ", recording the host's network" } else { "" }));
    m.set_world(&clock);
    if let Some(cmdline) = &o.debugger { m.attach_debugger(cmdline); }
    // a board without a clock chip says so; nothing to set then
    let _ = board_command(&mut m, format!("{{\"t\":\"rtc\",\"unix\":{}}}", clock.epoch_ms / 1000));
    if (o.record.is_some() || o.replay.is_some()) && (o.wifi.is_none() || !o.internet) { return Err("--record and --replay need the access point and its way to the host's network".into()); }
    let mut boundary = Some(boundary);

    // the networks the board's own parts reach (a cellular modem's operator): the world's clock,
    // and a NAT of their own to the host's network, live only: what goes through it is not
    // recorded, so a recording or replaying run keeps them closed
    {
        let net_log = esp_soc::DebugFlags::from_env().has("net");
        let open = o.internet && o.record.is_none() && o.replay.is_none();
        let mut parts = 0;
        m.bus.board().networks(&mut |n| {
            n.clock = clock.clone();
            n.log = net_log;
            if open { n.nat = Some(world::net::nat::Nat::new(net_log)); }
            parts += 1;
        });
        if parts > 0 { m.host_log(format!("{parts} part(s) on the board reach a network of their own{}", if open { ", with access to the host's network" } else { ", isolated" })); }
    }

    let mut wifi = None;
    if let Some(spec) = &o.wifi {
        let cfg = world::wifi::ApConfig::parse(spec)?;
        m.host_log(format!("WiFi access point \"{}\"{} on channel {}{}", cfg.ssid, cfg.psk.as_ref().map_or(" (open)".to_string(), |p| format!(", password \"{p}\"")), cfg.channel,
                  if o.internet { ", with access to the host's network" } else { ", isolated" }));
        let net_log = esp_soc::DebugFlags::from_env().has("net");
        let nat = o.internet.then(|| world::net::nat::Nat::with_boundary(net_log, boundary.take().unwrap_or_default()));
        wifi = Some((cfg, nat));
    }
    if o.mutations.contains(&esp_periph::audit::Mutation::WifiOff) { wifi = None; }
    // a co-processor on the board takes the radio when it has firmware
    match (m.bus.board_ref().coprocessor(), &o.coprocessor) {
        (Some(w), Some(path)) => {
            let fw = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            id.add("coprocessor", snapshot::digest(&fw));
            // its own MAC: a guess, the main chip's with the top bit of the last byte flipped
            let mut mac = o.mac;
            mac[5] ^= 0x80;
            let (cp, card) = coproc::build(&w, &fw, o.rom.as_deref(), mac, &clock, wifi.take(), !o.no_jit)?;
            C::attach_coprocessor(&mut m, cp, card, &w)?;
            let enable = if w.enable_pin == esp_soc::coproc::BOARD_ENABLE { "from the board".to_string() } else { format!("on GPIO {}", w.enable_pin) };
            m.host_log(format!("co-processor {} on SD slot {} (enable {enable}): {path}", w.soc, w.sdio_slot));
        }
        (Some(w), None) => m.host_log(format!("the board's {} co-processor has no firmware (--coprocessor FILE): nothing answers in its slot", w.soc)),
        (None, Some(_)) => return Err(format!("{} has no co-processor", device.id())),
        (None, None) => {}
    }
    if let Some((cfg, nat)) = wifi {
        // a chip whose radio is not modelled yet runs without one rather than not at all
        if let Err(e) = m.bus.attach_wifi(cfg, nat) { m.host_log(format!("no access point: {e}")); }
    }

    // without a run, map the application so that code in the flash windows can be disassembled
    if let (Some((addr, n)), Some(0.0)) = (o.disasm, o.seconds) {
        if !C::ROM_CODE.contains(&addr) { let _ = m.boot_app(0x1_0000); }
        print!("{}", m.disasm(addr, n));
        return Ok(());
    }
    // with a snapshot the script is loaded after it, over the script it holds
    if let (Some(path), None) = (&o.script, &loaded) { m.load_script(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?; }
    if o.web {
        let server = esp_soc::web::WebServer::start_on(&o.listen, o.port, o.web_dir.clone(), ASSETS).map_err(|e| format!("cannot listen on {}:{}: {e}", o.listen, o.port))?;
        eprintln!("[emu] web UI: http://{}:{}/", if o.listen == "0.0.0.0" { "localhost" } else { &o.listen }, server.port);
        server.allow_hosts(&o.allow_hosts);
        m.web = Some(server);
        m.web_restart = true;
    }
    let ports = m.open_ports();
    for (id, tcp) in &o.serial_ports {
        let Some((name, port)) = ports.iter().find(|(name, _)| id.as_ref().is_none_or(|id| id == name)) else {
            return Err(format!("--serial-port: {} has {}", device.id(), if ports.is_empty() { "no serial port on USB".to_string() } else { format!("the ports {}", ports.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ")) }));
        };
        let tcp = esp_soc::hostport::rfc2217::serve(*tcp, port.clone()).map_err(|e| format!("--serial-port: cannot listen on 127.0.0.1:{tcp}: {e}"))?;
        eprintln!("[emu] serial port {name}: rfc2217://127.0.0.1:{tcp}");
    }
    if let Some(web) = &m.web { web.set_ports(ports); }
    m.rt.enabled = !o.fast;

    m.boot_rom();
    // whether the machine only waits for firmware
    let mut waits = false;
    enter_as_found(&mut m, &o, &mut waits);
    // the options that shape the machine, and the world's seed and epoch
    for (k, v) in [("mac", o.mac.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")), ("wifi", o.wifi.clone().unwrap_or("none".into())),
                   ("internet", o.internet.to_string()), ("timing", if o.ideal_timing { "ideal" } else { "realistic" }.into()), ("ble", o.ble.to_string()),
                   ("lcd", o.lcd.clone().unwrap_or("-".into())), ("chip_rev", o.chip_rev.map_or("-".into(), |r| r.to_string())), ("sd", if o.no_sd { "none" } else { "default" }.into()),
                   ("seed", clock.seed.to_string()), ("epoch_ms", clock.epoch_ms.to_string())] { id.add(k, v); }
    if o.ble { id.add("elf", snapshot::digest(&std::fs::read(o.elf.as_deref().unwrap_or_default()).map_err(|e| format!("--elf: {e}"))?)); }
    if let Some((path, saved, state)) = loaded.take() {
        if let Some(why) = id.mismatch(&saved) { return Err(format!("{path} cannot be loaded into this machine: {why}")); }
        let mut loader = emu_snap::Snapper::loader(state);
        emu_snap::Snap::snap(&mut m, &mut loader);
        loader.finish().map_err(|e| format!("{path}: {e}"))?;
        m.host.powered = m.bus.board_ref().powered();
        m.host_log(format!("{path}: the machine as it was at {:.6} s", m.seconds()));
        if let Some(script) = &o.script {
            m.load_script(&std::fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?)?;
            if let Some((at, _)) = m.script.events.first() {
                if *at < m.bus.cycles() { return Err(format!("{script}: an action at {:.6} s is before the snapshot's time {:.6} s", *at as f64 / C::CPU_HZ as f64, m.seconds())); }
            }
        }
    }
    let mut saved_at = std::time::Instant::now();
    #[cfg(feature = "profile")]
    let profiler = o.profile_jit.then(profile::Profiler::start);
    #[cfg(not(feature = "profile"))]
    if o.profile_jit { return Err("--profile-jit needs a build with the `profile` feature".into()); }
    // branches: the trunk runs to each branch point and forks; a child carries on here as that branch
    #[cfg(unix)]
    if let (Some(source), Some(trunk_output)) = (o.branches.clone(), &capture) {
        match branch::trunk(&mut m, &source, o.branch_jobs, trunk_output, |m| drive(m, &o, &mut waits, u64::MAX, &mut saved_at))? {
            branch::Role::Trunk(failed) => {
                drop(capture.take());
                if failed > 0 { return Err(format!("{failed} branches failed")); }
                return Ok(());
            }
            branch::Role::Branch(spec) => {
                if let Some(path) = &spec.script { m.load_script(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?; }
                o.seconds = Some(spec.seconds);
                o.screenshot = spec.screenshot;
                o.coverage = spec.coverage;
            }
        }
    }
    let limit = o.seconds.map_or(u64::MAX, |s| (s * C::CPU_HZ as f64) as u64);
    if let Some(path) = &o.speaker_wav { m.set_speaker_wav(path).map_err(|e| format!("--speaker-wav {path}: {e}"))?; }
    if let Some((at, path)) = o.save_snapshot.clone() {
        // the run pauses at the first round boundary from that time on (a round is not cut
        // short, as `--seconds` would): the run that loads it goes on as this one would
        let at = at.or(o.seconds).ok_or("--save-snapshot FILE saves at the run's end: give --seconds, or SECONDS:FILE")?;
        if o.seconds.is_some_and(|s| at > s) { return Err(format!("--save-snapshot {at}: after the run's end (--seconds)")); }
        let at = (at * C::CPU_HZ as f64) as u64;
        if at < m.bus.cycles() { return Err(format!("--save-snapshot: {:.6} s is before the loaded snapshot's time", at as f64 / C::CPU_HZ as f64)); }
        m.pause_at = at;
        drive(&mut m, &o, &mut waits, u64::MAX, &mut saved_at)?;
        m.pause_at = u64::MAX;
        if m.bus.cycles() < at { return Err(format!("the run stopped at {:.6} s, before the snapshot's time", m.seconds())); }
        // M5EMU_SNAPSHOT_MAP: where each structure begins, beside the file (to find what differs
        // between two snapshots that should be equal)
        let traced = std::env::var_os("M5EMU_SNAPSHOT_MAP").is_some();
        let mut saver = if traced { emu_snap::Snapper::traced_saver() } else { emu_snap::Snapper::saver() };
        emu_snap::Snap::snap(&mut m, &mut saver);
        if traced {
            let map: String = saver.map().iter().map(|(at, name)| format!("{at} {name}\n")).collect();
            std::fs::write(format!("{path}.map"), map).map_err(|e| format!("{path}.map: {e}"))?;
        }
        let state = saver.finish().map_err(|e| format!("snapshot: {e}"))?;
        id.add("time", format!("{:.6}", m.seconds()));
        snapshot::write(&path, &id, &state)?;
        eprintln!("[emu] snapshot at {:.6} s: {path} ({:.1} MB, after {} console bytes)", m.seconds(), state.len() as f64 / 1e6,
                  esp_soc::machine::CONSOLE_BYTES.load(std::sync::atomic::Ordering::Relaxed));
    }
    drive(&mut m, &o, &mut waits, limit, &mut saved_at)?;

    #[cfg(feature = "profile")]
    if let Some(p) = profiler { eprint!("{}", p.report()); }
    m.drain_console();
    if let Some(path) = &o.flash_file { save_flash(&m, path); }
    if let Some(path) = &o.screenshot { m.write_tft_png(path, 1).map_err(|e| format!("{path}: {e}"))?; }
    if o.dump_regs { eprintln!("{}", m.dump_regs()); }
    if esp_soc::DebugFlags::from_env().has("irq") { eprint!("{}", m.irq_report()); }
    if let Some((addr, n)) = o.disasm { print!("{}", m.disasm(addr, n)); }
    // `M5EMU_DUMP=ADDR:LEN:FILE[,...]`: memory as the CPU sees it, into files, when the run ends
    if let Ok(spec) = std::env::var("M5EMU_DUMP") {
        for part in spec.split(',') {
            let f: Vec<&str> = part.splitn(3, ':').collect();
            let (Some(addr), Some(len), Some(file)) = (f.first().and_then(|a| parse_number(a)), f.get(1).and_then(|l| parse_number(l)), f.get(2)) else { return Err(format!("M5EMU_DUMP: {part}: expected ADDR:LEN:FILE")) };
            let bytes: Vec<u8> = (0..len).map(|i| emu_core::Bus::read8_unpriced(&mut m.bus, addr.wrapping_add(i)).unwrap_or(0)).collect();
            std::fs::write(file, bytes).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    m.flush_console();
    let speaker = m.finish_speaker();
    if let Some(path) = &o.pcap { world::capture::finish().map_err(|e| format!("--pcap {path}: {e}"))?; }
    let report = m.bus.report();
    eprintln!("[emu] {:.3} s emulated, {} instructions, {} resets", m.seconds(), m.insns(), m.reboots);
    if !o.no_jit && m.cores[0].jit_active() {
        let (blocks, flushes, code) = m.cores.iter().filter_map(|c| c.code_cache_stats()).fold((0, 0, 0), |(b, f, n), s| (b + s.2, f + s.1, n + s.3));
        eprintln!("[emu] jit: {blocks} blocks compiled, {} KiB of code, {flushes} flushes", code / 1024);
    }
    if !report.is_empty() { eprintln!("{report}"); }
    if let Some(line) = speaker { eprintln!("{line}"); }
    if let Some(path) = &o.coverage { write_coverage(path, device.id(), C::NAME, m.bus.board_ref().coverage()).map_err(|e| format!("{path}: {e}"))?; }
    // a headless run that stopped before its end (an unimplemented instruction, a fault, no
    // firmware to run) did not do what it was asked: whoever runs it must not take it for a pass
    if !o.web && limit != u64::MAX && m.bus.cycles() < limit && !m.script_ended() {
        return Err(format!("the run stopped at {:.3} s, before its end at {:.3} s ({})", m.seconds(), limit as f64 / C::CPU_HZ as f64,
                           m.host.log.last().and_then(|l| l.lines().next()).unwrap_or("no reason logged")));
    }
    Ok(())
}

/// The coverage of the run as JSON: the board parts it reached (by model type or panel name,
/// with how many transactions or frames) and, per SoC, the register blocks it accessed and
/// whether through their model, their register RAM fallback or both.
fn write_coverage(path: &str, device: &str, soc: &str, board: Vec<(String, u64)>) -> std::io::Result<()> {
    use esp_soc::web::json_escape as esc;
    let mut parts = std::collections::BTreeMap::new();
    for (part, n) in esp_periph::audit::parts().into_iter().chain(board) { *parts.entry(part).or_insert(0u64) += n; }
    let parts: Vec<String> = parts.iter().map(|(p, n)| format!("\"{}\": {n}", esc(p))).collect();
    let mut socs: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for (s, block, model, ram) in esp_periph::audit::blocks() {
        let how = match (model, ram) { (true, true) => "both", (true, false) => "model", _ => "ram" };
        socs.entry(s).or_default().push(format!("\"{}\": \"{how}\"", esc(&block)));
    }
    let socs: Vec<String> = socs.iter().map(|(s, b)| format!("\"{}\": {{{}}}", esc(s), b.join(", "))).collect();
    let pairs = |set: &std::collections::BTreeSet<(u8, u32)>| set.iter().map(|(p, s)| format!("[{p}, {s}]")).collect::<Vec<_>>().join(", ");
    let pins: Vec<String> = esp_periph::audit::pins().iter().map(|(pads, p)| format!("\"{pads}\": {{\"outputs\": [{}], \"inputs\": [{}], \"driven\": {{{}}}}}", pairs(&p.outputs), pairs(&p.inputs),
        p.driven.iter().map(|(p, l)| format!("\"{p}\": {l}")).collect::<Vec<_>>().join(", "))).collect();
    let i2c: Vec<String> = esp_periph::audit::i2c_calls().iter().map(|((pins, a), (ack, nack))| {
        let pins = pins.map_or("null".to_string(), |(a, b)| format!("[{a}, {b}]"));
        format!("[{pins}, {a}, {ack}, {nack}]")
    }).collect();
    std::fs::write(path, format!("{{\"device\": \"{}\", \"soc\": \"{}\", \"parts\": {{{}}}, \"blocks\": {{{}}}, \"pins\": {{{}}}, \"i2c\": [{}]}}\n",
                                 esc(device), esc(soc), parts.join(", "), socs.join(", "), pins.join(", "), i2c.join(", ")))
}

fn main() {
    crash::install();
    if let Err(e) = run() { eprintln!("m5emu: {e}"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::default_offset;

    fn image(bootloader: usize, table: usize) -> Vec<u8> {
        let mut d = vec![0xff; 0x40000];
        d[bootloader] = 0xe9;
        d[table..table + 2].copy_from_slice(&[0xaa, 0x50]);
        d[table + 32..table + 34].copy_from_slice(&[0xaa, 0x50]);
        d
    }

    #[test]
    fn a_merged_image_is_known_by_its_partition_table_where_the_build_put_it() {
        assert_eq!(default_offset::<esp32::Esp32>(&image(0x1000, 0x8000)), Ok(0));
        assert_eq!(default_offset::<esp32p4::P4X>(&image(0x2000, 0x10000)), Ok(0), "a P4 rev-3 build's table at 0x10000");
        let mut app = vec![0u8; 0x40000];
        app[0] = 0xe9;
        app[0x9000..0x9002].copy_from_slice(&[0xaa, 0x50]);
        assert_eq!(default_offset::<esp32s3::S3>(&app), Ok(0x1_0000), "two bytes that look like a table entry make no table");
    }
}
