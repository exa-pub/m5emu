# Audit risk register

Phase 1 (2026-12-19, `c56f1c93`). Ranked by how much a failure would mislead users or the
project and how likely it is, against how weak the current [evidence](evidence.md) is. Each
entry: why it matters, the evidence (file:line at this commit; "verified" where phase 1 ran it),
and how to test it. The [plan](plan.md) assigns them to work packages. Close an entry by
linking the test that now covers it.

### R1

**Proof verdicts can pass vacuously.** Every E4 claim rests on `regress.py`'s verdict.
- A run that stops early passes: m5emu ends the run with exit 0 after an unimplemented
  instruction or any other stop when there is no page (`crates/m5emu/src/main.rs:373-374,409`),
  and `regress.py` parses the emulated seconds but never compares them with the proof's
  (`scripts/regress.py:286`).
- Console checks are substrings of stdout **and** stderr (`regress.py:292`), which carry the
  emulator's `[script]` echo of every input (`esp-soc/src/machine.rs:1150`): `cores3/coex`
  expects `SCANNING`, which its own script line prints (`devices/m5stack/src/cores3/firmware.toml:106,111`).
- Goldens are compared as 96-pixel thumbnails with a mean ≤ 8 and ≤ 8 % pixels off by > 64.
  Verified: 139 of the 391 goldens accept a flat screen of their own dominant colour (45 of
  those proofs check nothing else) and 22 accept an all-black screen, among them the
  golden-only `core-basic/factory`, `core-gray/factory`, `stickc-plus2/userdemo`,
  `esp32-c6-touch-amoled-1.32/factory`, `-1.43/factory` and `esp32-s3-touch-amoled-1.32/factory`.
  `esp32-s3-lcd-0.85/factory.png` is solid red while its note claims the network page.
- `catalog.py --check` does not check that `boot` precedes the first input (`cores3/coex` has
  `boot = 6` and an input at 0.0).

Test: make `regress.py` fail a run whose emulated time falls short or whose log has a stop
line; match `console` against the guest's streams only; in `catalog.py --check`, reject a
golden that a flat screen of its dominant colour passes unless the proof has console checks;
then mutate models (stub a chip) and confirm the proofs that claim them fail.

### R2

