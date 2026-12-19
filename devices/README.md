# Devices

One crate per vendor, one module per family of devices; revisions and variants of a family live
together. A device is not code of its own kind: it is a `board_kit::Board` assembled from shared
parts, described by data.

```
devices/m5stack/src/core2     Core2 v1.0, v1.1, v1.3              (ESP32)
devices/m5stack/src/basic     Basic, Gray, M5GO, Fire             (ESP32)
devices/m5stack/src/stickc    M5StickC, M5StickC Plus             (ESP32-PICO-D4)
devices/m5stack/src/cores3    CoreS3                              (ESP32-S3)
devices/espressif/src/esp32_s3_box_3   ESP32-S3-BOX-3             (ESP32-S3)
```

`docs/catalog.md` lists every device with its chips and firmware, and the boards, chips and SoCs
that are documented but not emulated yet; [docs/firmware.md](../docs/firmware.md) every firmware
image and what it was proven to do (`python3 scripts/catalog.py` regenerates both).

## What a family directory holds

```
src/<family>/
  mod.rs          the parts on pins and the wiring
  device.toml     the description: ids, names, SoC with flash and PSRAM, the looks
  firmware.toml   the official firmware for it
  README.md       links: product page, the files here, the chips it uses; its ## Correctness
                  section is written by scripts/catalog.py (proofs, coverage, tests, guesses)
```

- **`mod.rs`** — the chips from `crates/chips` put on buses (`I2cBus::new(sda, scl).chip(0x34,
  &pmic)`, `SpiBus::new(sclk, mosi, miso).panel(spec, cs, dc).card(cs, …)`), keys on pins, LED
  strips, the pin of a speaker, a camera sensor on the DVP port (`.with_camera(&sensor, pwdn,
  reset)`, its SCCB side on an I2C bus as well); and its `Wiring`, the one piece of logic that is
  the device's own: how the outputs of its power chip, of an IO expander and of the SoC's pins
  become the supply, reset and backlight of the parts (`Rails`), and which inputs the board
  drives. It ends with `devices()`, the entries for the emulator's list, and tests. No protocol or
  interface code.
