# world

What is around the emulated device ([docs/world.md](../../docs/world.md)): the access points
and the radio medium the WiFi MAC hears (`wifi/`, `radio.rs`), the network behind them with
DHCP, DNS, NTP, virtual servers and the NAT to the host (`net/`, recorded and replayed by
`net/boundary.rs`), BLE peers and a central (`ble.rs`, `ble/link.rs`), a Bluetooth Classic phone
(`bt/`), the surroundings sensors measure (`ambient.rs`), and the seed, epoch and random streams
everything is derived from (`clock.rs`). A SoC sees only the `Air`, `BleAir` and `BtAir` seams.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E5 (partial): the access point profiles against MicroStation's capture of a real Keenetic
  router ([world.md](../../docs/world.md#validation-case-microstations-full-ring)). The MediaTek
  profiles reproduce its fall per frame (MCS 0, then single frames at 6 and 1 Mbit/s) and its
  give-ups one frame at a time, not when the first frame is given up or how fast the rate
  climbs back ([MediaTek's MAC and firmware](../../docs/world.md#mediateks-mac-and-firmware)).
- E4: 159 proofs reach WiFi setup, 12 check traffic (uplink, downlink, roaming), 21 BLE, the
  Atom Echo's BR/EDR proofs.
- E3: 145 tests; BLE channel selection #1 and #2 against the Core specification's sample data;
  NAT tests over real loopback with wall-clock deadlines (may flake under load).
- E3: `tests/fuzz.rs`, property tests (proptest) that every frame the device can send into the
  access point, its network, the BLE peers and central and the BR/EDR phone is taken without a
  panic (60,000 cases a property with overflow checks; it found a short L2CAP frame); BLE links
  past the event counter's wrap and through a channel map update (`ble/link.rs` tests).
- E1: 62 lines of the code name a guess (profiles 15, medium 12, station 9, rate 8, ...), listed
  in the README's known discrepancies.
- Long runs (manual): five emulated minutes per SoC (`scripts/soak.py`) with the access
  point's queues bounded ([R15](../../docs/audit/risks.md#r15)); flows to the world's own
  servers survive a snapshot (`nat::tests`).
- Gaps: the TCP relay's simplifications
  ([R19](../../docs/audit/risks.md#r19), the README's known discrepancies); no PHY update or
  encryption procedure in the world's BLE links.
