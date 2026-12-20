# Moving a family's wiring from Rust to data

How a family whose `mod.rs` builds its boards becomes data (the schema: [wiring.md](wiring.md)).
The pilots show the patterns: `m5stack/core2` (two power chips by revision, a current monitor fed
from the power chip), `diy/bread_compact_esp32` (variants, SoC-pin backlight and reset),
`lckfb/szpi_esp32_s3` (an expander's pins as a select, an amplifier's enable and a camera's
PWDN), `m5stack/atoms3r_cam_m12_echo_base` (a camera on a SoC pin, two camera models).

1. Read `mod.rs` whole: `board()`/`build()`, the `Wiring` impl, the doc comment, the tests.
2. Write `[common.wiring]` (and `[device.wiring]` for what differs) in `device.toml`:
   - every `I2cBus::new`, `SpiBus::new` and I2S data pin becomes a `bus`; take the I2S clocks
     from the doc comment's GPIO table;
   - every `.chip(addr, &x)`, `.panel(spec, cs, dc)`, `.card(cs, ..)` and `with_*` call becomes
     a `part`, in the same order on each bus; a display's spec is the device's first `panels`
     entry unless it says `panel` or `glass`;
   - each member of the `Rails` the wiring returns becomes a line on its part (`supply`,
     `reset`, `backlight`, `enable`, `pwdn`) or an entry of `outputs`; each `inputs` level an
     `input`; `load_ma` a `load` (keep its order of terms: the sum must stay the same);
   - `with_uart` is a part on a `uart` bus (`with_uart_line` its `uart_lines`, `uart_power` its
     `supply`), `with_usb` a part without a bus, `.device(..)` an SPI slave, `with_display` of a
     `Panel` a part on a `dsi` or `rgb` bus, `SpiBus::i80` an `i80` bus, `with_hub75` a part on
     a `hub75` bus, `with_led_chip` a part's `leds` and `strip`, `with_coprocessor` the
     `coprocessor` table (`coprocessor_enable` its `enable` line), `Gt911At` at each address a
     GT911's `addresses`, `attach_aux` a part `behind` another, `with_speaker` the `speaker`
     pin, `with_display_turns` the display's `turns`, an SPI bus on `EXT_PIN + n` lines
     (`ext_lines`) the bus's `lines`, `with_expander_lines` the `expander_line` table, a touch
     panel's `int_driven` from an expander its `int_from`, `chip_powered` a part's
     `bus_power`;
   - comments of the Rust with sources go next to the data; a guess gets `guess = "why"`.
3. Translate a condition exactly: `x == Some(false)` is `active = "low"` with no pull;
   `x != Some(false)` is `pull = "up"`; `ldo_on` is the rail with no `min_mv`; `p.powered &&`
   is `all = ["pmic.on", ...]`; `1.0 - lines.average(p, 1.0)` is `active = "low", pull = "up"`.
4. A power chip without `PowerChip::out`, or a chip missing from `board_kit::data::registry`:
   add it there (one line, names from the datasheet). Logic data cannot say (a flip-flop, a
   keyboard matrix, a protocol) stays in Rust as a hook.
5. Delete `mod.rs` (or keep only hooks), list the family in the vendor's `lib.rs` with
   `board_kit::data_family!("<dir>")`, move a constant other families use into them.
6. Behavioural tests that check what firmware sees go to `devices/<vendor>/tests/<family>.rs`;
   tests that re-check the wiring go: the generic tests in `crates/m5emu/src/devices.rs` cover
   them for every data-built device.
7. Point the README at `device.toml` instead of `mod.rs`, leave an empty `## Wiring` heading
   before `## Correctness`, run `python3 scripts/catalog.py`, and drop the GPIO table from the
   README if it had one by hand.
8. Check with a binary built once (`cargo build --profile fast -p m5emu -j 3`; again only when
   Rust changes: registration lines, hooks, the registry): `python3 scripts/wiring_probe.py
   <family>`. It compares each board's fingerprint (`m5emu --probe`: its parts, and what it
   shows over a seeded random run of pin levels, PWM, I2C register writes and keys) with the
   baseline the Rust gave, in `ai.tmp/wiring-probe/baseline` of the main checkout, and prints
   the first step and field that differ. The binary reads `device.toml` from disk
   (`M5EMU_DEVICES_DIR`), and builds a family still in Rust from its `wiring` there: write the
   data, probe until it passes, then delete the Rust (steps 5 to 7) and probe once more. Then
   `cargo test --profile fast -p m5emu -p <vendor>`, `python3 scripts/catalog.py --check` and
   `python3 scripts/doclint.py`. The firmware proofs (`scripts/regress.py`) run once per batch,
   by the coordinator, not per family.

## Working in parallel

Families of one vendor share its `lib.rs`, and new chips share the registry and the power
chips' `out`: split work by vendor, and add registry entries and `PowerChip::out` in a commit of
their own before the families that need them, or in one batch that owns those files.
