# The world around the device

`crates/world` models what is around the emulated device: access points that behave like real
ones at the 802.11 MAC level, a radio medium, the network behind the access points, BLE peers
and a central, a Bluetooth phone, and the physical quantities sensor chips read. All of it can
be scripted, runs the same way every time for a given seed, and can be changed live from the
page. Values marked **guess** are not backed by a source; they are listed in the crate's [known
discrepancies](../../crates/world/README.md#known-discrepancies).

## Principles

- **Model mechanisms, not measurements.** An access point is a set of mechanisms (queues,
  aggregation, rate control, retries, power-save buffering) whose parameters come from a named
  implementation. Field measurements, the MicroStation ones included, are validation cases.
- **Emulated time only.** The world never reads the wall clock. Wall time enters only through
  the real-network NAT, and tests do not use it.

## Where it lives

```mermaid
flowchart LR
  subgraph soc["SoC model (crates/soc, esp-soc)"]
    mac["WiFi MAC adapter"]
    blec["BLE controller<br/>(the chip's own or --ble)"]
    btc["BR/EDR core (ESP32)"]
  end
  subgraph world["crates/world"]
    sta["wifi::Station"]
    air["radio::Medium<br/>positions, walls, path loss,<br/>noise, interferers"]
    aps["access points<br/>profiles, rate control"]
    peers["ble: peers, central"]
    phone["bt: phone"]
    net["net::VirtualNet<br/>DHCP, DNS, NTP, ping"]
    eps["world's servers<br/>10.0.2.100-104"]
    nat["net::nat"]
    bnd["net::boundary"]
    amb["ambient"]
  end
  host["host's network"]
  board["board's sensor parts"]
  mac -- Air --> sta
  blec -- BleAir --> sta
  btc -- BtAir --> sta
  sta --- air
  air --- aps
  air --- peers
  air --- phone
  aps --> net
  net --> eps
  net --> nat
  nat --> bnd
  bnd -- "live, --record, --replay" --> host
  amb -- "machine, 50 ms" --> board
```

The world knows no SoC, chip or board. `wifi::Station` implements the three seams a SoC model
sees: `Air` for the WiFi MAC ([the station](wifi.md)), `BleAir` and `BtAir` for the
Bluetooth controllers ([BLE and Bluetooth](bluetooth.md)). Behind them are [the access
points](ap.md) with [their rate control](rate-control.md), [the radio
medium](radio.md) and [the network](network.md). `clock.rs` holds the seed, the
random streams and the epoch; m5emu builds the world from `--wifi`, `--seed`, `--epoch` and
`--script`.

## Time model

- **One clock.** World time is emulated µs, derived from the SoC's cycle count. The bus calls
  `advance_to(now)` from its tick, and the world's `next_event_us()` joins the board's next
  deadline in the bus's tick budget, so a frame lands at its due µs.
- **Continuous state is closed-form.** Positions, ramps and movement are functions of t,
  evaluated when needed: when a frame is sent, a sensor is read or the page asks. Nothing is
  stepped.
- **Pay for what happens.** The world is event-driven: an idle world costs one comparison per
  scheduling round, a busy one a little work per PPDU. Other BSSs and microwave ovens are
  busy-time processes, sampled when the access point or the station contends for the medium.
- **`--fast` changes nothing in the world**: it only stops pacing emulated time to the wall
  clock. It matters for the NAT, whose peers answer in wall time, so deterministic tests use
  the world's own servers ([network.md](network.md)).

## Determinism and the real-network boundary

A run is a function of the firmware, the flash and card images, the seed, the epoch, the
scenario and the **boundary log**. The host's clock, entropy and network reach the guest only
through the named boundaries below. Each one stamps what it hands in with the emulated µs it
takes effect at, which makes a live session recordable and replayable.

The seed feeds the world's random streams, SplitMix64 over (seed, entity, purpose), so adding a
BLE peer does not change WiFi losses, and every chip's hardware RNG (the `soc-rng` stream,
continued across chip resets), which alone can change control flow offline: in a TCP stack, in
TLS, in MicroPython's hashing. The epoch sets the RTC (the board's `rtc` command) and is what
NTP answers from. Floating point is deterministic per binary; traces may differ by an ulp
across libm implementations.

**Boundaries:**

1. **Real network**: the NAT relay, the host resolver and the Ethernet relay. Host threads do
   socket work in wall time. What they produce enters the world only at the next network poll,
   a fixed emulated period, as an event (`net/boundary.rs`).
2. **Live input**: page, API, camera, microphone, applied at the next emulated µs and recorded
   with the cycle it was applied at.
3. **Epoch**: the host clock when the run starts, unless `--epoch` fixes it.

**Modes:**

- **Closed** (`--no-internet`, `--seed`, `--epoch`): no boundary is open, and the run repeats
  bit for bit, `--fast` included. CI and the world's tests use this mode.
- **Live**: the seed is drawn at random and printed; `--record FILE` writes the seed, the epoch
  and every boundary event.
- **Replay** (`--replay FILE`): the NAT opens no sockets. It plays the recorded events back at
  their emulated µs and compares what the guest sends per flow with the recording; on the first
  difference it reports the µs and the flow and closes the network. TLS replays too, because
  the guest's randomness comes from the recorded seed.

## Captures

`m5emu --pcap FILE` writes the air and the emulated networks for Wireshark (`capture.rs`);
`python3 scripts/pcap-check.py` has tshark judge the captures of proofs.

## Scenarios and live control

One syntax serves `--script` (`<seconds> world <command>`), the page and the API
(`{"t":"world","cmd":...}`, [api/openapi.yaml](../../api/openapi.yaml)). The first command puts the
access point at the origin and the device 2 m east on the radio medium; until then the link is
the fixed one of `--wifi`. The commands are documented where they are parsed:
`Station::command` (`wifi/station.rs`), `ble.rs`, `bt/mod.rs` and `ambient.rs`.
