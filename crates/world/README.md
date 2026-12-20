# world

What is around the emulated device: access points, the radio medium, the network behind them
and its NAT to the host, BLE peers, a Bluetooth phone and the surroundings sensors measure, all
derived from one seed and epoch. A SoC sees only the `Air`, `BleAir` and `BtAir` seams.
[docs/world/](../../docs/world/README.md) maps the modules and links a page per area.

Tests that should not depend on the host's network can use the world's own servers on the
emulated network (`net/endpoint.rs`): 10.0.2.100 sends without end (TCP; UDP at 10 Mbit/s once it
hears from the device), 10.0.2.101 takes everything, 10.0.2.102 echoes, and 10.0.2.103 answers
`GET /N` over HTTP with N bytes.

## Known discrepancies

- TCP to the host's network, and to the world's servers behind the same relay, goes through a
  small stack of its own ([its simplifications](../../docs/world/network.md#the-nat-to-the-host)):
  throughput is the relay's, not a real path's. Inbound connections to the device are not
  modelled.
- `--record` keeps neither the Ethernet relay's frames nor a cellular modem network's NAT; a replay
  needs the page server on (the default), as the recording had, and ignores input from it.
- WiFi station ([world/wifi.md](../../docs/world/wifi.md)): the link is fixed until the first
  `world` command; a frame whose PLCP word the adapter cannot decode goes at a guessed rate with 7
  tries; a part-full ESP32 ring acknowledges part of an A-MPDU and has no FIFO (not known); the
  other chips take one frame at a time; the channel comes from the station's frames, except on
  the C5; the station never sends A-MPDUs, because the access point declines its block-ack
  agreements.
- WiFi 802.11ax and 5 GHz ([world/wifi.md](../../docs/world/wifi.md#80211ax-and-5-ghz)): HE SU
  only, 20 MHz, one stream, without packet extension, OFDMA, TWT or BSS coloring; the HE access
  point's guard interval and HE Capabilities, the C5's empty HT Control field and the 2.4 GHz
  signal extension counted in 5 GHz are approximations.
- WiFi roaming: 802.11r is FT-PSK over the air only (no FT over the DS, no FT-EAP or SAE), with
  each access point deriving the keys from the passphrase itself.
- Radio medium ([world/radio.md](../../docs/world/radio.md)): the noise figure, the wall
  materials, the adjacent-channel rejection, the shape of the error curve, 20 dBm at both ends and
  the shapes of another BSS's bursts and of a microwave oven's leakage are guesses.
- Power save: the station's receiver is taken to be on all the time, whatever the firmware does to
  the radio.
- Sensors from the world (`world ambient`, `pose`, `battery`): values are sampled every 50 ms while
  they change; a microphone's sensitivity is taken as -26 dBFS at 94 dB SPL.
- WiFi access point profiles ([world/ap-profiles.md](../../docs/world/ap-profiles.md)):
  - `openwrt-ath9k` runs Minstrel-HT, ath9k's retries and its block-ack window as Linux v6.12 has
    them, with the simplifications listed in
    [world/rate-control.md](../../docs/world/rate-control.md).
  - The Broadcom ones (`consumer-broadcom`, `enterprise`) are guesses throughout: rate stepping,
    retries, queue size, packet lifetime.
  - The MediaTek ones ([MediaTek's MAC and firmware](../../docs/world/mediatek.md)) guess what
    neither the drivers nor the capture show, as marked there. Against MicroStation's capture of
    the real router the model stays at legacy rates longer after a stalled ring (about 215 ms
    against 57-149) and gives the first frame up later (80-118 ms of unanswered tries against
    24-46).
- BLE/WiFi coexistence ([world/radio.md](../../docs/world/radio.md#ble-and-wifi-coexistence)): who
  has the radio when is a guess at the arbiter in Espressif's libraries; grants by priority within
  a slice are not modelled.
- BLE ([world/bluetooth.md](../../docs/world/bluetooth.md)): the slope of the error curve, a
  beacon's 0 dBm and the gap between an advertiser's three channels are guesses. The world's
  central asks for a 30 ms interval and answers an extended advertiser without checking its
  AUX_CONNECT_RSP; its clock and a world peripheral's run up to ±20 ppm off the device's. With
  `--ble` an extended advertising set goes on the air as the legacy PDU of its kind, and the
  central's link is lost only by distance (its supervision timeout, 5 s); its data are not.
- The world's Bluetooth phone does not hop, applies no E0 encryption, and loses packets by the BLE
  1M error curve.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E5 (partial): the MediaTek profiles reproduce the fall per frame and the give-ups one frame at
  a time of MicroStation's capture of a real Keenetic router, not its timing (above).
- E4: 159 proofs reach WiFi setup, 12 check traffic, 21 BLE, the
  Atom Echo's BR/EDR proofs.
- E3: 145 tests, BLE channel selection against the Core specification's sample data, NAT tests
  over real loopback (may flake under load), BLE links past the event counter's wrap and through
  a channel map update; property tests (`tests/fuzz.rs`) that every frame the device can send
  into the world is taken without a panic.
- E1: 62 lines of the code name a guess, listed in the known discrepancies.
- Long runs (manual): five emulated minutes per SoC (`scripts/soak.py`) with the access point's
  queues bounded ([R15](../../docs/risks.md)); flows to the world's servers survive a snapshot.
- Gaps: the TCP relay ([R19](../../docs/risks.md)); no PHY update or encryption in the BLE
  links.
