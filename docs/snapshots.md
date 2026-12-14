# Booting once: branches and snapshots

Most of a firmware run's emulated time is the boot: the mask ROM, the bootloader, FreeRTOS, the
display and the radio coming up. Runs of the same firmware that differ only in their input
(the proofs of `scripts/regress.py`, an agent trying a script again and again) repeat it, and
the emulator is CPU-bound. This note says how m5emu boots once and runs every scenario from
there, and why it does it that way.

## The choice

Two designs were weighed:

- **A, fork-based branches**: boot once to a point, then `fork()` the process for every
  scenario. Copy-on-write makes the copy cheap and complete: every core, memory, compiled
  block, peripheral, chip, board part and world model is in it without any of them knowing.
- **B, serialized snapshots**: save the whole machine to a versioned file and load it later,
  in another process or on another day, or from the page.

m5emu has A (`--branches`). B is not built; its plan is below. The reasons, from the code:

- The state of a running machine is spread over hundreds of structures in every crate: the
  cores and their code caches (`crates/core`), the SoC buses and peripherals (`crates/soc`, a
  few thousand fields), the chips (`crates/chips`), the board's parts behind `Box<dyn …>`
  (`crates/board-kit`), the device wiring (`devices/`), the world (`crates/world`: access point,
  station, NAT, seeded random streams) and a co-processor's whole second machine. A snapshot
  must name every field of all of them, and a field it misses does not fail: the restored run
  only drifts, later, somewhere else. Every model added afterwards — several agents add them
  every day — would need its serializer too.
- A forked child holds exactly the state of its parent, so it is exact by construction. The
  only thing to get right is the point where the parent stops (next section), and that is one
  small change in `Machine::run`.
- The gain that matters now — not repeating the boot within one test run — is A's. What B
  adds is reuse across processes, and for most users of the regression suite the emulator
  binary changes between two runs anyway (a snapshot of one build cannot be trusted by the
  next), so a cache keyed by the build would rarely hit.

## Exactness: where the trunk pauses

