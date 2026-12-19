# The CPUs against an independent oracle (WP2)

Phase 2 of the audit, work package 2 ([plan](plan.md#wp2-cpu-and-jit-against-an-independent-oracle)):
the Xtensa and RISC-V cores checked against Espressif's QEMU, their decoders against binutils,
and the JIT against both and against edge cases of its own. Results at the end; the risk
entries are [R2](risks.md#r2), [R3](risks.md#r3) and [R10](risks.md#r10).

## The oracles, pinned

- **QEMU**: espressif/qemu release
  [`esp-develop-9.2.2-20261109`](https://github.com/espressif/qemu/releases/tag/esp-develop-9.2.2-20261109)
  (source tag commit `d671194196679aed9aa97a7bc1f4aa99ba01dd7c`), the x86-64 Linux binaries
  `qemu-xtensa-softmmu-…` (sha256 `fbc3bffa…a815`) and `qemu-riscv32-softmmu-…` (sha256
  `afa59465…64c0`), as the release's checksum file lists them. Its Xtensa cores are Tensilica's
  configuration overlays of the ESP32 and S3 (`target/xtensa/core-esp32*`, also the source of
  binutils' tables), its RISC-V machines `esp32c3` and `esp32p4` Espressif's.
- **binutils**: `xtensa-esp32s3-elf-as/objdump` and `riscv32-esp-elf-as/objdump` of
  esp-14.2.0_20241119 (binutils 2.43.1), from the ESP-IDF v5.5 image
  `espressif/idf@sha256:00e94c6ff8bc1f7bd22b234ff43db3f3056cb33dedac6819df9fbedbcb5c6ebb`.
  The ESP32's objdump gave no usable listing of the fuzz input (it decoded the words in the
  wrong byte order), so the decoder fuzz uses the S3's, whose core instructions are the LX6's
  plus the LX7's; the ESP32's own extras (DFP accelerator, EXPSTATE) are left to the corpus test.

`sh scripts/qemu-oracle.sh setup [DIR]` downloads and checks the QEMU release and writes
launchers into DIR: QEMU runs natively when the host has its libraries, otherwise in the IDF
image on the host's network; the binutils tools always run in the image. `sh
scripts/qemu-oracle.sh test [DIR]` also runs the four tests below; the nightly workflow
(`.github/workflows/nightly.yml`) does that with 300,000 instructions per core.

## The harness

`crates/core/xtensa-lx7/tests/qemu_diff.rs` and `crates/core/riscv-rv32/tests/qemu_diff.rs`
(`#[ignore]`d; `M5EMU_QEMU=DIR`, `QEMU_DIFF_INSNS` per core, `QEMU_DIFF_JOBS` QEMU instances,
`QEMU_DIFF_CPUS`, `QEMU_DIFF_SEED`), on `emu_core::oracle` (a GDB remote-protocol client,
feature `oracle`):

- **Streams.** 24 instructions at most from random architectural state: 90 % sampled encodings
  of every op the decoder knows (so a rare op is as likely as a common one), 10 % random words,
  in a code block surrounded by random bytes; registers point into a data window most of the
  time; on the C3 the later cores' extensions are sampled rarely. QEMU holds the same RAM image;
  each stream writes its code, data and registers into both. A stream ends at a trap, at an
  instruction it may not run, or when it leaves the window of RAM that is made the same again
  after a difference.
- **After every instruction** the interpreter's registers and QEMU's are compared: Xtensa all
  64 ARs, the window, loop and shift registers, PS, the MAC16 accumulator and M registers, the
  F registers (ESP32), EPC/EPS/EXCSAVE 1..7, EXCCAUSE, EXCVADDR, DEPC, VECBASE, CPENABLE,
  MISC, the S3's PIE user registers; RISC-V x1..x31 and pc, and after a trap, a CSR or an FP
  instruction also mstatus, mie, mtvec, mepc, mcause, mtval, mscratch, fcsr and the F registers.
  At the end of a stream every byte either side stored is compared.
- **The same stream** then runs from the same state through the block interpreter and the JIT
  (Xtensa) or `Core::run` with blocks (RISC-V), which must end with the interpreter's registers
  and memory.
- **Census** (RISC-V): every CSR number read once on both sides.
- **Triage.** Each difference is keyed by mnemonic and kind (which side trapped and why, or which
  fields differ) and must match a rule in `triage` (ours, QEMU's, or undocumented, each with its
  source), or the test fails. QEMU failing (a crash) counts as a difference too.

Left out, with the reason in `excluded`: WAITI/WFI and BREAK/EBREAK (they wait or enter the
debugger), SIMCALL, the region-protection TLB writes and the special registers that are time or
debug machinery (CCOUNT, CCOMPARE, INTERRUPT, ICOUNT, IBREAK/DBREAK, DDR); FCR and FSR writes and
FSR reads (rounding modes and flags are not modelled on Xtensa); RFI outside levels 2..7 (it
aborts QEMU); mtvec writes; CSRs outside a list both sides model (the census covers the rest);
on the S3 the FPU and the PIE (QEMU's GDB stub reads the S3's F registers as zero, cannot reach
the 128-bit Q registers, and RUR/WUR of the PIE's user registers abort it); the P4's PIE and
hardware loops (QEMU raises illegal instruction for all of them, `target/riscv/esp_cpu.h`).
Interrupts are not delivered in the streams (INTENABLE and mstatus.MIE stay clear); the JIT edge
tests below cover them against the interpreter.

## Decoder fuzz

`fuzz_decoder_matches_objdump` in both `tests/objdump_diff.rs` (`#[ignore]`d;
`DECODER_FUZZ_WORDS`, default 1,000,000; `DECODER_FUZZ_SEED`): random words assembled as data
(`.byte` for Xtensa, `.insn` for RISC-V with the P4's `-march`) and listed by objdump; every
instruction objdump decodes must decode to the same mnemonic, operands and length, and every
word objdump does not decode must be illegal here. The known exceptions are listed in the test
with their reasons: Xtensa's On-Chip Debug instructions, LITBASE, ERACCESS and WSR.CONFIGID0;
binutils 2.43 has no Zcmt and no cm.mva01s/mvsa01; objdump decodes the RV64 compressed shift
amounts, reserved Zcmp register lists, c.addi16sp 0 and the supervisor instructions, and
refuses FENCE/FENCE.I with non-zero unused fields (which base implementations shall ignore).

## JIT edge tests

`crates/core/xtensa-lx7/tests/jit_edges.rs` (in CI) runs each case three ways, single steps,
interpreted blocks and compiled blocks: a store into the running block, code rewritten between
dispatches (another core, DMA), an instruction straddling two version pages, loops whose body
writes LCOUNT, loops under PS.EXCM, a one-instruction loop body, a load fault, an illegal
instruction and a window overflow in the middle of a block, a timer interrupt arriving inside a
chained loop, and dispatches of one to three instructions resuming inside compiled blocks.
`crates/core/riscv-rv32/tests/jit_edges.rs` runs blocks against the single-step interpreter for
an interrupt line raised between dispatches of linked blocks, code rewritten between dispatches
and an instruction across two version pages. `jit_parity.rs` of both crates keeps its 20,000
random programs.

## Results

The last runs (default seed, `QEMU_DIFF_INSNS=1000000`, 2026-12-19, at the commit that adds
this page). A stream ends at its first difference, so the differences count streams; "this
model" are documented choices of this model, listed below with the rest.

| Core | Instructions | Streams | Mnemonics | Differences | this model | QEMU | undocumented | harness | untriaged |
|---|---|---|---|---|---|---|---|---|---|
| ESP32 | 1,000,011 | 341,599 | 398 | 89,487 | 78,273 | 8,590 | 1,158 | 1,466 | 0 |
| ESP32-S3 | 1,000,010 | 329,567 | 348 | 89,255 | 85,731 | 0 | 1,499 | 2,025 | 0 |
| ESP32-C3 | 1,000,028 | 278,522 | 193 | 28,108 | 0 | 25,749 | 2,251 | 108 | 0 |
| ESP32-P4 | 1,000,008 | 276,864 | 208 | 240,469 | 0 | 233,672 | 949 | 5,848 | 0 |

The blocks and the JIT ended every stream as the interpreter did (a difference there fails the
test). Most of "this model" on the Xtensa cores is an access with no memory behind it
(LoadProhibited here, LoadStorePIFAddrError in QEMU) and reads of the region-protection TLB;
most of QEMU's on the P4 is mcause, which has no CLIC fields there, and the Zcmp/Zcmt and Zcd
encodings QEMU runs as C.FSDSP and friends. Decoder fuzz: 10^6 random words per ISA in the last
run (seed default) and 3·10^6 in an earlier one (seeds 12345 and 99): Xtensa 1,240,849 and
3,721,921 objdump lines, RISC-V 637,003 and 1,911,773 instructions, no difference and no word
decoded that objdump refuses.

Lockstep during this work (eager device time for the RISC-V machines), JIT against
interpreter on real firmware, identical throughout: Core2 v1.3 with factory test 2.2 (140 and
139 million instructions in the ideal and the realistic mode), CoreS3 with UIFlow2 2.5.5 (2,286
and 1,294 million), Kevin C3 (1,600 million), the C5 Touch LCD 1.69 factory image (2,400
million), the P4 Function EV Board chatbot (7,200 million) and the P4 WiFi6 Touch LCD 4B with
its C6 co-processor (7,200 million).

### Bugs found and fixed here

Xtensa (`crates/core/xtensa-lx7`):

- LSIP, SSIP, LSXP and SSXP accessed AR[s] plus the offset; they access AR[s] and then add it
  (post-increment).
- MAC16: the `.hl` and `.lh` forms took the halves the other way round; ACCHI was kept to 8 bits
  instead of bits 39..32 sign-extended (also on WSR.ACCHI).
- The zero-overhead loop went back to LBEG while PS.EXCM was set (in the interpreter, both JIT
  backends and the PIE helpers).
- ENTRY did not check the callee's frame for a window overflow, and checked the window before
  its own illegal cases; ENTRY and RETW ran with PS.EXCM set; RETW whose nearest live frame is
  not the one a0 names was not illegal, and it set PS.CALLINC; CALLn without PS.WOE was illegal;
  RFDE returned to EPC1 when PS.EXCM was clear (both cores have DEPC); XSR.WINDOWBASE wrote
  AR[t] in the new window.
- L32AI, S32RI and S32C1I used the two low address bits.
- FPU: invalid operations gave the x86 default NaN (0xffc00000, printed `-nan`) instead of
  0x7fc00000, and the NaN an operation propagates was the host's choice;
  ROUND/TRUNC/FLOOR/CEIL.S of a NaN gave 0x80000000, UTRUNC.S of a negative value 0; CONST.S
  above 3 gave 0. The x86-64 JIT's inline ADD.S/SUB.S/MUL.S now leave a NaN result to the
  interpreter.
- PS kept writes to its reserved bits; MEMCTL and ATOMCTL kept bits they do not have; WSR/XSR to
  PRID, CONFIGID0/1 and XSR.INTERRUPT were accepted.
- The decoder accepted reserved encodings: the cache instructions (neither core has a cache),
  instructions with non-zero unused fields (the SYNC group, NOP.N, SSR/SSL/SSA8L/SSA8B/SSAI,
  ROTW, IITLB/IDTLB, SRL/SRA/SLL, WAITI, SYSCALL, SIMCALL, RFME), MAC16 forms that do not exist
  (UMUL other than `.aa`, loading forms other than MULA, set register fields), special and user
  registers the cores do not have (illegal now before a window check), RFUE (XEA1); on the
  ESP32, the S3's PIE, SALT/SALTU and user registers. `mv.qr` was missing from the PIE table.
- A store into the running block took effect only at the next block in the block interpreter and
  both JIT backends ([R10](risks.md#r10)); the JIT's budget was not capped to the 16 bits it
  reports.

RISC-V (`crates/core/riscv-rv32`):

- LR, SC and the AMOs did not trap on a misaligned address, and an AMO's access fault was
  reported as a load fault (5) instead of a store/AMO one (7).
- A write to a read-only CSR (numbers 0xC00..0xFFF) was ignored instead of illegal.
- `mstatus` kept every bit written on the C3 and C6, and any MPP value.
- The C3 ran the later cores' Zcb, Zcmp, Zcmt and Zb* instructions, and the A extension (QEMU
  runs that too, so the harness could not see it: the C3 is RV32IMC, and its misa here said so).
- F: every rounding mode but nearest-even (static and dynamic) was ignored, a reserved one was
  not illegal, and OF and UF were never set; an exact zero result of a fused multiply-add was +0
  rounding down where it is -0, and a fused result just below the smallest normal, which double
  precision rounds onto it, was not tiny.
- `c.lui x0` and `c.mv x0` (HINTs) were illegal; several disassembler aliases differed from
  objdump's.

### What is QEMU's

Each with its rule in the tests' `triage`: on Xtensa an RFI outside levels 2..7 aborts QEMU;
RECIP0.S and RSQRT0.S have no translator (illegal); RUR/WUR of the ESP32's F64R/F64S do nothing;
S32C1I faults under its reset ATOMCTL; RET/RETW with a non-zero `s` field check a window for that
register; on the S3 its GDB stub cannot read the F or Q registers and RUR/WUR of the PIE's user
registers abort it. On RISC-V `misa` reads ACDFHIMSU; the C3 machine runs A, F, D, Zb*, Zcb, Zcmp
and other generic-CPU encodings; the P4 machine runs C.FLD/C.FSD/C.FLDSP/C.FSDSP in the Zcd,
Zcmp and Zcmt space although it turns Zcd off; a misaligned AMO is reported as a load
misalignment (4); an SC without a reservation skips the alignment check; mepc keeps bit 0; a
write of mtvec with a reserved mode is dropped; mie drops the N extension's enables; mcause has
no CLIC fields; cm.* with a reserved register list run; jvt keeps its mode bits.

### Undocumented, and where this model differs from QEMU by design

An access with no memory behind it: LoadProhibited/StoreProhibited here (ESP-IDF's region
protection), LoadStorePIFAddrError in QEMU's sim machine. VECBASE and EXCCAUSE keep only their
fields here. A write of LEND that ends at the old or new LEND. The region-protection TLB, ATOMCTL
and the ESP32's EXPSTATE and DFP-accelerator instructions are not modelled (README). Unknown
RISC-V CSRs read back what was written (the census counts them).
