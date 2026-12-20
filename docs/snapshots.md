# Booting once: branches and snapshots

Most of a firmware run's emulated time is the boot (mask ROM, bootloader, FreeRTOS, display and
radio), and runs of the same firmware that differ only in their input would repeat it. m5emu
boots once and runs every scenario from there, in two ways:

- **Branches** (`--branches`): boot once to a point, then `fork()` the process for every
  scenario. Copy-on-write makes the copy cheap and complete: every core, memory, compiled block,
  peripheral, chip, board part and world model is in it without any of them knowing, so a branch
  is exact by construction. This saves the boot within one run.
- **Serialized snapshots** (`--save-snapshot`, `--load-snapshot`): the whole machine in a
  versioned file, loaded later in another process. This saves the boot across runs, as long as
  the binary stays the same.

```mermaid
flowchart LR
    boot["Trunk boots once,<br/>no script"] --> pause["pause_at: first round<br/>boundary after the point"]
    pause -->|"fork"| b1["Branch: loads its script,<br/>runs to its end"]
    pause -->|"fork"| b2["Branch"]
    pause -->|"runs on"| pause2["Next branch point"]
    pause2 -->|"fork"| b3["Branch"]
    pause -.->|"save-snapshot"| file[("Snapshot file:<br/>header and every field")]
    file -.->|"load-snapshot into a machine<br/>built the same way"| run["Run goes on from there"]
```

## Exactness: where the trunk pauses

Each branch, and each run loaded from a snapshot, ends byte for byte as the uninterrupted run
with the same script. `Machine::pause_at` makes `run` return at the first scheduling-round
boundary at or after a bus cycle. Unlike `max_cycles` it shortens no round: a round's length
decides how two cores interleave and when device time is flushed, so a shortened round would
change everything after it. An uninterrupted run shortens a round only at a scripted action and
at its end, so the trunk, which runs without a script, has the uninterrupted run's rounds up to
the first action. A branch leaves it 1 ms (`MARGIN_MS` in `crates/m5emu/src/branch.rs`) before
its first action or its end, far more than one round. A branch point that would be past an
action is refused, never approximated.

A pause does not drain the console, and the resumed run continues the paused run's scheduling
count, so two consoles printing at once interleave as they would have. Re-entering `run`
re-derives nothing that changes state: no block is recompiled.

A change to the run loop or the scheduler (`Machine::run`, `pause_at`) is checked with
`crates/m5emu/tests/branch.rs`, which runs each image once on its own and once as branches
leaving at several points, and compares console, log, registers and screenshot byte for byte.

## Branches

The scenarios file holds one branch per line (format in `crates/m5emu/src/branch.rs`):

```sh
m5emu --device dial --no-web --no-internet --branches scenarios.jsonl --branch-jobs 4 fw.bin
```

With `-` the trunk reads them from stdin, so a tool can keep a booted trunk waiting and send it
one scenario after another. A trunk refuses what its children would share (threads, sockets,
files written in place) and the options that are per branch (`check_options`); before each fork
it checks that it has one thread.

`scripts/regress.py` runs the proofs of one device, firmware and options as a trunk with a branch
per proof, each leaving before its first input or its end, or at its `boot`.

## Serialized snapshots

```sh
m5emu --device core2-v1.0 --no-web --no-internet --seconds 8 --save-snapshot 3:boot.snap fw.bin
m5emu --device core2-v1.0 --no-web --no-internet --seconds 8 --load-snapshot boot.snap --script in.txt fw.bin
```

- **Where.** `--save-snapshot [SECONDS:]FILE` pauses as a branch point does, saves, and the run
  goes on unchanged; without SECONDS it saves at `--seconds`. A loaded run repeats the
  uninterrupted run when its script acts only after the snapshot (an earlier action is refused).
  A load takes the saved seed and epoch when the options name none.
- **What.** Every field of every model, by `#[derive(emu_snap::Snap)]`
  ([emu-snap](../crates/core/emu-snap)). The machine is built as always, then each part is loaded
  over in place, so the shared parts and the board's trait objects keep the graph the build
  made. The board's traits have `Snap` as a supertrait: a model without it does not compile. A
  new field is saved unless it is `#[snap(skip)]`, which is for caches rebuilt on load (decoded
  and compiled code, the software TLBs), the run's options and the host side.
- **Who may load it.** The header names the build, the device, the images, and every option and
  environment variable that changes how the machine computes
  ([CONTRIBUTING](../CONTRIBUTING.md#determinism)); a load that differs in any is refused with
  what differs. Each structure starts with a tag of its name and fields, so a file that does not
  fit fails at the first one.
- **Refused.** A NAT flow to the host's network, which holds a socket (`--no-internet`, or save
  before the firmware connects); `--record`, `--replay`; files written in place; saving with
  `--branches` (loading with it works). The world's own access point, network and peers are
  saved.

A change to the models or the scheduler is checked with `crates/m5emu/tests/snapshot.rs` (each
image saved at three points, loaded runs compared byte for byte with the uninterrupted one) and
`regress.py --twice snapshot`. `regress.py --snapshots DIR` keeps each firmware's boot in DIR,
named by the binary's digest, device, images and options; a later run of the same binary loads
it and emulates only the rest.
