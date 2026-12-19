# m5emu

An emulator of ESP32-family boards (M5Stack, Espressif, Waveshare, LILYGO and many others)
written in Rust, for the ESP32, ESP32-S3, C3, C5, C6, P4 and S31. It runs unmodified firmware on
the real mask ROM and is controlled from a web page. Users run it with Docker.

## Layout

```
crates/
  core/         what every SoC is built on: emu-core (bus, clocks), emu-snap (snapshots),
                xtensa-lx7 and riscv-rv32 (the CPUs and their JITs), esp-periph (peripheral IP
                Espressif chips share), esp-soc (the machine around a chip: scheduler, board
                interface, web server and protocol)
  soc/          one crate per SoC: esp32, esp32s3, esp32c3, esp32c5, esp32c6, esp32p4, esp32s31
                (memory map, peripherals)
  world/        what is around a device: access points and the network behind them, BLE peers,
                the radio medium, the surroundings sensors measure (docs/world.md)
  chips/        chips found on boards, src/<function>/<chip>/: power, motion, rtc, touch,
                display, storage, led, io_expander, ...
  board-kit/    what every device is assembled from, its description (device.toml schema),
                and the protocol the page speaks
  m5emu/        the executable: command line, the run loop generic over the SoC (chip.rs),
                list of devices
devices/        one crate per vendor, one module per family: src/<family>/ holds mod.rs,
                device.toml, firmware.toml and README.md
web/            the page, embedded into the binary
api/            OpenAPI description of the HTTP API
docs/           hardware and design notes, the generated catalogs
scripts/        fetching mask ROMs and firmware, generating the catalog, the regression suite
tests/          the regression suite's golden pictures and recorded speech
```

## Rules

- The SoC crate models hardware only. It knows nothing about boards or the chips on them.
- A chip model never knows which board it is on. A new chip goes into the chips crate and
  implements the host-facing trait for its kind (power, motion, clock, touch), so that the
  generic board offers web controls for it with no further code.
- A device is parts on pins and its wiring (how power, reset and backlight reach the parts) in
  Rust, and its description (SoC, flash, PSRAM, looks) as data in `device.toml`. It contains no
  protocol or interface code. The guide in the devices directory shows how to add a device and
  a chip.
- Buses, pins and the board kit work the same on every SoC; what differs per SoC is in its
  crate and in `crates/m5emu/src/chip.rs`, never in a device.
- The board kit and the page are device-neutral: the page draws whatever a device's description
  says. Never add per-device code to either.
- The core and the ESP32-S3, C3 and C6 crates began as esp32sim (MIT). They are ours to change
  like any other code; keep their `LICENSE` files and the note in THIRD_PARTY.md.

## Working here

- Build with `cargo build --release -p m5emu` and test with `cargo test --release --workspace`;
  while iterating use `--profile fast` (binary in `target/fast/`). The mask ROMs come from
  `sh scripts/fetch-rom.sh rom`, official firmware from `sh scripts/fetch-firmware.sh <device>`.
- After changing a device.toml, firmware.toml or chip directory, regenerate the catalog:
  `python3 scripts/catalog.py`.
- A model is done when real firmware runs on it, not when its unit tests pass:
  `m5emu --device <id> --no-web --fast --seconds 10 --screenshot out.png firmware.bin`.
- Model what the hardware does and never special-case a firmware. When behaviour is a guess, say
  so in a comment and in the README's list of known discrepancies.
- Everything in the repository is in English.
- Commit subjects follow Conventional Commits, because CI derives the release version from them.
- A change to the HTTP API or to the state it reports goes into the OpenAPI file as well.
- The README is short and for users. Maintenance notes belong in CONTRIBUTING.
