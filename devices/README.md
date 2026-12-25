# Devices

One crate per vendor, one module per family of devices; revisions and variants of a family live
together. A device is not code of its own kind: it is a `board_kit::Board` assembled from shared
parts, described by data. [docs/catalog.md](../docs/catalog.md) lists every device and its chips.

## A family directory

```
src/<family>/
  device.toml     the description: ids, SoC with flash and PSRAM, the looks, the wiring
  firmware.toml   the official firmware for it, and the proofs
  README.md       what the board is and where it is documented
  mod.rs          only for a family still built by code, or for its hooks
```

- **device.toml** is compiled in. Its `wiring` puts chips on buses and pins and says how the
  outputs of power chips, IO expanders and SoC pins become the supply, reset and backlight of
  the parts ([docs/wiring.md](../docs/wiring.md)); the rest is the JSON of `/api/device`, from
  which the page draws the device (schema in `crates/board-kit/src/info.rs`). `[common]` is
  merged into every `[[device]]`. No protocol or interface code.
  `usb` lists the USB ports.
- **mod.rs** of a family not yet moved to data builds its boards in Rust: chips on buses
  (`I2cBus`, `SpiBus`), a hand-written `Wiring`, `devices()` and tests.
  [docs/wiring-recipe.md](../docs/wiring-recipe.md) moves it to data.
- **README.md** links the board's documentation and sources, lists its parts linked to their
  chip and SoC directories (the catalog reads those links), the guesses of its wiring under
  *Known discrepancies*, and `## Wiring` (the GPIO map, from the data) and `## Correctness`,
  which `scripts/catalog.py` writes. It says "wired
  in the model" exactly when the board wires an echo reference (a test checks it).

A directory with only `README.md` and `firmware.toml` documents a board that is not emulated
yet; its summary lines (`- Display:`, `- Audio:`, `- Camera:`) go into the catalog.

## firmware.toml

`[[firmware]]` entries, one per downloadable image; an empty file says there is none.

- `name`, `kind` (`factory`, `demo`, `uiflow1`, `uiflow2`, `micropython`, `xiaozhi`, ...),
  `format` (`merged-bin`, `app-bin`, `elf`, or `zip` for an archive with one such image),
  `devices` (ids; all of the family when absent), `url` (on GitHub at a commit or
  release), `file` (the name to save it as), `sha256`, `offset`, `notes`.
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
- `qr`: the text of a QR code on the screen, which reads only from a picture that is whole, upright
  and in true colours (`scripts/qr.py`).
- `screen = false` where there is no picture to check; `blank = true` when the expected screen
  is one colour (needs console or log lines); `tolerance` (mean difference per channel, default
  8) and `pixels` (share of pixels differing by more than 64, default 0.08); `scroll = true` for a
  screen with a line that scrolls, which may show the golden's phase later than at the end.
- The expected screen is `tests/golden/<device>/<name>.png`, 96 pixels on its longer side;
  `scripts/regress.py --update <device>/<name>` writes it. Look at it before committing it.

## Adding a device

1. A variant of a family: a `[[device]]` in its `device.toml` with what differs in its `wiring`
   (see the revisions of `m5stack/core2`).
2. A new family: a directory with the three files (copy `m5stack/core2` or
   `lckfb/szpi_esp32_s3`), and `board_kit::data_family!("<dir>")` in `devices()` of the vendor's
   `lib.rs`. A chip the data names must be in `board_kit::data::registry`.
3. A new vendor: `cargo new --lib devices/<vendor>`, added to the workspace's `members` and
   `[workspace.dependencies]`, to `crates/m5emu/Cargo.toml` and to `crates/m5emu/src/devices.rs`.
4. Run the tests (`crates/m5emu/src/devices.rs` builds every device and checks its wiring), look
   at `m5emu --wiring <id>`, run real firmware, write the proof and its golden, and regenerate
   the catalog.

Modules and directories are snake_case, device ids kebab-case.

## Adding a chip

See [crates/chips](../crates/chips/README.md#adding-a-chip).

A peripheral of the SoC that firmware uses and nothing models shows up with `--log-periph`.
