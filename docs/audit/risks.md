# Audit risk register

Phase 1 (2026-12-19, `c56f1c93`). Ranked by how much a failure would mislead users or the
project and how likely it is, against how weak the current [evidence](evidence.md) is. Each
entry: why it matters, the evidence (file:line at this commit; "verified" where phase 1 ran it),
and how to test it. The [plan](plan.md) assigns them to work packages. Close an entry by
linking the test that now covers it.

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

Status (WP2): re-ranked medium. `.github/workflows/nightly.yml` runs lockstep with eager device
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

Status (WP2): closed for what QEMU models; open for the rest. `tests/qemu_diff.rs` of both CPU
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

**Sub-word writes to registers go through their read side effects.** C3 (`bus.rs:268`), C5
(`:335`), C6 (`:309`), P4 (`:327`), S31 (`:295`) and the ESP32 (`bus.rs:968,980`) read the word
through the device, merge the byte and write the word back: an `sb` to a UART FIFO
(`esp-periph/src/uart.rs:132`), USB Serial/JTAG EP1 or I2C RX pops a byte, and pending W1C bits
read back are written back. The S3 raises a store fault instead (`esp32s3/src/bus.rs:842-848`).
Test: per SoC, two RX bytes queued, a byte store to the FIFO register, RX count must stay 2;
decide the policy from the TRMs and implement it once.

### R7

**Timer semantics differ between the shared IP and the ESP32.** The shared TIMG
(`esp-periph/src/timg.rs:31`) never fires an alarm at or behind the count (until the 54-bit
counter wraps) and keeps ALARM_EN under autoreload (`:36-41`); the ESP32's (`esp32/src/timg.rs:27-41`)
fires at once, clears ALARM_EN and takes divider 1 as 2. SYSTIMER's periodic mode computes
`now - elapsed % period` with a u64 `wrapping_sub`, which underflows after a backwards
COUNTER_LOAD (`systimer.rs:134-137,179`); `timg.rs:100` multiplies `steps * div` unchecked.
Test: alarm = count = 0 with ALARM_EN on S3, C3, C6 and ESP32; autoreload firing twice; a
periodic comparator after loading the counter backwards (debug build); expected values from the
TRMs.

### R8

**Unmodelled registers answer silently.** An unmodelled block reads back what was written
(`esp-periph/src/mmio.rs:84,101`), on the ESP32 it reads 0 (`esp32/src/periph.rs:693-699`).
Verified: one boot per SoC touches 119 (Tab5) to 1012 (S31 Korvo-1) distinct unmodelled
registers (first access each, `--log-periph`); among them the S31's RTC_WDT (its watchdog never
bites) and TSENS, the C6's and C5's modem blocks. `--log-periph` does not see offsets a
modelled device sends to its own `RegRam` fallback (TIMG, GDMA, GPIO, UART, CLIC).
Test: the census of [plan WP1](plan.md#wp1-register-truth-and-unmodelled-accesses) over all
proofs, ranked by proofs touching each register and whether its value steers a branch.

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

Status (WP2): re-ranked low. A store into the running Xtensa block ends the block after it in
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

Status: **closed** (WP5). Every request must name the server by an IP address, `localhost` or a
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

### R16

**Architecture rules broken.** `crates/soc/esp32s3/src/board/` holds four board models (one with
its own CO5300 panel) and the S3 bus starts with `Atech14` (`esp32s3/src/bus.rs:178`);
`crates/soc/esp32c6/src/board.rs` another. The world depends on `esp-periph` for crypto
(`world/Cargo.toml:11`). `esp32p4`, `esp32s31` depend on `esp32c5`, `esp32c6` for shared IP
(CLIC, AHB/AXI DMA, BLE); the I2S DMA pump exists in five copies that already differ.
Test: CI checks that `crates/soc/*/src` names no board and `board-kit`/`web` no device; move the
board models to `devices/` and the shared IP to `esp-periph`.

Status (WP5): board models closed, shared IP remaining. The four S3 boards, the C6 one, the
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

**Caches are timing models only.** Memory is always coherent (`esp32s3/src/approximate_cache.rs:1-5`),
the GDMA's FIFO prefetch is not modelled: firmware that forgets a cache write-back or
invalidate around DMA works here and fails on silicon. A user-facing fidelity gap rather than a
bug; document it in the README's known discrepancies.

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

Status (WP5): closed. Nothing used it (no feature, script, CI job or page glue); the backend, its
tests, the census and its hooks in the block cache (the interior-alias lookup, the region
memo, the chain bridge, the event deadline) were removed, the last tree with them is `fb11efbc`
([jit.md](../jit.md#where-the-code-is)). The other `wasm32` branches (the quantum and host
time in `esp-soc`, `TlbEntry::span` in `emu-core`) remain; nothing builds them either.
