# Architecture

m5emu runs unmodified firmware on the real mask ROM of an Espressif SoC and shows the board it is
on in a web page. This page is the map: the layers, the run loop and its time. Each part is
described in the README of its crate; the deeper designs are in [jit.md](jit.md),
[snapshots.md](snapshots.md) and [world/](world/README.md).

## Layers

```mermaid
flowchart TB
  page["web/ — the page"]
  m5emu["m5emu — options, run loop per SoC (chip.rs), device list"]
  devices["devices — per vendor: parts on pins, wiring, device.toml"]
  kit["board-kit — Board, buses, Rails, description schema"]
  chips["chips — power, touch, display, codec, camera ... models"]
  soc["soc/esp32, esp32s3, c3, c5, c6, p4, s31 — memory map, peripherals"]
  essoc["esp-soc — Machine: scheduler, device time, console, web server"]
  periph["esp-periph — peripheral IP the chips share"]
  cpus["xtensa-lx7, riscv-rv32 — CPUs, interpreters, JITs"]
  core["emu-core — bus, clocks, pagemap, code cache; emu-snap — snapshots"]
  world["world — air, access points, network, NAT, BLE and BT peers"]
  page <-->|WebSocket, HTTP API| essoc
  m5emu --> devices --> kit --> chips
  m5emu --> soc --> essoc --> periph --> core
  soc --> cpus --> core
  kit --> essoc
  chips --> world
  essoc --> world
  soc --> world
```

The arrows are dependencies, and `crates/m5emu/tests/architecture.rs` holds them: the core and SoC
crates know no chip, board kit or device; the world knows no SoC, chip or device; a chip knows no
SoC or board; a device knows no SoC. A SoC meets its board only through the `BoardModel` trait of
esp-soc (pins, buses, the page's controls), and its radios meet the world only through the
`Air`, `BleAir` and `BtAir` traits. The board kit and the page are device-neutral: the page draws
whatever a device's description says.

## The run loop and time

```mermaid
flowchart LR
  round["each core in turn<br/>runs a quantum (64 steps)"] --> tick["bus.tick(cycles):<br/>device time, world.advance_to"]
  tick --> irq["interrupt lines re-derived"]
  irq --> host["script events, page input,<br/>real-time pacing, pause_at"]
  host --> round
```

`Machine<S: Soc>` in esp-soc runs the cores in turns, a quantum each, then lets the rest of the
machine catch up: the bus turns the cycles spent into time, devices act at their deadlines, the
interrupt lines are derived again, and the script, the page and the pacing to the wall clock get
their turn. `--fast` drops only the pacing.

- **One time base.** Emulated time counts at `Soc::CPU_HZ`, the fastest the chip's CPU runs
  (240 MHz on the ESP32 and S3, 360 MHz on the P4). The cores count cycles at the clock the
  firmware selects; `esp_soc::cpu_clock` converts between the two without losing remainders.
  The bus tells its board the rate (`BoardModel::set_time_base`), and the board's parts count
  nanoseconds from it.
- **The board's time.** Its parts that keep time (power chip, clock, sensors, touch scans) act at whole
  milliseconds, whatever steps the SoC's time comes in, and the board names its next deadline.
- **Switched off.** A board that loses its supply stops its chip: time passes for the board's own
  parts, the script and the page until it is switched on, which is a power-on reset.
- **Lazy device time.** A bus collects the cycles and hands them to its devices only when one
  could act: at the next deadline they named, before a register access, after a host edit
  (`esp_soc::devtime`). This is exact as long as every device's time is additive and no deadline
  is late; `M5EMU_EAGER_DEVICES=1` delivers every round to check it. A round of the cores ends at a
  device's next event (`SocBus::next_event`), never where time merely gets delivered.
- **Costs.** The CPU prices control flow, and cache models in front of flash and PSRAM price loads,
  stores and (S3) instruction fetch; `--timing ideal` makes every instruction one cycle.
- **Exact shortcuts.** One core may run several quanta while the others idle, and busy rounds may
  be batched (`ESP32SIM_VQ`, `ESP32SIM_BB`); both keep the interleaving of the plain schedule.
- **The world** advances in the same time: `world.advance_to(now)` from the bus's tick, so a frame
  arrives at its due microsecond ([world/](world/README.md)).
- **Stopping points.** `pause_at` stops the loop at an exact cycle, which branches and snapshots
  use to fork or save a machine that repeats its uninterrupted run ([snapshots.md](snapshots.md)).

A run repeats byte for byte for the same binary, options, seed, epoch and firmware: no model
reads the host's clock or random numbers, and the only threads (the web server and the NAT) meet
the machine at fixed points ([world/](world/README.md#determinism-and-the-real-network-boundary)).

Within a quantum a core runs compiled blocks where it can and interprets otherwise; the
interpreter is the reference the JIT is tested against ([jit.md](jit.md)).
