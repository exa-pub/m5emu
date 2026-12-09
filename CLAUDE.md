# m5emu

An emulator of ESP32 boards (M5Stack Core2, Basic, Fire, StickC and others) written in Rust. It
runs unmodified firmware on the real mask ROM and is controlled from a web page. Users run it
with Docker.

## Layout

```
crates/
  esp32/        the classic ESP32 SoC: memory map and peripherals at register level
  chips/        chips found on boards: power, motion, clock, touch, displays, SD card, LEDs
  board-kit/    what every device is assembled from, and the protocol the page speaks
  m5emu/        the executable: command line, run loop, list of devices
devices/        one crate per device family; revisions of a family live together
web/            the page, embedded into the binary
api/            OpenAPI description of the HTTP API
third_party/    the one upstream crate we had to modify, with its diff
docs/           hardware notes
scripts/        fetching the mask ROM
```

## Rules

- The SoC crate models hardware only. It knows nothing about boards or the chips on them.
- A chip model never knows which board it is on. A new chip goes into the chips crate and
  implements the host-facing trait for its kind (power, motion, clock, touch), so that the
  generic board offers web controls for it with no further code.
- A device is parts on pins, its wiring (how power, reset and backlight reach the parts) and its
  description (chip configuration and looks). It contains no protocol or interface code. The
  guide in the devices directory shows how to add one.
- The board kit and the page are device-neutral: the page draws whatever a device's description
  says. Never add per-device code to either.
- The emulator core comes from the esp32sim project as pinned git dependencies. Do not copy its
  code here; wrap or extend it in the SoC crate. Keep changes to the modified crate in
  third_party minimal and regenerate its patch file after every edit.

## Working here

- Build with `cargo build --release -p m5emu` and test with `cargo test --release --workspace`.
  The mask ROM comes from `sh scripts/fetch-rom.sh rom`.
- A model is done when real firmware runs on it, not when its unit tests pass:
  `m5emu --device <id> --no-web --fast --seconds 10 --screenshot out.png firmware.bin`.
- Model what the hardware does and never special-case a firmware. When behaviour is a guess, say
  so in a comment and in the README's list of known discrepancies.
- Everything in the repository is in English.
- Commit subjects follow Conventional Commits, because CI derives the release version from them.
- A change to the HTTP API or to the state it reports goes into the OpenAPI file as well.
- The README is short and for users. Maintenance notes belong in CONTRIBUTING.
