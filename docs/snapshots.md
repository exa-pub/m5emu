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

m5emu has both. A (`--branches`) came first: a forked child holds exactly its parent's state,
so it is exact by construction, and it is what saves the boot within one run of the suite. B
([below](#serialized-snapshots)) adds reuse across processes; its risk was a field a
serializer misses, which does not fail but makes the loaded run drift later. A derive that
visits every field (`emu-snap`) turns that into a compile error, and the same test as A's
(byte-identical runs) holds it to account on every SoC.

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

## Serialized snapshots

```sh
m5emu --device core2-v1.0 --no-web --fast --no-internet --seed 1 --epoch 1767225600 \
      --seconds 8 --save-snapshot 3:boot.snap fw.bin       # saves at 3 s and goes on to 8 s
m5emu --device core2-v1.0 --no-web --fast --no-internet --seconds 8 \
      --load-snapshot boot.snap --script input.txt fw.bin  # starts at 3 s
```

- **Where.** `--save-snapshot [SECONDS:]FILE` pauses at the first round boundary from that time
  on, as a branch point does (`Machine::pause_at`), saves, and the run goes on unchanged;
  without SECONDS it saves at `--seconds`. Like a branch, a loaded run repeats the uninterrupted
  run with its script when the script acts only after the snapshot (an earlier action is
  refused); without `--script` the saved script goes on.
- **What.** Every field of every model, by `#[derive(Snap)]` ([crates/core/emu-snap](../crates/core/emu-snap/src/lib.rs)):
  the machine is built as always (device, firmware, ROM, options), then each part is loaded
  over in place, so the shared parts behind `Arc<Mutex<…>>` and the trait objects of the board
  keep the graph the build made. The board's part traits, `BoardModel`, `Coprocessor`,
  `CostModel` and `Wiring` have `Snap` as a supertrait: a model without it does not compile.
  Not saved: decoded and compiled code and the software TLBs (caches, emptied on load and
  rebuilt), the run's options (`DebugFlags`, stubs, observers) and the host side (web server,
  real-time pacing).
- **Who may load it.** The header names the build (version and a digest of the executable), the
  device, ROM, firmware and co-processor images, seed, epoch, MAC, access point, timing model,
  card and the environment variables that change how the machine computes
  ([CONTRIBUTING](../CONTRIBUTING.md#determinism)); a load that differs in any is refused with
  what differs. A load takes the saved seed and
  epoch when the options name none. Each structure starts with a tag of its name and fields, so
  a file that does not fit fails at the first one.
- **Refused.** The host's network: a NAT flow to it holds a socket (`--no-internet`, or save
  before the firmware connects); `--record`, `--replay`; files written in place (`--flash`,
  `--sd FILE`); saving with `--branches` (loading with it works: the trunk starts at the
  snapshot). The world's own access point, network, endpoints, air and BLE peers are saved.
- **Every SoC.** `crates/m5emu/tests/snapshot.rs` saves each image at half the time before its
  first input, 1 ms before it and at a seeded random time of the run, checks that saving changed
  nothing, that two processes saving at the same time write the same file, and that the loaded
  run ends byte for byte as the uninterrupted one (console and log after the point, `--debug air`,
  every core's registers, screen). `scripts/regress.py --twice snapshot` does the same for every
  proof at a seeded random time ([CONTRIBUTING](../CONTRIBUTING.md#determinism)); its first run
  found the gaps that are fixed now (an Xtensa block cut short lost its place in the emptied block
  cache, a NAT flow could not be made on load, a host address in the board kit). Identical,
  December 2026: the ESP32 (Core2, UIFlow 1), the S3 (SenseCAP Watcher), the C3 (Xmini-C3), the C6 (ESP32-C6-Touch-LCD-1.54), the C5 (ESP32-C5-Touch-LCD-1.69), the P4 v3 (P4X Function EV), the S31 (Function CoreBoard) and the P4 with a C6 co-processor (ESP32-P4-WIFI6-Touch-LCD-4B), three points each; `--twice snapshot`: all 480 proofs.
- **Cost.** A file is 1–48 MB, most near 10 (memories run-length coded); building the machine and loading it
  takes about 0.1 s.

### In the regression suite

`regress.py --snapshots DIR` keeps each firmware's boot in DIR, named by the m5emu binary's
digest, the device, the images and the options, saved 1 ms before the group's first input or
end. A later run of the same binary loads it and emulates only the rest; a proof's log is its
run's followed by the boot's. A new binary saves anew (old files are not removed; a file per
proof firmware). The whole suite (408 proofs, 18 December 2026, `-j 4`, on an 8-core host
shared with other builds at a load of 9 to 24, so the spread is wide):

| run | wall | sum of the runs |
|---|---|---|
| without `--snapshots` | 1813 s | 7414 s |
| `--snapshots`, empty directory (400 proofs from 393 boots saved in the run) | 1655 s | 6580 s |
| `--snapshots` again, same binary | 408 s | 1528 s |

All passed each time. The directory took 3.9 GB. What remains of a warm run is the proofs'
scripted input after their boots and building and loading 400 machines. It pays when the binary
stays the same: goldens, scripts and new proofs of a proven firmware; any change to the emulator
boots everything again.
