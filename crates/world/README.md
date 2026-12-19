# world

What is around the emulated device ([docs/world.md](../../docs/world.md)): the access points
and the radio medium the WiFi MAC hears (`wifi/`, `radio.rs`), the network behind them with
DHCP, DNS, NTP, virtual servers and the NAT to the host (`net/`, recorded and replayed by
`net/boundary.rs`), BLE peers and a central (`ble.rs`, `ble/link.rs`), a Bluetooth Classic phone
(`bt/`), the surroundings sensors measure (`ambient.rs`), and the seed, epoch and random streams
everything is derived from (`clock.rs`). A SoC sees only the `Air`, `BleAir` and `BtAir` seams.

## Correctness

Evidence by [level](../../docs/audit/evidence.md#levels):

- E5 (partial): the access point profiles against MicroStation's capture of a real Keenetic
  router ([world.md](../../docs/world.md#validation-case-microstations-full-ring)). The MediaTek
  profiles reproduce its fall per frame (MCS 0, then single frames at 6 and 1 Mbit/s) and its
  give-ups one frame at a time, not when the first frame is given up or how fast the rate
  climbs back ([MediaTek's MAC and firmware](../../docs/world.md#mediateks-mac-and-firmware)).
- E4: 159 proofs reach WiFi setup, 12 check traffic (uplink, downlink, roaming), 21 BLE, the
  Atom Echo's BR/EDR proofs.
- E3: 130 tests; BLE channel selection #1 and #2 against the Core specification's sample data;
  NAT tests over real loopback with wall-clock deadlines (may flake under load).
- E1: 52 guesses in the code (profiles 13, medium 12, station 9, ...), listed in the README's
  known discrepancies.
- Gaps: malformed PDUs from the device can panic the world (an empty BLE channel map, a short
  LMP payload); the central's anchors after 65,536 events; unbounded queues; TCP drops partial
  overlaps ([R4](../../docs/audit/risks.md#r4), [R13](../../docs/audit/risks.md#r13),
  [R15](../../docs/audit/risks.md#r15), [R19](../../docs/audit/risks.md#r19)).
