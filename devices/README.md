# Devices

Each directory here is a crate that describes one family of devices. A device is not code of
its own kind: it is a `board_kit::Board` assembled from shared parts.

```
devices/m5stack-core2    Core2 v1.0, v1.1, v1.3
devices/m5stack-core     Basic, Gray, M5GO, Fire
devices/m5stack-stickc   M5StickC, M5StickC Plus
```

What a device crate contains:

- **the parts and where they are wired** — chips from `crates/chips` put on buses
  (`I2cBus::new(sda, scl).chip(0x34, &pmic)`, `SpiBus::new(sclk, mosi, miso).panel(spec, cs, dc).card(cs, …)`),
  keys on pins, LED strips, the pin of a speaker;
- **its `Wiring`** — the one piece of logic that is the device's own: how the outputs of its power
  chip and of the SoC's pins become the supply, reset and backlight of the parts (`Rails`);
- **its `DeviceInfo`** — the ESP32 package with its flash and PSRAM, and what the device looks like
  in millimetres (body, screen, keys, lamps). The emulator sizes the SoC from the first; the web
  page draws the device and lays out its controls from the second. Neither has per-device code;
- **`pub fn devices() -> Vec<Device>`** — the entries for the emulator's list.

## Adding a device

1. If it is a variant of a family that exists, add a case there (see `Revision` in
   `m5stack-core2`, `Model` in `m5stack-core`). Otherwise `cargo new --lib devices/<name>`, add it
   to the workspace `members` and `[workspace.dependencies]` in the top-level `Cargo.toml`.
2. Chips it needs that `crates/chips` lacks go there, not into the device: a chip model knows
   nothing about boards. Implement `I2cDevice` for bus access and, where it applies, the
   host-facing trait (`PowerChip`, `MotionSensor`, `RealTimeClock`, `TouchPanel`) — the generic
   board then offers the web controls for it without further code. A display controller is a
   `PanelSpec` in `chips::panel`.
3. Write `board()`, `info()` and `devices()` (the smallest example is `m5stack-stickc`).
4. List the crate in `crates/m5emu/Cargo.toml` and in `crates/m5emu/src/devices.rs`.
5. Test it against real firmware: `m5emu --device <id> --no-web --fast --seconds 10 --screenshot out.png firmware.bin`.

What the SoC side may still need for a new device is in `crates/esp32` (a peripheral the
firmware uses that is not modelled shows up with `--log-periph`).
