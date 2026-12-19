# Audit risk register

Phase 1 (2026-12-19, `c56f1c93`). Ranked by how much a failure would mislead users or the
project and how likely it is, against how weak the current [evidence](evidence.md) is. Each
entry: why it matters, the evidence (file:line at this commit; "verified" where phase 1 ran it),
and how to test it. The [plan](plan.md) assigns them to work packages. Close an entry by
linking the test that now covers it. Each entry ends with its status after phase 2; the
[summary](summary.md#risks) tabulates them.

### R1

**Closed (WP4).** Proof verdicts could pass vacuously; they are strict now
(`scripts/regress.py`, tested by `scripts/test_scripts.py` in CI; rules in
[CONTRIBUTING](../../CONTRIBUTING.md#regression-suite)):
- m5emu exits non-zero when a headless run stops before its `--seconds`, and `regress.py`
  fails a run whose end-of-run line falls short of the proof's seconds or is missing, whose log
  has an emulator fault (unimplemented instruction, stopped core or co-processor, panic), whose
  firmware crashed (Guru Meditation, abort, assert, stack overflow) or reset more often than the
  proof's `resets`.
- `console` lines are matched against the guest's console (stdout) only; world and model
  observations moved to a separate `log` field (26 proofs), matched against the emulator's log
  without the script's echo. `cores3/coex` prints `SCANNING` computed now.
- A screenshot may differ from its golden in at most half of the pixels in which the golden
  differs from its dominant colour or from black, so neither a flat screen of that colour nor a
  black one passes any golden; `catalog.py --check` refuses a golden that is blank itself unless
  the proof declares `blank = true` with console lines (5 do), and an input scripted before a
  proof's `boot` (`cores3/coex` had one).
- Model mutation (`m5emu --mutate`, `regress.py --mutate`) shows which proofs notice a broken
  part, and per-proof coverage (`--coverage`, [docs/coverage.json](../coverage.json)) which
  chips and register blocks each proof reached; the chip and SoC READMEs' E4 lines are
  generated from it. Results in [evidence.md](evidence.md#proof-strength-wp4).

What the strict verdicts caught on the 480 proofs, and how each was settled, is in
[evidence.md](evidence.md#proof-strength-wp4).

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

**Status (WP2): re-ranked medium.** `.github/workflows/nightly.yml` runs lockstep with eager device
time on one image per SoC and the P4 + C6 pair, the branch and snapshot round trips, the stress
test with the JIT's code cache rewritten every 200 blocks, the strict
proofs of those devices and the QEMU oracle ([oracle.md](oracle.md)); `ci.yml` has a
`test-arm64` job (`cargo test --workspace` on `ubuntu-24.04-arm`), which does not gate the
release yet. Neither has run: the workflows are not pushed. Open: the Xtensa parity test is
still x86-only (the AArch64 backend's block boundary at LEND), and the AArch64 changes of WP2
(loop-back under EXCM, stores into the running block) were only type-checked.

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

**Status (WP2): closed for what QEMU models; open for the rest.** `tests/qemu_diff.rs` of both CPU
crates compares the interpreter (and the blocks and JIT) with QEMU instruction by instruction,
10^6 instructions per core (ESP32, S3, C3, P4) with every difference triaged;
`fuzz_decoder_matches_objdump` the decoders with binutils. Of the open points above: the
loop-back now waits for PS.EXCM clear, L32AI/S32RI/S32C1I ignore the low address bits as on
these cores, and an access with no memory behind it still raises Load/StoreProhibited
(documented). Every bug found is listed in [oracle.md](oracle.md#results). Still without an
oracle: the S3's FPU and PIE (QEMU's GDB stub cannot reach them), the P4's Zcmp, Zcmt, PIE and
hardware loops (QEMU runs C.FSDSP there or raises illegal), interrupts, the Xtensa FPU's
rounding modes and flags (not modelled, README) and the FFT rounding (E1).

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

**Status (WP5): closed.** Each case has its test: `ble::link` `an_empty_channel_map_hops_without_dividing_by_zero`
(and the world's peripheral refuses a CONNECT_IND under two channels, as NimBLE does),
`bt::link` `a_short_random_number_is_refused`, ML307 `a_chunk_size_beyond_any_buffer_ends_the_body`,
UC81xx `a_window_given_end_before_start_is_taken_the_other_way_round`, SC2336/OV02C10
`an_output_size_beyond_the_array_reads_out_the_array`. Property tests found and fixed more:
an L2CAP frame under 4 bytes and unbounded channel IDs in the BR/EDR phone, a DCS read underflow,
deadline overflows in `mmio`/`timg`, an unbounded PPA upscale, sample indexing past an I2S frame
on the P4, a page-version index past a source's end (`emu-core::pagemap`, C5 and C6), the S3's
sixteen WiFi TX queues whose PLCP1 address underflowed. Coverage: `crates/world/tests/fuzz.rs`, `crates/chips/tests/fuzz.rs`,
`crates/soc/tests/register_fuzz.rs` (every SoC), `crates/core/esp-soc/tests/usb_host_fuzz.rs`,
`ble_peer_fuzz.rs`; campaigns of 60,000 cases a property (world, chips) and 300 seeds × 10,000
register operations a SoC, with overflow checks, end clean.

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

**Status (WP5): closed, one item remaining.** SDMMC: a descriptor that cannot be written back is
FBE, end of ring returns to DBADDR, 65,536 descriptors a run, BYTCNT held 4 MiB at a time
(`sdmmc.rs` tests). SDIO slave: bounded and stops at an unwritable descriptor. The RISC-V SoCs
share one walk (`esp_periph::gdma` `GdmaOutCh::pull`, `GdmaInCh::push`, `walk_tests`): owner
checked under CHECK_OWNER, transmit write-back only under OUT_AUTO_WRBACK, DSCR_ERR instead of a
faked completion, 4,096 descriptors a call. AHB/AXI IN RESTART goes on where the channel stopped,
as the GDMA's. ESP32 lldesc addresses wrap. Remaining: the shared model's OUT_LINK RESTART reloads
the head where the TRM says "restart a new outlink from the last address"; changing it touches
every S3 LCD and I2S path, left for a TRM-backed test with the S3 proofs.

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

**Status (WP3): closed, two items remaining.** No model reads the host's clock: a clock chip's
`new()` starts at 2000-01-01 and the board sets it to the epoch (`chips::rtc::START_UNIX`).
Every environment variable the emulator reads is in `esp_soc::knobs` with what it may change;
a run logs those that may change results (`[emu] environment: ...`), a snapshot's header holds
them, and `crates/m5emu/tests/knobs.rs` fails on a variable the list does not name (table in
[CONTRIBUTING](../../CONTRIBUTING.md#determinism)). The BLE hook list left a hash map's order in
snapshots, and the board kit a host address; both are gone. Verified: `regress.py --twice`
over the whole suite: 480 of 480 proofs identical to a second run (December 2026, with the fixes of WP3). Remaining: std floating point (`world/src/radio.rs`) is unchecked
across platforms (no arm64 run here); the NAT's permits and threads act only with the host's
network, which `--record`/`--replay` cover. A world part without `set_clock` uses seed 0: fixed,
not host-dependent.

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

**Status (WP2): re-ranked low.** A store into the running Xtensa block ends the block after it in
both backends and the block interpreter; the dispatch budget is capped at 16 bits;
`PageMap::insert`'s bounds are an `assert`. `xtensa-lx7/tests/jit_edges.rs` covers a store into
the running block, code rewritten between dispatches, an instruction straddling two version
pages, LCOUNT written in the loop body, loops under PS.EXCM, faults in the middle of a block, a
timer interrupt in a chained loop and dispatches resuming inside compiled blocks;
`riscv-rv32/tests/jit_edges.rs` an interrupt line raised between dispatches of linked blocks,
code rewritten between dispatches and an instruction across two version pages; the QEMU streams
run through both JITs too. Open: u32 page versions wrap and the ESP32/S3 tables reset to 0; pc 1
as the empty-slot marker; the random RISC-V parity still raises no interrupt.

### R11

**Snapshot completeness is assumed.** The snapshot test's two vacuous checks are fixed (WP4):
the loaded run's console must equal the uninterrupted run's after exactly the bytes the saving
run printed before its snapshot (m5emu now reports that count), and a loaded run whose log
lacks the line saying where it starts is a difference (`crates/m5emu/tests/snapshot.rs`).
Open: 25 fields are `#[snap(skip)]` (18 in `esp_soc::Machine`), none audited for guest-visible
state; `DeviceTime.lazy` is saved, so a snapshot overrides `M5EMU_EAGER_DEVICES`; the skipped
block cache also holds configuration (`jit_enabled`, `code_priced`) the machine must re-apply.
Test: snapshot round trips at random times on every SoC; for each skipped field, a test or a
comment saying why it is not state.

**Status (WP3): closed.** `regress.py --twice snapshot` saves every proof at a seeded random
time in one process, loads it in another and compares the rest with the straight run (console,
log with every core's registers, screenshot, exit): 480 of 480 identical after the fixes below. It found three gaps, all fixed: an
Xtensa block cut short by a round lost its place in the emptied block cache, so the cut
instruction lost its dependency cycle (`xtensa-lx7` `BlockCache::rebuild`, also after a flush);
a NAT flow to the world's own servers could not be made on load (`Transport::fresh`); the board
kit saved a host address (`chip_sides`, now skipped). `tests/snapshot.rs` now also saves at a
seeded random time (after inputs too), requires the loaded run's end-of-run line, and checks that
two processes saving at the same time write the same file: identical on the ESP32 (Core2, UIFlow 1), the S3 (SenseCAP Watcher), the C3 (Xmini-C3), the C6 (ESP32-C6-Touch-LCD-1.54), the C5 (ESP32-C5-Touch-LCD-1.69), the P4 v3 (P4X Function EV), the S31 (Function CoreBoard) and the P4 with a C6 co-processor (ESP32-P4-WIFI6-Touch-LCD-4B), three points each. The
skipped fields of `esp_soc::Machine` are named with why they are not state in its doc comment;
`DeviceTime.lazy`, `vq_max` and `bb_max` stay saved, and the environment that sets them is in
the snapshot's header, so a run with other values refuses the file instead of being overridden.

### R12

**Exactness claims of the scheduler are checked by hand only.** Lazy device time requires every
device's time to be additive and every deadline early (`esp-soc/src/devtime.rs:9-13`); virtual
quanta and round batching are "bit-exact by construction" (`machine.rs:185-201`). Only the manual
lockstep with `M5EMU_LOCKSTEP_EAGER=1` checks the first, nothing the second.
Test: a property test per device model (deliver a + b vs a then b under random register
traffic); a run with `ESP32SIM_VQ=1` / `ESP32SIM_BB=0` compared byte for byte with the default.

**Status (WP3): closed by end-to-end comparison.** `regress.py --twice env:NAME=VALUE` runs a
proof again with a knob set and compares console, log, registers and screen byte for byte (lines
of compiled-code statistics aside): `ESP32SIM_VQ=1`, `ESP32SIM_BB=1`, `M5EMU_EAGER_DEVICES=1`, `M5EMU_JIT_FLUSH_EVERY=200` and `M5EMU_INTERPRET_BLOCKS=1` each on 24 proofs on all seven SoCs, the P4 with its C6 co-processor among them: 120 of 120 identical (the last after a misleading log line was fixed). Not done: a per-device property test of additive
time; the suite comparison covers the devices the proofs use.

### R13

**The world's BLE central desynchronises after 65,536 events.** `anchor_us` uses
`k.wrapping_sub(base_event)` and the central rebases only at a connection update
(`world/src/ble/link.rs:307-309,356-361`): after about 8 minutes at 7.5 ms (33 at 30 ms) anchors
lie in the past and the link times out. No LL_CHANNEL_MAP_IND, PHY or encryption procedures
(`:50-62,544-575`): a device that updates its channel map hops apart from the world.
Test: a central link of 70,000 answered events; a CHANNEL_MAP_IND with an instant.

**Status (WP5): closed.** Events are counted without wrapping beside connEventCounter
(`a_link_outlives_the_event_counter_wrap`: 70,000 events at 7.5 ms with drift); LL_CHANNEL_MAP_IND
in both directions with NimBLE's instant rule and Instant Passed (0x28) for an instant behind
(`a_channel_map_update_takes_effect_at_its_instant`); a connection update's passed instant ends
the link too. PHY update and encryption remain absent (the world answers UNKNOWN_RSP, which a
device accepts).

### R14

**The API trusts its callers with host files.** In Docker the server listens on 0.0.0.0
(`Dockerfile:38`), so the origin check compares Origin with Host (`esp-soc/src/web.rs:159-163`),
which DNS rebinding defeats; requests without Origin are trusted. Board commands open any host
path as an SD card read-write or a camera picture (`board-kit/src/lib.rs:1089-1090,1119-1120`).
`POST /api/command` answers ok to anything; `api/openapi.yaml` lacks `get` and limits GPIOs to 39.
Test: a request with a foreign Host and matching Origin must be refused; `path` from the page or
API confined to a directory or refused; a schema test of every documented message.

**Status (WP5): closed.** Every request must name the server by an IP address, `localhost` or a
name given with `--allow-host` (one valid Host, else 400; RFC 9112 3.2), before the origin check
(`web::tests::requests_must_name_this_server_by_ip_localhost_or_an_allowed_name`,
`a_rebound_page_is_refused_even_with_a_matching_origin`). Paths in board commands from the page
or the API resolve inside `--files DIR` or are refused; `--sd` and `--script` stay the user's own
(`host::tests::confined_paths_stay_inside_their_directory`). `POST /api/command` checks the
message (`protocol::check_message`, 400) and answers what the machine made of it (200, 422, or
202 while queued; `web::tests::commands_are_answered_with_what_became_of_them`). The OpenAPI file
gained `get`, `/api/openapi.yaml`, pins to 63, `flash` and the new answers, and
`crates/m5emu/src/api_spec.rs` holds it against the routes, messages, board commands, state and
descriptions both ways. Remaining: no authentication (by design, documented); GET endpoints
answer requests without Origin, which no-cors page loads (an `<img>`) can send but not read.

### R15

**Memory grows without bound in long runs.** `console.all` keeps everything printed and goes
into snapshots (`esp-soc/src/machine.rs:37,438-439`); the web's incoming queue, a thread per
connection without timeouts and 256 queued frames per client (`web.rs:26,102-106,327`); the
cumulative audio capture (`esp-soc/src/soc.rs:208-211`); the AP's non-QoS queue and `eth_tx`
(`world/src/wifi/station.rs:401,1174`); the BR/EDR channel list (`world/src/bt/host.rs:181,231`).
The co-processor's catch-up stops silently after 1000 yields (`esp-soc/src/coproc.rs:70`).
Test: hour-long soak runs (WiFi streaming, BLE link, P4 + C6) sampling RSS and queue lengths;
caps where the hardware has them.

**Status (WP3): closed, two items remaining.** Bounded now: `Console::all` (keeps the last
half MiB or more), the ESP32's and the S3's I2S capture (the ESP32 finds its loudest tone from a
running maximum, as before), the access point's non-QoS queue (the profile's `queue_limit`);
`eth_tx` is drained every `advance_to` and the BR/EDR channels were already capped at 16. The
co-processor's short turns are counted in its end-of-run summary. `scripts/soak.py`, five
emulated minutes per SoC (December 2026): RSS at the end (growth per emulated minute over the second half) was 308 MiB (+0.0) for the ESP32's A2DP sink, 402 MiB (+32) for the Core2's WiFi uplink, 344 MiB (+53) for the StickC's BLE advertising, 412 MiB (+3.2) for the CoreS3's WiFi and BLE, 68 MiB (+1.3) for the C3's uplink, 80 MiB (+0.8) for the C6's, 76 MiB (+0.9) for the C5's at 5 GHz, 199 MiB (+0.1) for the P4 with its C6 co-processor and 77 MiB (+0.2) for the S31's uplink. What grows is the JIT's native code, held
in a code cache of 256 MiB per Xtensa core and 128 MiB per RISC-V core that is flushed when full
(the Core2's uplink filled one: 226 MiB compiled over both cores, one flush, RSS 402 MiB). Remaining: the web
server's text queue and its thread per connection are bounded only by the run loop draining them
at every display push (web runs, not soaked); a flushed code cache keeps its pages.

### R16

**Architecture rules broken.** `crates/soc/esp32s3/src/board/` holds four board models (one with
its own CO5300 panel) and the S3 bus starts with `Atech14` (`esp32s3/src/bus.rs:178`);
`crates/soc/esp32c6/src/board.rs` another. The world depends on `esp-periph` for crypto
(`world/Cargo.toml:11`). `esp32p4`, `esp32s31` depend on `esp32c5`, `esp32c6` for shared IP
(CLIC, AHB/AXI DMA, BLE); the I2S DMA pump exists in five copies that already differ.
Test: CI checks that `crates/soc/*/src` names no board and `board-kit`/`web` no device; move the
board models to `devices/` and the shared IP to `esp-periph`.

**Status (WP5): board models closed, shared IP remaining.** The four S3 boards, the C6 one, the
chip models they used (`esp32s3::i2c`: CH32V003, OV5640, TCA9554, GT911, CST820, QMI8658) and
`esp_soc::devices` (DCS panel, WS2812 chain, bit-banged SPI) are gone: nothing in m5emu used
them. The three Waveshare boards are `devices/waveshare` devices with proofs (built from
`crates/chips`, CO5300 included); the Atech 14-port motherboard and the ESP32-C6-LCD-1.47 had
no firmware to prove them and no `device.toml`, so they were not moved (they are in git history
at `fb11efbc`). A SoC's machine starts with `NoBoard`; `esp32c6::net::Network::add` takes the
node's board. The SoC tests drive generic stand-in boards (`esp32s3/tests/support/boards.rs`).
`crates/m5emu/tests/architecture.rs` checks the layering on every `cargo test`: dependencies of
every layer, no `impl BoardModel` in a core or SoC crate, no device id or vendor in their code
or in the board kit's and the page's. Remaining, allowlisted or out of the check: the world's
dependency on `esp-periph` for WPA crypto; `esp32p4`/`esp32s31` on `esp32c5`/`esp32c6` (CLIC,
AHB/AXI DMA, BLE), which belong in `esp-periph`. The descriptor walk of the five I2S DMA pumps
(and the RISC-V SPI2, AES, SHA and LCD paths) is one now (`esp_periph::gdma`, see [R5](#r5)); the
pacing around it is still per SoC.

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

**Status (WP5): closed.** `[profile.regress-checked]` (the `fast` profile with overflow checks and
debug assertions); all 480 proofs passed on it (34 min at `-j 4`), and the fuzz campaigns run
on it or on the test profile, which checks overflow too: they found the overflows fixed under
[R4](#r4) (deadlines, a DCS read position, the S3 TX queue address, pagemap). Release keeps
overflow checks off: on a loaded host the CPU time of 10 emulated seconds on the Core2 and
CoreS3 did not differ beyond the run-to-run noise (±30 %), but a check left in release turns a
wrong value into a dead emulator, which the robustness rule forbids; the checked profile, the
property tests in `cargo test` and a checked suite run before delivery are the guard.

### R19

**NAT TCP fidelity.** Partial overlaps and out-of-order segments are dropped whole, the 300 ms
retransmit never backs off or gives up, a full table drops SYNs silently
(`world/src/net/nat.rs:161-170,196-200,264-268`). Affects throughput proofs against the host
network, not the closed-mode world servers.
Test: a segment overlapping 10 bytes with 10 new ones is taken; retransmits back off.

**Status (WP5): documented, not changed.** The README's known discrepancies and
[world.md](../world.md#modelled-faithfully-approximated-faked) state the relay's simplifications;
the closed world's servers sit behind the same relay, so they shape throughput proofs as well.

### R20

**Code that nothing builds.** The WASM block backend (`xtensa-lx7/src/jit/wasm*.rs` and
`wasm_tests/`, about 9k lines) compiles only for `wasm32`, which no script or CI job builds; it
cannot be trusted and costs review time. Build it in CI or remove it.

**Status (WP5): closed.** Nothing used it (no feature, script, CI job or page glue); the backend, its
tests, the census and its hooks in the block cache (the interior-alias lookup, the region
memo, the chain bridge, the event deadline) were removed, the last tree with them is `fb11efbc`
([jit.md](../jit.md#where-the-code-is)). The other `wasm32` branches (the quantum and host
time in `esp-soc`, `TlbEntry::span` in `emu-core`) remain; nothing builds them either.
