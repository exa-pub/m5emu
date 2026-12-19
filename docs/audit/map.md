# Audit map: modules, boundaries, state

Phase 1 of the project audit (2026-12-19, branch `dev/multi-soc` at `c56f1c93`). This file maps
the components, what each promises and relies on, and who owns which state; how each is known
to work is in [evidence.md](evidence.md), what could break in [risks.md](risks.md), how to
check it in [plan.md](plan.md); what phase 2 found and fixed, the status of every risk and how to
rerun each check in [summary.md](summary.md). Sizes are lines of Rust (tests included) unless noted.

## The whole

```
firmware.bin ─► m5emu (CLI, run loop per SoC: chip.rs) ─► esp_soc::Machine<S> ─► S::Bus (SoC crate)
                    │                                         │ cores: xtensa-lx7 / riscv-rv32 (+JIT)
                    ├─ board-kit::Board ◄── devices/<vendor> ─┤ peripherals: esp-periph + SoC crate
                    │      parts: crates/chips                │ lazy device time: esp_soc::devtime
                    ├─ world (Air: WiFi, BLE, BR/EDR, net, ambient)
                    └─ web server + page (esp_soc::web, web/), HTTP API (api/openapi.yaml)
```

Time: every component counts emulated time from the bus's cycle count (`Bus::cycles`, u64). The
cores count CPU cycles at the clock the firmware selects; the bus turns them into time; the world
works in emulated µs (u64) derived from it; the scheduler turns time to the next event back into
cycles (`esp_soc::cpu_clock`). Host time reaches the guest only at named boundaries (the
epoch, the NAT, the page's input; [world.md](../world.md#determinism-and-the-real-network-boundary)).

## Core (`crates/core`, ~44k lines)

| Component | Size | Contract | State, time base |
| --- | --- | --- | --- |
| `emu-core` bus, clock, core traits | 1.9k | `Bus` (loads, stores, `Fault`s, `cycles`, `fast_mem`, `page_versions`), `Core` (`run` with a budget) | the SoC bus owns memory; cycles u64 |
| `emu-core::pagemap` | 161 | a software TLB and a u32 write version per 256-byte page of every backing buffer: CPU stores `bump`, DMA and loaders `written`, MMU changes `remapped`, buffers `resize`. A block cache trusts compiled code while the versions of its pages hold | owned by the RISC-V buses; versions wrap (`wrapping_add`) |
| `emu-core::jit_x64`, `jit_a64`, `blocks` | 1.1k | x86-64 encoder (checked against GNU `as`), executable `CodeCache` (RWX, `sync_core` after writes), inline TLB probe, `bump_version`, block table with exit codes END/LEFT/TRAP/CUT/TRAP_PRE and the cycle contract between block cache and generated code ([jit.md](../jit.md)) | code cache per core, flushed when full |
| `xtensa-lx7` | 6.7k | LX6/LX7 decoder, interpreter (`exec_insn`), windows, loops, exceptions, FPU, MAC16, S3 PIE (tables generated from Espressif LLVM); block cache (`block.rs`); JIT backends: x86-64 (`jit/x64.rs`), AArch64 (`jit/mod.rs`) (the unbuilt WASM backend was removed in WP5). A dispatch of linked blocks retires exactly what single-block dispatches would | `Cpu` registers, CCOUNT/CCOMPARE (u32, wrap by design), instruction counts u64 |
| `riscv-rv32` | 5.5k | RV32IMAFC + Zicsr + Espressif extensions and PIE v2/v3 decoder and interpreter; block cache; x86-64 JIT with inline TLB probe and version bumps | `Cpu`, `csr_other: HashMap` (snapshotted sorted), mcycle u64 |
| `esp-soc::devtime` | 73 | lazy device time: a bus collects round cycles and delivers them only at a deadline, before a register access, or after a touch. Requires every device's time to be additive and every deadline to be early, never late | `pending`, `budget`; `M5EMU_EAGER_DEVICES` turns it off |
| `esp-soc::cpu_clock` | 70 | cycles to time and back at the CPU clock | |
| `emu-snap`, `emu-snap-derive` | 0.8k | one `snap` saves and loads; every field unless `#[snap(skip)]`; maps in sorted key order; the build is the same, the state is overwritten in place ([snapshots.md](../snapshots.md)) | 25 skipped fields (machine host state, caches, host handles) |
| `esp-periph` | 8.5k | peripheral IP Espressif chips share: `mmio` (the `device_set!` dispatch by 4 KiB block, an unmodelled block falls back to a `RegRam` that reads back what was written), `regram`, `intmtx`, `timg`, `systimer`, `gpio`, `i2c`, `gpspi`, `spi_mem`, `i2s` pacing, `gdma` (register state; each bus walks descriptors), `sdmmc` (IDMAC), `sdio_slave`, `dwc2` (+host), `usb_serial_jtag`, `usb` control pipe, `rmt`, `ledc`, `mcpwm`, `sar_adc`, `rtc_cntl`, `efuse`, `sha`/`aes`/`rsa`/`crypto`, `rng`, `uart` | each device keeps its registers; time arrives as cycles through `tick`/`device_set!`, deadlines from `next_deadline` |
| `esp-soc` machine | 10.5k | `Machine<S>`: the round-based scheduler of the cores (quanta, idle skipping, virtual quanta, round batching, all claimed bit-exact), `pause_at` for branches and snapshots, scripts, the board interface (`board.rs`), the co-processor link (`coproc.rs`: catches up to the main chip's time in at most 1000 yields), console, ELF symbols and probes, observers, the USB host (`usb_host`, UVC), the BLE host side (`ble/`: VHCI hooks, LC, a peer), the web server and protocol (`web.rs`, `machine/web.rs`) | `Machine` owns cores, bus, host state; one `Mutex<Shared>` between the web threads and the run loop, drained at round boundaries |

## SoCs (`crates/soc`, ~34k lines)

Each crate is a memory map (`bus.rs`), its peripherals (`periph.rs` and modules), the MMU and
cache model, the WiFi MAC adapter against the world's `Air`, the Bluetooth core where there is
one, and an `impl` of `esp_soc::Soc`. Unmodelled registers: the ESP32 reads 0 (writes kept),
every other SoC reads back what was written; an address outside every window faults, except the
S3's reserved peripheral gaps (read 0, a documented guess).

| SoC | Size, tests | Cores, timing | Notable own models |
| --- | --- | --- | --- |
| `esp32` | 6.4k, 60 | 2 × LX6, ESP32 cache model | DPORT matrix, own TIMG (64-bit) and FRC, I2S with PDM and the legacy lldesc DMA, SPI, RMT, LEDC, crypto, WiFi MAC (`periph.rs`), BT/BLE core (`btdm/`, 1.7k: BLE and BR/EDR read off the ROM's link layers) |
| `esp32s3` | 10.2k, 197 | 2 × LX7 + PIE, S3 cache model with ICache, approximate timing | GDMA walker with owner checks and a step budget (`bus/dma.rs`), LCD_CAM, I2C, USB OTG and Serial/JTAG, WiFi MAC and PM timers, BLE core |
| `esp32c3` | 3.1k, 41 | RV32IMC | WiFi MAC, BLE core, GDMA walker, I2S |
| `esp32c6` | 5.8k, 57 | RV32IMAC, LP core not run | WiFi 6 MAC, BLE baseband (`ble_bb.rs`, reverse-engineered), 802.15.4 radio, modem LP timer |
| `esp32c5` | 2.0k, 3 | RV32 + CLIC | CLIC (reused by P4, S31), AHB/AXI DMA (reused by P4, S31), WiFi 6 5 GHz MAC; BLE from the C6 crate |
| `esp32p4` | 2.9k, 16 | 2 × RV32 + PIE v2, CLIC | DSI, CSI, PPA, 2D-DMA, SDMMC, the co-processor slice (100 µs) |
| `esp32s31` | 1.9k, 3 | 2 × RV32 + PIE v3, 320 MHz | LCD, WiFi (the C5's MAC with S31 offsets), AHB DMA |

Shared IP by kind (file per SoC, where the duplication is):

| Kind | Where |
| --- | --- |
| Interrupt matrix / CLIC | `esp-periph/intmtx.rs` (C3, C6); C5 `Clic` (C5, P4, S31); ESP32 DPORT; S3 `IntMatrix` |
| Timers | `esp-periph/timg.rs` (54-bit, S3, C-series, P4, S31) vs `esp32/timg.rs` (64-bit): alarm semantics differ; `systimer.rs` (52-bit); `esp32/frc.rs`; RTC/LP timers per SoC; C6 `modem_lp_timer.rs` |
| GPIO / IO MUX | `esp-periph/gpio.rs` + per-SoC wrappers; IO MUX is register RAM everywhere |
| I2C | `esp-periph/i2c.rs`, `esp32/i2c.rs`, `esp32s3/i2c.rs` |
| SPI, flash, PSRAM, MMU, cache | `gpspi.rs`, `spi_mem.rs`, `esp32/spi.rs`; MMUs hand-coded in each `bus.rs`; caches are timing models only (memory always coherent) |
| I2S / TDM | `esp-periph/i2s.rs` (pacing), `esp32/i2s.rs`; the DMA pump copied in C3, C5, C6, P4, S31 `i2s.rs` and S3 `bus/dma.rs` |
| LCD_CAM, RGB, DSI | S3 `LcdCam`, P4 `dsi.rs`/`csi.rs`/`ppa.rs`, S31 `lcd.rs` |
| DMA | GDMA walkers per bus (S3 hardened, RISC-V ones without owner checks), C5 AHB/AXI (+P4, S31), P4 2D-DMA, ESP32 lldesc, SDMMC IDMAC, SDIO slave |
| SDMMC / SDIO | `esp-periph/sdmmc.rs`, `sdio_slave.rs` (the co-processor's side) |
| USB | `dwc2.rs` (device), `dwc2/host.rs`, `usb_serial_jtag.rs`, `usb.rs` |
| RMT, LEDC, MCPWM, ADC | `rmt.rs`, `rmt_compact.rs`, `esp32/rmt.rs`; `ledc.rs`, `esp32/ledc.rs`; `mcpwm.rs`; `sar_adc.rs`, `analog.rs` |
| RTC / LP, eFuse | `rtc_cntl.rs` + LP blocks per SoC (largely register RAM); `efuse.rs` + per-SoC wrappers |
| Crypto | `sha.rs`, `aes.rs`, `rsa.rs`, `crypto.rs` (HMAC, DS on the newer chips), `esp32/crypto.rs` |
| WiFi MAC adapters | `esp32/periph.rs`, S3 `periph.rs`, `c3/c5/c6/s31 wifi.rs`, against `world::Air` |
| Bluetooth cores | `esp32/btdm`, S3 `ble.rs`, C3 `ble*.rs`, C6 `ble.rs`/`ble_bb.rs`/`ble_sec.rs` (C5, S31) |

Crate coupling: `esp32p4` and `esp32s31` depend on `esp32c5` and `esp32c6`, and `esp32c5` on
`esp32c6`, for IP that belongs in `esp-periph`.

## The world (`crates/world`, 12k lines)

Knows no SoC or board, but depends on `esp-periph` for WPA crypto. Seams: `Air` (WiFi:
`next_event_us`, `rx_due`/`rx_result`, `station_tx`, `tuned`, `advance_to`), `BleAir`,
`BtAir`. Time: emulated µs (u64) from the bus; network polled every `NET_POLL_US` (500 µs)
relative to the caller. Randomness: SplitMix64 streams per (seed, entity, purpose); collections
are `Vec`/`BTreeMap`.

| Part | Size | Owns |
| --- | --- | --- |
| `wifi/` station, AP, rate (Minstrel-HT, vendor steppers), PHY, profiles | 4.4k | the AP, its queues (per station bounded by the profile, non-QoS unbounded), block-ack, power save, roaming |
| `radio.rs` medium | 0.4k | path loss, noise, interferers, PER curves (std float) |
| `net/` stack, NAT, boundary, endpoints | 2.4k | DHCP, DNS, NTP, ARP, ICMP, virtual servers 10.0.2.100-103; NAT 64 flows per protocol, fixed 64 KiB window, 300 ms retransmit without backoff; `boundary` records and replays host socket events at emulated µs |
| `ble.rs`, `ble/link.rs` | 1.6k | peers, the central, link layer (CSA #1/#2, connection updates), a small GATT server |
| `bt/` | 3.1k | a BR/EDR phone: LMP, L2CAP, RFCOMM/SPP, A2DP with an SBC encoder (`sbc.rs`), SAFER+ |
| `ambient.rs`, `clock.rs` | 0.3k | sensor values as closed-form ramps; seed, epoch, RNG streams |

## Boards (`crates/chips`, `crates/board-kit`, `devices/`)

- **chips** (22k lines, 216 directories, 160 models of which 7 stubs): host-facing traits per function
  (`PowerChip`, `MotionSensor`, `Magnetometer`, `RealTimeClock`, `TouchPanel`, `IoExpander`,
  `EnvironmentSensor`, `LightSensor`, `Display`, `AudioChip`/`AudioIn`/`AudioOut`,
  `CameraSensor`/`CameraSource`, `LedArray`, `UartPart`, `UsbPart`, `SpiDevice`); I2C chips
  keep a register pointer (`RegPtr`) and mask it. Contract: a chip never knows its board. Time:
  what the board kit hands each part.
- **board-kit** (2.6k): `Board` (parts on pins, I2C buses, SPI, displays, audio paths, USB,
  co-processor wiring), the `Wiring` trait (power, reset, backlight), `device.toml` schema
  (`info.rs`, `deny_unknown_fields`), the board commands the page and API send. Device-neutral.
- **devices** (19k lines, 182 families, 252 devices): parts on pins, a `Wiring` and `device.toml`;
  177 `impl Wiring`, no chip or bus trait implemented in a device. `firmware.toml` holds the
  proofs.

## The executable, the page, the scripts

| Component | Size | Contract |
| --- | --- | --- |
| `m5emu` main, `chip.rs` | 0.9k | options, the run loop per SoC (`run` generic over `Chip`), resets, early stop ends the run with exit 0 |
| `m5emu` branch, snapshot, lockstep, coproc, crash | 0.8k | `--branches` forks the booted machine (refuses more than one thread, record/replay, files); `--save/--load-snapshot` with an identity header and the binary's digest; lockstep compares a JIT and an interpreting machine (core registers, counts, the screen) every 10^6 instructions; the crash report on SIGSEGV/SIGBUS/SIGILL |
| HTTP API, WebSocket (`esp_soc::web`) | 0.6k | hand-written HTTP/1.1 and WebSocket, one thread per connection, 64 MiB caps, Host check (IP, `localhost`, `--allow-host`) and same-origin check, `POST /api/command` checks the message and answers what the machine made of it; described in [api/openapi.yaml](../../api/openapi.yaml) |
| `web/` | 1k (JS, HTML, CSS) | draws whatever the device description says |
| `scripts/regress.py` | 0.6k | runs the proofs headless (seed, epoch, no internet), branches proofs of one firmware from a shared boot, judges by exit code, console substrings over stdout+stderr, and a 96-pixel thumbnail against the golden (mean ≤ 8, ≤ 8 % pixels off by > 64) |
| `scripts/catalog.py` | 0.9k | generates the catalogs and the counted `## Correctness` sections (chips, device families, the SoCs' E4 lines); `--check` validates schemas, proofs' fields, goldens, links and the sections |
| `scripts/fetch-*.sh`, `piegen.py`, build scripts | 1k | ROMs, firmware by SHA-256, PIE tables from LLVM, ESP-IDF example builds |

## Architecture rules and where they do not hold

| Rule (CLAUDE.md) | Status |
| --- | --- |
| The SoC crate models hardware only | holds since WP5 (the S3 and C6 board models were removed; `crates/m5emu/tests/architecture.rs` checks it); `esp32p4`/`esp32s31` still depend on `esp32c5`/`esp32c6` for shared IP |
| A chip never knows its board | holds; board-specific co-processor firmware (`waveshare_dsi_mcu`, `stm32g030`, `ch32v003`, `t_keyboard`, `hx6538`, `m5ioe1`, `m5pm1`) is modelled as a chip named after its MCU |
| A device has no protocol code | holds (largest logic: the Cardputer's key matrix scan, 44 lines) |
| Board kit and page are device-neutral | holds (only comments name devices; checked by `architecture.rs`) |
| The world knows no chip | holds for chips; it depends on `esp-periph` for crypto |