`Machine::pause_at` makes `run` return at the first scheduling-round boundary at or after a
bus cycle. Unlike `max_cycles` it shortens no round: a round's length decides how two cores
interleave and when device time is flushed, so a shortened round would change everything
after it. An uninterrupted run shortens a round only at a scripted action (an idle chunk, or
on the ESP32 and S3 the approximate-timing quantum, ends at the action's cycle) and at its end.
So the trunk, which runs without a script, has the uninterrupted run's rounds up to the first
action; a branch leaves it 1 ms (`MARGIN_MS` in `crates/m5emu/src/branch.rs`) before its first
action or its end, far more than one round (a few hundred cycles), and the child loads its
script there. A branch point that would be past an action is refused, never approximated.

Two details keep the output byte-identical too: a pause does not drain the console, and the
resumed run continues the paused run's scheduling count, so the console is drained at the
same steps (two consoles printing at once interleave by these drains). Re-entering `run`
re-derives nothing that changes state: the boundary set of the code cache is the same, so no
block is recompiled.

The check is `crates/m5emu/tests/branch.rs`: each image runs once on its own and once as four
branches (leaving at a quarter, a half, three quarters of the time before the first input and
at the default point), and stdout (the console), stderr (emulator log, `--debug air` trace and
every core's registers from `--dump-regs`) and the screenshot must be byte-identical:

```sh
M5EMU_ROM=$PWD/rom M5EMU_BRANCH='core2-v1.0:fw.bin;dial:dial.bin@knob.txt;esp32-p4-wifi6-touch-lcd-4b:p4.bin+c6.bin' \
    cargo test --profile fast -p m5emu --test branch -- --ignored --nocapture
```

Results (December 2026, 6 s per run; 12 s for the Dial with its knob turn at 8 s): identical
on the ESP32 (Core2 factory test), the S3 (Dial, UIFlow2 with a scripted knob turn), the C5
(ESP32-C5-Touch-LCD-1.69 factory), the P4 v3 (P4X Function EV board, xiaozhi), the P4 with an
ESP32-C6 co-processor (ESP32-P4-WIFI6-Touch-LCD-4B, ESP-Hosted) and the P4 with an ESP32-C5
co-processor (WTP4C5MP07S). The whole regression suite run with `--branch always`, which forks
every proof 1 ms before its end or its first input, passes against the same goldens, and its
90 logs and screenshots are identical to those of the same suite run with `--branch never`.

## Using it

```sh
m5emu --device dial --no-web --fast --no-internet --seed 1 --epoch 1767225600 \
      --branches scenarios.jsonl --branch-jobs 4 firmware.bin
```

`scenarios.jsonl` holds one branch per line:

```json
{"name":"knob","seconds":12,"script":"knob.txt","screenshot":"knob.png","stdout":"knob.out","stderr":"knob.err"}
{"name":"idle","seconds":15,"stdout":"idle.out","stderr":"idle.err","at":7.5}
```

- `seconds` is the branch's end, `stdout` and `stderr` its output. Each file starts with what
  the trunk printed before the branch point, so it is what the uninterrupted run would print.
- `script` and `screenshot` are what `--script` and `--screenshot` are to a single run.
- `at` (seconds) is where the branch leaves the trunk; by default 1 ms before the script's first
  action, or before the end.
- Lines are read one at a time and the trunk only runs forward, so they come in the order they
  leave it. `-` reads them from stdin: a tool can keep a booted trunk waiting and send it one
  scenario after another (give them all the same `at`).
- `--branch-jobs N` is how many processes run at once, the trunk counted while it still runs.
  The trunk reports each branch's end on its stderr (`[branch] knob: exit 0`) and exits non-zero
  when one failed.

A trunk cannot share what a child would share with it: the web UI and the host's network
(threads and sockets), `--record` / `--replay`, `--flash` and `--sd FILE` (files written in
place) are refused, and so are `--seconds`, `--script` and `--screenshot`, which are per branch.
Before each fork the trunk checks that it has one thread.

## In the regression suite

`scripts/regress.py` groups the proofs by device, firmware and options. A group of more than
one proof runs as one trunk with a branch per proof (`--branch never` runs every proof on its
own, `--branch always` branches even a firmware's only proof). A proof leaves the trunk before
its first input or its end; `boot` (seconds) in its `[[firmware.proof]]` moves that point
earlier. A group takes one of the `-j` slots and runs its branches one after the other
(`--branch-jobs 1`), so no slot waits idle while the trunk boots; slots that no other run
wants go to the branches.

The suite of December 2026 has its proofs on as many different (device, firmware, options), so
it boots nothing twice and its time does not change. Measured with `-j 4` on the 90 proofs of
14 December, on an 8-core host shared with other builds (load 8 to 13, so the spread between
runs of the same work is some 15 %):

| run | wall | sum of the runs |
|---|---|---|
| before (no branches) | 486 s | 1801 s |
| after, `--branch auto` (no group to branch) | 458 s | 1691 s |
| after, `--branch always` (every proof forked from its own trunk) | 507 s | 1845 s |
| after, `--branch never` | 564 s | 2123 s |
The gain is in proofs to come: a second scenario of a firmware that is already proven costs
only its time after the boot. Four scripted scenarios of the Dial's UIFlow2 (12 s each, knob
turns from 8 s on), on an 8-core host shared with other work:

| how | emulated | wall | CPU |
|---|---|---|---|
| four runs at once | 48 s | 9–12 s | 30–32 s |
| four branches, one after the other (`--branch-jobs 1`) | 24 s | 13 s | 12.5 s |
| four branches at once (`--branch-jobs 4`) | 24 s | 11 s | 14 s |

The suite is limited by its `-j` slots, so the CPU time is what it saves.

## Serialized snapshots: the plan

What B would add is reuse across processes: a booted state on disk that later runs, other
machines or the page start from (`--save-snapshot-at T FILE`, `--from-snapshot FILE`). It is
worth building when that reuse is wanted; the order that keeps it reviewable and safe:

1. A `Snapshot` trait in `emu-core` (write to and read from a byte stream with a version per
   structure) and a derive for plain structures; `Machine` writes a header (format version,
   emulator build, SoC, device id, the firmware's SHA-256 and the options) and refuses a file
   whose header does not match.
2. The cores and memories, then each SoC's bus and peripherals, one SoC at a time; compiled code
   is not saved (the code cache starts empty, which the JIT's lockstep test shows to be exact).
3. The board kit's part traits get the trait as a supertrait, so every chip must implement it;
   the world (access point, station, NAT state without host sockets, random streams).
4. The test is this note's branch test with a snapshot in place of the fork: run to T, save,
   load into a fresh process, continue, compare byte for byte. It runs for every SoC.
5. Then a boot cache in `regress.py` keyed by the header, and the page's download and upload.

Until then a trunk read from stdin is the way to keep a booted machine around within a session.
