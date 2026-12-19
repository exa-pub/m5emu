# Devices

One crate per vendor, one module per family of devices; revisions and variants of a family live
together. A device is not code of its own kind: it is a `board_kit::Board` assembled from shared
parts, described by data. [docs/catalog.md](../docs/catalog.md) lists every device and its chips.

## A family directory

```
src/<family>/
  mod.rs          the parts on pins and the wiring
  device.toml     the description: ids, SoC with flash and PSRAM, the looks
  firmware.toml   the official firmware for it, and the proofs
  README.md       what the board is and where it is documented
```

- **mod.rs** puts chips from `crates/chips` on buses (`I2cBus::new(sda, scl).chip(0x34, &pmic)`,
  `SpiBus::new(sclk, mosi, miso).panel(spec, cs, dc)`), keys on pins, LED strips, a camera on
  the DVP port. Its `Wiring` is the one piece of logic that is the device's own: how the outputs
  of its power chip, its IO expanders and the SoC's pins become the supply, reset and backlight
  of the parts (`Rails`). It ends with `devices()` and tests. No protocol or interface code.
- **device.toml** is compiled in and is also the JSON of `/api/device`, from which the page draws
  the device. `[common]` is merged into every `[[device]]`. The schema is documented in
  `crates/board-kit/src/info.rs`.
- **README.md** links the board's documentation and sources, lists its parts linked to their
  chip and SoC directories (the catalog reads those links), the guesses of its wiring under
  *Known discrepancies*, and `## Correctness`, which `scripts/catalog.py` writes. It says "wired
  in the model" exactly when the board wires an echo reference (a test checks it).

A directory with only `README.md` and `firmware.toml` documents a board that is not emulated
yet; its summary lines (`- Display:`, `- Audio:`, `- Camera:`) go into the catalog.

## firmware.toml

`[[firmware]]` entries, one per downloadable image; an empty file says there is none.

- `name`, `kind` (`factory`, `demo`, `uiflow1`, `uiflow2`, `micropython`, `xiaozhi`, ...),
  `format` (`merged-bin`, `app-bin`, `elf`, or `zip` for an archive with one such image),
  `devices` (ids; all of the family when absent), `url`, `file` (the name to save it as),
  `sha256`, `offset`, `notes`.
- `parts`: the other images of a split image, `{ offset, url, file, sha256 }` each; `members`:
  the images in a zip archive, `{ offset, file }` each, laid into one merged image.
- Optional: `size`, `version` (where the name does not tell it), `chip` (the SoC it runs on, for
  a `coprocessor` image), `source` (the vendor page, or what a build is pinned to).
- `build` instead of `url`: a script of this repository that builds an image no vendor
  publishes.
- `status` with `status_notes` (and `status_link`) for devices no proof covers: `partial`,
  `firmware-bug` or `not-run`.

## Proofs

A `[[firmware.proof]]` after a firmware entry says that this firmware proves a device works and
how to see it. Every emulated device has one; `scripts/regress.py` runs them and its `--help`
describes the verdict.

- `name` (lower case, unique per device), `seconds` (emulated), `device` (when the firmware is
  for more than one).
- `script`: timed input as for `m5emu --script`; `boot`: where the proof may leave the boot it
  shares with the firmware's other proofs (default: just before its first input or its end).
- `args` (more m5emu options), `coprocessor` (the `file` of another entry), `elf` (the
  application's ELF, for `--elf`).
- `console`: text the firmware must print (the guest's console only); `log`: text the emulator's
  log must have (what the world or a model observed); `absent`: text neither may have.
- `screen = false` where there is no picture to check; `blank = true` when the expected screen
  is one colour (needs console or log lines); `tolerance` (mean difference per channel, default
  8) and `pixels` (share of pixels differing by more than 64, default 0.08).
- The expected screen is `tests/golden/<device>/<name>.png`, 96 pixels on its longer side;
  `scripts/regress.py --update <device>/<name>` writes it. Look at it before committing it.

## Adding a device

1. A variant of a family: a `[[device]]` in its `device.toml` and a case in its `mod.rs` (see
   `Revision` in `core2`, `Model` in `basic`).
2. A new family: a directory with the four files (copy `cores3` or `stickc`), and `pub mod` plus
   a line in `devices()` of the vendor's `lib.rs`.
3. A new vendor: `cargo new --lib devices/<vendor>`, added to the workspace's `members` and
   `[workspace.dependencies]`, to `crates/m5emu/Cargo.toml` and to `crates/m5emu/src/devices.rs`.
4. Run its tests (`board_kit::check_family` checks that `device.toml` and the code agree), run
   real firmware, write the proof and its golden, and regenerate the catalog.

Modules and directories are snake_case, device ids kebab-case.

## Adding a chip

See [crates/chips](../crates/chips/README.md#adding-a-chip).

A peripheral of the SoC that firmware uses and nothing models shows up with `--log-periph`.