- **`device.toml`** — read at build time (`include_str!`) by `Family::parse`. `[family]` names the
  vendor and the documentation, `[common]` is merged into every `[[device]]` (tables member by
  member, other values replaced). A device has `id`, `aliases`, `title`, `summary`, `chip`
  (`soc` = `esp32`, `esp32s3`, `esp32c3`, `esp32c5`, `esp32c6`, `esp32p4` or `esp32s31`, `package`, `module`, `flash_mb`, `psram_mb`, and `psram` = `quad` or `octal` where the part
  numbers do not tell the PSRAM's line mode, `flash` = `octal` for an octal flash the eFuses mark
  as such (an ESP32-S3-WROOM-2; it then needs the part's `flash_id`), `flash_id`, the flash chip's JEDEC ID where firmware
  picks its driver by it, `efuse_user_data`, the eFuse user-data block in hex where the board's
  maker programs a hardware revision into it; the S31 reads it),
  `parts` (the controls the page offers), `panels`, `expansion` (free GPIOs), `components` and
  `passive` (for the catalog) and `look`: body, `screen`, `pixels`, `touch`, `keys`, `lamps`, `ports`,
  `holes`, `label` — millimetres from the body's top left corner, rectangles as `[x, y, w, h]`. The
  schema is documented in `crates/board-kit/src/info.rs`; it is also the JSON of `/api/device`,
  and the page draws only from it.
- **`firmware.toml`** — `[[firmware]]` entries: `name`, `devices` (ids; all of the family when absent),
  `kind` (`factory`, `demo`, `uiflow1`, `uiflow2`, `micropython`, `xiaozhi`, `esphome`, …), `format`
  (`merged-bin`, `app-bin`, `elf`, or `zip` for a release archive with one such image inside),
  `offset`, `url`, `file` (the name to save it as), `sha256`, `notes`, and `parts` for a split
  image: the other images flashed with it, `{ offset, url, file, sha256 }` each; `members` for a
  zip archive of several images: `{ offset, file }` each, a file in the archive, which
  `fetch-firmware.sh` lays at its offset into one merged image beside it; optionally `size`
  (bytes of the download), `version` (where the name does not tell it), `chip` (the SoC the image
  runs on where it is not the device's, as for a `coprocessor` image, which needs it), `source`
  (the vendor page, or for a `build` what the build is pinned to; a build needs it), and
  `status` with `status_notes` (and `status_link`, a URL or a repository path, by default the
  family's README) for the devices no proof covers: `partial` (it stops short in the emulator:
  where and why), `firmware-bug` (it fails because of the firmware, as it would on the board) or
  `not-run` (why it is not run). Only images that
  can be downloaded belong here; source trees, web flashers and pages behind a login are links in
  the README. The exceptions are a co-processor image a board needs and its vendor does not
  publish, and one of ESP-IDF's examples where no published firmware exercises a model: an entry with `build` (a script of this repository and its arguments, which gets the
  output path last) and `file` instead of `url`, e.g. `scripts/esp-hosted/build.sh 1.4.7 esp32c6`
  for an ESP-Hosted slave; `fetch-firmware.sh` runs it when the file is missing. `sh scripts/fetch-firmware.sh <family>` downloads them into `firmware/`. An empty
  file says there is none.
- **proofs** — a `[[firmware.proof]]` after a `[[firmware]]` entry says that this firmware proves
  a device works, and how to see it; `python3 scripts/regress.py` runs them all (see
  [CONTRIBUTING](../CONTRIBUTING.md#regression-suite)). Every emulated device has at least one.
  Fields: `device` (needed when the firmware is for more than one), `name` (lower case, unique per
  device), `seconds` (emulated), and optionally `boot` (where the proof may leave the boot it
  shares with the firmware's other proofs on the device, in seconds; by default just before its
  first scripted input or its end), `script` (timed input as for `--script`: touch,
  `board` keys, `knob`, `serial`, `mic`, `micwav`, `adc`, …), `args` (more m5emu options, e.g.
  `["--lcd", "ILI9342E"]`), `coprocessor` (the `file` of another entry, passed as
  `--coprocessor`), `elf` (the application's ELF in the same directory, passed as `--elf`: its
  symbols, which `--ble` hooks the controller through), `console` (text the firmware must print:
  looked for in the guest's console only, m5emu's stdout, never in the emulator's log), `log`
  (text the emulator's log must have: what the world or a model observed, such as a peer's GATT
  discovery or the access point's rate statistics; the echo of the script does not count),
  `absent` (text neither may have), `screen` (`false` where there is no picture to check,
  without a display or before a panel shows anything: then `console` or `log` is what is
  checked), `blank` (`true` when the expected screen is one colour, which needs `console` or
  `log` lines besides), `tolerance` and `pixels` (how far the screen may stray from the golden:
  mean difference per channel, default 8, and share of pixels differing by more than 64, default
  0.08; a scrolling text moves a few), `notes`. The expected screen is
  `tests/golden/<device>/<name>.png`, the screenshot at the end of the run scaled down to 96
  pixels on its longer side; `scripts/regress.py --update <device>` writes it — look at it before
  committing it. A golden must tell a working screen from a dead one: unless the proof says
  `blank`, the screen may differ from the golden in at most half of the pixels in which the
  golden differs from its own dominant colour or from black, so that neither a screen of that
  colour nor a black one passes, and `catalog.py --check` refuses a golden that is itself blank.
  A proof fails, whatever it checks, when the run stops before its `seconds` (an unimplemented
  instruction, an exception, no firmware), when the emulator logs a fault (a co-processor that
  stopped, a panic), or when an input of its `script` comes before its `boot`.

A family directory with only `README.md` and `firmware.toml` documents a board m5emu does not
emulate yet: its parts (linked to the chip directories), looks and firmware, the starting point
for adding it. Making it a device adds `device.toml` and `mod.rs`.

## The firmware catalog

`python3 scripts/catalog.py` also writes [docs/firmware.md](../docs/firmware.md), every image of
every `firmware.toml` grouped by vendor, family and device and indexed by kind, and
[docs/firmware.json](../docs/firmware.json), the same for programs. The JSON's `schema` is 1; a
change that removes or renames a member raises it, members may be added without. It holds:

- `summary`: `images`, `devices`, `families` (emulated), `boards_documented`, `status` (images
  by status), `soc` and `kind` (`{ images, proven, partial, firmware-bug, not-run,
  not-emulated }` by SoC and by kind).
- `families[]`: `vendor` (directory), `vendor_name`, `family`, `title`, `dir`, `readme`,
  `emulated`, `devices[]` (`id`, `title`, `soc`) and `socs`.
- `firmware[]`, one per `[[firmware]]` entry: `id` (`<vendor>/<family>/<file>`, unique), `vendor`,
  `family`, `name`, `kind`, `version` (its `version`, else read from the name or the GitHub
  release tag; may be empty), `chips` (SoCs it runs on), `format`, `offset`, `file`, `url` or
  `build` and `source`, `origin` (e.g. `GitHub 78/xiaozhi-esp32 release v2.6.0`, `M5Burner`),
  `page` (a release or vendor page, or null), `sha256`, `size` (bytes, or null), `parts[]`,
  `members[]` (`offset`, `file`), `notes`; `status` (`proven` when a proof runs it, else its `status`, else `not-run`, or
  `not-emulated` for a board or variant that is not emulated), `status_notes`, `status_link`,
  `devices[]` (`id`, `status` on that device, `proofs` by name) and `proofs[]` (`device`, `name`,
  `role`: `main`, or `coprocessor` with the `firmware` it runs beside, `seconds`, `checks`,
  `console`, `log`, `absent`, `golden` (picture or null), `notes`). `checks` are read from the proof:
  `screen`, `touch`, `keys`, `serial`, `audio`, `wifi`, `wifi-setup`, `cellular`, `camera`, `ble`, `sensors`,
  `coprocessor`, `console` (explained at the top of docs/firmware.md).

## Adding a device

1. **A variant of a family that exists**: a `[[device]]` in its `device.toml` and a case in its
   `mod.rs` (see `Revision` in `core2`, `Model` in `basic`).
2. **A new family of a vendor that exists**: a directory `src/<family>/` with the four files (copy
   `cores3` or `stickc`), and `pub mod <family>;` plus a line in `devices()` of the vendor's `lib.rs`.
3. **A new vendor**: `cargo new --lib devices/<vendor>`, add it to `members` and
   `[workspace.dependencies]` of the top-level `Cargo.toml`, to `crates/m5emu/Cargo.toml` and to
   `crates/m5emu/src/devices.rs`.
4. Run the tests (`cargo test --profile fast -p <vendor>`: `board_kit::check_family` checks that
   `device.toml` and the code agree), regenerate the catalog, and run real firmware:
   `m5emu --device <id> --no-web --fast --seconds 10 --screenshot out.png firmware.bin`.
5. Write down the proof: a `[[firmware.proof]]` for the firmware that showed it works, its golden
   (`python3 scripts/regress.py --update <id>`), and run the suite.

Names are snake_case for modules and directories, kebab-case for device ids.

## Adding a chip

A chip goes into `crates/chips/src/<function>/<chip>/mod.rs` (`audio`, `power`, `motion`, `rtc`, `touch`,
`display`, `storage`, `led`, `io_expander`, `sensor`, `camera`; a new function is a new directory with a `mod.rs`).
The directory name is the lower-case part number, and it is what `components` in a
`device.toml` refers to. A chip model knows nothing about boards:

- bus access: `esp_periph::i2c::I2cDevice` for an I2C chip (`RegPtr` covers the usual register
  pointer); a display controller implements `chips::display::Display` and is chosen by a
  `PanelSpec` (its command set, interface, RAM and glass window): a MIPI DCS controller is only
  a spec for `chips::display::Panel`. A device puts it on an `SpiBus` (`.panel`, or
  `.panel_with_busy` for an e-paper; `NO_PIN` where there is no D/C line), or on an `I2cBus` and
  `Board::with_display` for an I2C OLED; a panel on the SoC's RGB interface gets its frames from
  the board. The look says how the glass is drawn (`screen_shape`, `screen_kind`, `palette`);
- the host-facing trait of its function, where there is one — `PowerChip`, `MotionSensor`,
  `Magnetometer`, `RealTimeClock`, `TouchPanel`, `EnvironmentSensor`, `LightSensor`, `CameraSensor`,
  `AudioChip` (the playback and capture `Path` its registers or pins make) — so that the generic board offers
  web controls for it with no further code (`with_pmic`, `with_imu`, `with_mag`, `with_rtc`,
  `with_touch`, `with_env`, `with_light`, and the matching `parts` in `device.toml`); an IO
  expander implements `IoExpander`, through which a device's wiring follows it;
  a part on an I2S data line implements `AudioIn` (it hears the page's microphone) or `AudioOut`
  (what it plays goes to the page's speaker) and goes on its pin with `with_audio_in` /
  `with_audio_out`; an `AudioChip` goes on its pin with `with_audio_chip_in` /
  `with_audio_chip_out`, which pass the page's sound through its `Path`; a microphone without
  registers with `with_microphone`. The wiring supplies them through `Rails::audio_in_power` /
  `audio_out_power`, which is also where an amplifier's enable pin goes. A board that wires a
  codec input to the speaker path (an echo reference, usually the ES7210's MIC3 from the DAC
  output) says so with `with_audio_reference(in_pin, out_pin, inputs)`, cited from its schematic,
  and its README's audio line says "wired in the model" (a test checks the two agree);
- variants that share a register map are one model with a variant parameter; the other variants'
  directories hold a `mod.rs` that re-exports it and picks the variant;
- unit tests against its datasheet; a doc comment that names the datasheet behaviour modelled and
  says which parts are guesses. A model that only answers what drivers need to start begins its
  documentation with "Stub". The directory may hold a `README.md` with links.

## The SoC side

What a device needs of the SoC is in `crates/soc/<chip>`. A peripheral the firmware uses that is
not modelled shows up with `--log-periph`. The run loop knows each SoC through `Chip` in
`crates/m5emu/src/chip.rs`.