**The strongest oracles are manual; arm64 ships untested.** Lockstep, branch, snapshot and
stress tests are `#[ignore]` and need ROMs and firmware (`crates/m5emu/src/lockstep.rs:183`,
`tests/branch.rs:82`, `tests/snapshot.rs:77`); CI runs neither them nor any proof
(`.github/workflows/ci.yml` test job). The Xtensa JIT parity test is x86-only
(`crates/core/xtensa-lx7/tests/jit_parity.rs:9`), the AArch64 backend has 15 `unsafe` sites
and a known block-boundary difference at LEND ([jit.md](../jit.md#correctness)), and the
arm64 binaries and Docker image ship after a 2-second smoke run without firmware.
Test: a nightly job with cached ROMs and one image per SoC running lockstep (eager), branch,
snapshot and a regress subset with `--strict`; an arm64 runner for `cargo test` with the parity
test ported.

### R3

**No independent oracle for instruction semantics.** JIT parity and lockstep compare the JIT
with our own interpreter; `objdump_diff` checks decoding only; `semantics.rs` vectors are hand
written. A wrong interpreter result is reproduced by the JIT and only shows if a firmware
happens to depend on it. Open points found: the zero-overhead loop-back ignores PS.EXCM
(`xtensa-lx7/src/exec.rs:794`), every memory fault becomes LOAD/STORE_PROHIBITED, never an
alignment cause (`exec.rs:318-327`), the S3 FFT instructions' rounding is a guess.
Test: single-step random instructions from random state in Espressif's QEMU
(`espressif/idf:v5.5`: `qemu-system-xtensa -M esp32s3`, `qemu-system-riscv32 -M esp32c3`) and
in `exec_insn`; compare registers and memory; fuzz the decoders with random words against
`objdump` from the same image.

### R4

**Firmware can panic the whole emulator through the world and chips.** Integer division by
zero and slice length mismatches panic in release too.
- BLE: a CONNECT_IND with an empty channel map divides by `used.len()` (`crates/world/src/ble/link.rs:168`, map from the PDU unchecked at `:115-125`).
- BR/EDR: `copy_from_slice` of an LMP payload shorter than 16 bytes (`crates/world/src/bt/link.rs:257`).
- ML307: a chunk size from the network overflows `eol+2+size+2` before slicing (`crates/chips/src/radio/ml307/mod.rs:388-391`).
- UC81xx: a partial window with HRST > HRED underflows the width (`crates/chips/src/display/uc81xx.rs:188-217`).
- SC2336, OV02C10: a raw 16-bit frame size drives a `w*h*3` buffer (`crates/chips/src/camera/mod.rs:203-204`).
Test: one unit test per case with the malformed input, expecting refusal; then fuzz the world's
frame parsers (802.11, IP, DHCP, DNS, LL, LMP, L2CAP) and the chips' command decoders.

### R5

**DMA engines: hangs, huge allocations, ownership ignored.**
- `sdmmc.rs:258-287` walks IDMAC descriptors in an unbounded `loop` and ignores a failed OWN write-back; `sdio_slave.rs:285-302` likewise.
- `sdmmc.rs:242-244` allocates `BYTCNT` (a guest u32) bytes.
- The RISC-V walkers (C3 `bus.rs:420-456`, C5 SPI2 `bus.rs:366-386`, C6 `i2s.rs:27-55`) do not check OWN and always write it back; C5 SPI2 raises EOF even when the chain broke. The S3's walker checks owners and has a step budget (`esp32s3/src/bus/dma.rs:70-80,1023,1054`).
- AHB/AXI DMA (`esp32c5/src/periph.rs:350-357`, also P4 and S31) restarts at the head; GDMA resumes (`esp-periph/src/gdma.rs:66-74`, which IDF's `gdma_append` relies on).
- ESP32 lldesc arithmetic does not wrap (`esp32/src/bus.rs:338,352,602`).
Test: random descriptor graphs (self-loops, size 0, length > size, CPU-owned, top of memory)
for every engine with a step bound and an error bit expected; port `esp32s3/src/bus/dma_tests.rs`
to the RISC-V SoCs; settle RESTART against the TRMs.

### R6

**Closed (WP1).** One policy for byte and halfword accesses to registers on every SoC, in
`esp_periph::mmio::subword_load`/`subword_store`: the access is a word access, a store a
read-modify-write of the word through the device. Sources: "For ESP chips, the peripheral bus only
allows 32-bit read/writes" (ESP-IDF `bd705822`, `components/hal/platform_port/include/hal/misc.h:21-33`);
"CPU can convert some non-word aligned access to word aligned access" (C3 TRM v1.4 §14.7.6, S3 TRM
v1.8 §15.6.6, where a byte read succeeds); "Non-32-bit access would lead to a read-modify-write
operation to the register", on the UART FIFO where "any read operation would cause data lost"
(ESP-IDF `bd705822`, `components/esp_hal_uart/esp32c3/include/hal/uart_ll.h:463-469`). So a byte
store to a FIFO register pops a byte, as phase 1 found the six RISC-V and ESP32 buses doing;
whether the bus bridge or the CPU does the read is not documented (E2). The S3 no longer raises a
store or load fault on a narrow register access. Tests: `esp-periph/tests/devices.rs`
(`a_byte_store_to_the_uart_fifo_reads_the_word_first`), `esp32s3/src/bus/tests.rs`
(`narrow_mmio_writes_read_modify_write_the_word`, `narrow_mmio_reads_take_their_lane_of_the_word`,
`narrow_mmu_writes_merge_into_the_entry`). Not modelled: the PMS alignment interrupt.

### R7

**Closed (WP1).** TIMG (`esp-periph/src/timg.rs`) as S3 TRM v1.8 §12.2.1/§12.2.3 and table 12.2-1
say (the same in C3 §11.2.3, C6 §14.3.3, P4 §18.3.3, C5 §15.4.3): an alarm at or behind the
count by less than 2^53 fires at the next counter step, one further behind waits for the wrap;
every alarm clears ALARM_EN, with or without auto-reload (ESP-IDF's gptimer re-arms it in its
interrupt handler); divider 0 is 65536 and 1 is 2. The ESP32's own TIMG already followed its TRM
(v5.9 §10.2.3: fires immediately, no window, ALARM_EN cleared). SYSTIMER
(`esp-periph/src/systimer.rs`) as S3 TRM v1.8 §11.4.2 table 11.4-2: a target behind the counter by
less than 2^51 - 1 fires at once, further behind after the wrap; in period mode the next target
is the previous one plus the period, kept when the counter is loaded backwards (inferred from
ESP-IDF's dual-core SysTick, which shifts core 0's counter after arming it, E2); missed periods
within one delivery of ticks fall into one alarm; TARGETx_LO/HI_RO read the real target. The
u64 underflow is gone. Tests: the `tests` modules of both files (alarm = count, behind, 2^53/2^51
windows, auto-reload once until re-armed, dividers, period after a backwards load), and
`tests/devices.rs`.

### R8

**Re-ranked (WP1): radio blocks remain.** `--log-periph` now also reports offsets a modelled
device sends to its fallback storage ("in model"; `esp_periph::mmio::unmodelled`, every device's
catch-all marked), and `--log-periph-touch` every register touched. The census of all 480 proofs
(`scripts/census.py`, [census.md](census.md), status in [census-status.md](census-status.md))
found 6953 distinct registers. Done: no register answers silently with what was written any
more: fallback storage answers from the SoC's register description (`crates/soc/<soc>/src/regspec.txt`,
from the esp-pacs SVDs and ESP-IDF access types): reset value until written, read-only bits at
reset, write-only and reserved bits 0; the ESP32's unmodelled blocks no longer read 0. The RTC
watchdog bites on every SoC (the S31's RTC_WDT among them) and the timer groups' watchdogs
(MWDT) are modelled. Left: the radio blocks (WiFi MAC, baseband, front end, analog I2C,
Bluetooth), which no SVD describes and whose models answer only what the binary libraries poll
for; the super watchdog and the watchdogs' flash-boot mode (README known discrepancies). The
ESP32's SPI2/SPI3 register bypass hides their fallback writes from the census.

### R9

**Determinism leaks.** Same seed and epoch must give the same run (README, regress).
- RTC chips start from the host's clock (`crates/chips/src/rtc/mod.rs:38-40`); only `Board::rtc`
  is set to the epoch (`crates/m5emu/src/main.rs:501`). The Tab5's RX8130CE was not the board's
  RTC; fixed in phase 1 (`655847f2`), but any device that forgets `with_rtc` leaks again.
- Environment knobs change scheduling or models and are neither logged nor in the snapshot
  identity: `ESP32SIM_VQ`, `ESP32SIM_BB` (`esp-soc/src/machine.rs:232-233`),
  `ESP32SIM_VQ_NATIVE`, `M5EMU_EAGER_DEVICES`, `ESP_EMU_FAKE_READ` (`esp32s3/src/periph.rs:860`),
  `M5EMU_INTERPRET_BLOCKS`, `M5EMU_JIT_FLUSH_EVERY`.
- The NAT's connect permits are process-global (`world/src/net/nat.rs:64-75`); losses use std
  floating point (`world/src/radio.rs`), which may differ across platforms; a world part without
  `set_clock` falls back to seed 0.
Verified: 12 proofs run twice were identical. Test: every proof twice (`--twice`), byte compare
of console and screen; an RTC constructor that takes the epoch instead of reading the host.

### R10

**JIT and block-cache edge cases.**
- The x86 Xtensa result word holds 16 bits of retired count (`xtensa-lx7/src/block.rs:745`),
  but the budget passed is uncapped (`:804`); latent while quanta are ≤ 4096
  (`Machine::quantum` is public). RISC-V caps it (`riscv-rv32/src/block.rs:266`).
- pc 1 is the block table's empty marker (`emu-core/src/blocks.rs:32`): a jump to 1 runs a
  phantom block instead of a fetch exception.
- Page versions are u32 and wrap (`emu-core/src/pagemap.rs:96-118`, ABA after 2^32 stores to a
  page between a compile and a check); the ESP32 and S3 buses keep their own version tables and
  reset them to 0 on rebuild (`esp32/src/bus.rs:163-170`) where `PageMap::resize` takes a fresh
  value; `PageMap::insert`'s bounds are a `debug_assert` (`pagemap.rs:77-79`) while generated
  code bumps without a check.
- A store into the running Xtensa block takes effect at the next block, while the step path
  checks every instruction (`exec.rs:245-265`): runs with per-instruction observers can differ.
- Parity blind spots: L32R literals, the CCOMPARE chain deadline, interrupts at chain
  boundaries, stores into code, PIE under the JIT; RISC-V parity never raises an interrupt.
Test: the JIT edge cases of [plan WP2](plan.md#wp2-cpu-and-jit-against-an-independent-oracle).

### R11

**Snapshot completeness is assumed, and its test can pass on nothing.** `tests/snapshot.rs:63-67`
passes when the loaded run prints nothing (`ends_with` of an empty string) or the marker line is
missing. 25 fields are `#[snap(skip)]` (18 in `esp_soc::Machine`), none audited for guest-visible
state; `DeviceTime.lazy` is saved, so a snapshot overrides `M5EMU_EAGER_DEVICES`; the skipped
block cache also holds configuration (`jit_enabled`, `code_priced`) the machine must re-apply.
Test: assert non-empty outputs; snapshot round trips at random times on every SoC; for each
skipped field, a test or a comment saying why it is not state.

### R12

**Exactness claims of the scheduler are checked by hand only.** Lazy device time requires every
device's time to be additive and every deadline early (`esp-soc/src/devtime.rs:9-13`); virtual
quanta and round batching are "bit-exact by construction" (`machine.rs:185-201`). Only the manual
lockstep with `M5EMU_LOCKSTEP_EAGER=1` checks the first, nothing the second.
Test: a property test per device model (deliver a + b vs a then b under random register
traffic); a run with `ESP32SIM_VQ=1` / `ESP32SIM_BB=0` compared byte for byte with the default.

### R13

**The world's BLE central desynchronises after 65,536 events.** `anchor_us` uses
`k.wrapping_sub(base_event)` and the central rebases only at a connection update
(`world/src/ble/link.rs:307-309,356-361`): after about 8 minutes at 7.5 ms (33 at 30 ms) anchors
lie in the past and the link times out. No LL_CHANNEL_MAP_IND, PHY or encryption procedures
(`:50-62,544-575`): a device that updates its channel map hops apart from the world.
Test: a central link of 70,000 answered events; a CHANNEL_MAP_IND with an instant.

### R14

**The API trusts its callers with host files.** In Docker the server listens on 0.0.0.0
(`Dockerfile:38`), so the origin check compares Origin with Host (`esp-soc/src/web.rs:159-163`),
which DNS rebinding defeats; requests without Origin are trusted. Board commands open any host
path as an SD card read-write or a camera picture (`board-kit/src/lib.rs:1089-1090,1119-1120`).
`POST /api/command` answers ok to anything; `api/openapi.yaml` lacks `get` and limits GPIOs to 39.
Test: a request with a foreign Host and matching Origin must be refused; `path` from the page or
API confined to a directory or refused; a schema test of every documented message.

### R15

**Memory grows without bound in long runs.** `console.all` keeps everything printed and goes
into snapshots (`esp-soc/src/machine.rs:37,438-439`); the web's incoming queue, a thread per
connection without timeouts and 256 queued frames per client (`web.rs:26,102-106,327`); the
cumulative audio capture (`esp-soc/src/soc.rs:208-211`); the AP's non-QoS queue and `eth_tx`
(`world/src/wifi/station.rs:401,1174`); the BR/EDR channel list (`world/src/bt/host.rs:181,231`).
The co-processor's catch-up stops silently after 1000 yields (`esp-soc/src/coproc.rs:70`).
Test: hour-long soak runs (WiFi streaming, BLE link, P4 + C6) sampling RSS and queue lengths;
caps where the hardware has them.

### R16

**Architecture rules broken.** `crates/soc/esp32s3/src/board/` holds four board models (one with
its own CO5300 panel) and the S3 bus starts with `Atech14` (`esp32s3/src/bus.rs:178`);
`crates/soc/esp32c6/src/board.rs` another. The world depends on `esp-periph` for crypto
(`world/Cargo.toml:11`). `esp32p4`, `esp32s31` depend on `esp32c5`, `esp32c6` for shared IP
(CLIC, AHB/AXI DMA, BLE); the I2S DMA pump exists in five copies that already differ.
Test: CI checks that `crates/soc/*/src` names no board and `board-kit`/`web` no device; move the
board models to `devices/` and the shared IP to `esp-periph`.

### R17

**Documented (WP1); stays open as a fidelity gap.** No SoC models a cache as storage: the S3's
cache (`esp32s3/src/approximate_cache.rs`) and the ESP32's are timing models, the other SoCs map
flash and PSRAM through their MMUs without one, and every store reaches memory at once. A DMA
engine therefore sees what the CPU wrote without the write-back (`esp_cache_msync(..., C2M)`), and
the CPU what a DMA engine wrote without the invalidation (M2C). Where silicon needs them
(ESP-IDF `2ef4b3a9` `soc_caps.h`): PSRAM that DMA reaches on the S3 (`SOC_PSRAM_DMA_CAPABLE`,
line 67), C5 (404), P4 (104) and S31 (93), and on the P4 internal memory too, which sits behind
the L1 cache (`SOC_CACHE_INTERNAL_MEM_VIA_L1CACHE`, line 180): the frame buffers of DSI, RGB and
i80 panels, DMA2D and PPA, camera and JPEG buffers, I2S and SPI buffers in PSRAM. Also not
modelled: misaligned buffers whose partial lines a write-back would corrupt, and the GDMA's FIFO
prefetch. No proof can depend on incoherence, since nothing produces it; equally no proof shows
that a firmware maintains its caches, so a proof that draws a frame from PSRAM says nothing
about a missing write-back. Test that pins the behaviour: `esp32p4/tests/coherence.rs`. The
README lists it under known discrepancies.

### R18

**Release builds wrap silently.** `overflow-checks` is off in `release` and `fast`; the unit tests
run with it on, the proofs without. Verified: 13 proofs on all seven SoCs pass with overflow checks
and debug assertions on. Known spots: R4, R5, R7.
Test: a `[profile.audit]` and the whole suite on it.

### R19

**NAT TCP fidelity.** Partial overlaps and out-of-order segments are dropped whole, the 300 ms
retransmit never backs off or gives up, a full table drops SYNs silently
(`world/src/net/nat.rs:161-170,196-200,264-268`). Affects throughput proofs against the host
network, not the closed-mode world servers.
Test: a segment overlapping 10 bytes with 10 new ones is taken; retransmits back off.

### R20

**Code that nothing builds.** The WASM block backend (`xtensa-lx7/src/jit/wasm*.rs` and
`wasm_tests/`, about 9k lines) compiles only for `wasm32`, which no script or CI job builds; it
cannot be trusted and costs review time. Build it in CI or remove it.
