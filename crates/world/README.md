# world

What is around the emulated device ([docs/world.md](../../docs/world.md)): the access points
and the radio medium the WiFi MAC hears (`wifi/`, `radio.rs`), the network behind them with
DHCP, DNS, NTP, virtual servers and the NAT to the host (`net/`, recorded and replayed by
`net/boundary.rs`), BLE peers and a central (`ble.rs`, `ble/link.rs`), a Bluetooth Classic phone
(`bt/`), the surroundings sensors measure (`ambient.rs`), and the seed, epoch and random streams
everything is derived from (`clock.rs`). A SoC sees only the `Air`, `BleAir` and `BtAir` seams.

## Known discrepancies

- TCP through the NAT to the host's network, and to the closed world's servers behind the same
  relay, is a small stack of its own: a guest segment that starts before or after the next byte it
  expects is dropped whole (an overlap that also carries new bytes, or one that arrives out of
  order, waits for the guest's retransmission); its own retransmission timer is a fixed 300 ms that
  never backs off and never gives up; with all 64 flows busy a new connection's SYN gets no answer;
  no window scaling, SACK or congestion control. Throughput is the relay's, not a real path's.
- `--record` keeps what the page and the API send in, but not the Ethernet relay's frames; a replay
  needs the page server on (the default), as the recording had, and ignores input from it.
- WiFi: the link to the access point is fixed (`--wifi ...,rssi=-40,rate=54`); the rate the station
  transmits at is not decoded from its registers and is taken to be the link's for unicast data and
  1 Mbit/s for the rest. The contention window does not grow on retries, and the receiver's noise
  figure (7 dB, a -94 dBm noise floor) is a guess.
- WiFi: when the ESP32's receive ring has room for only part of an A-MPDU, the station acknowledges
  the part it took (a partial BlockAck); whether the MAC does that, and whether it has a FIFO that
  absorbs a frame or two, is not known. The access point declines block-ack agreements the station
  asks for, so the station never sends A-MPDUs; it queues without limit.
- WiFi 802.11ax and 5 GHz: HE SU only, 20 MHz, one stream, no packet extension; no OFDMA, TWT or BSS
  coloring (no firmware here sets them up). An HE access point (`openwrt-mt7915`) sends to an HE
  station at the 0.8 µs guard interval, and its HE Capabilities are mt76's for an MT7915 without PPE
  thresholds; the HT Control field the C5's MAC inserts is sent empty. In 5 GHz the 6 µs signal
  extension of 2.4 GHz is still counted.
- WiFi radio medium (`world` commands): the receiver's noise figure, the wall materials, the
  adjacent-channel rejection, the shape of the error curve around each rate's sensitivity and the
  station's 7 transmit tries are guesses; both ends send at 20 dBm. Out of range, the ESP32 learns
  that its frames go unacknowledged and drops the connection after its beacon timeout (reason 200).
- WiFi with several access points: the channel the station listens on is taken from its last probe
  request or from the access point it addresses, because the radio's tuning registers are not
  decoded (the ESP32-C5's are: its PHY's carrier frequency in the baseband). 802.11r is FT-PSK over
  the air only (no FT over the DS, no FT-EAP or SAE), with each access point deriving the keys from
  the passphrase itself.
- Interference (`world bss`, `world microwave`): another BSS is busy time with exponential bursts
  and gaps; a microwave oven leaks 0 dBm evenly over 2440-2475 MHz for half of each mains cycle;
  both are guesses for their shape.
- Power save: the access point buffers for a dozing station (64 frames) and sets the TIM; the
  station's receiver is taken to be on all the time, whatever the firmware does to the radio.
- Sensors from the world (`world ambient`, `pose`, `battery`): values are sampled every 50 ms while
  they change; a microphone's sensitivity is taken as -26 dBFS at 94 dB SPL.
- The world's central answers an extended advertiser without checking its AUX_CONNECT_RSP.
- A cellular modem network's NAT to the host is not recorded by `--record`.
- WiFi access point profiles:
  - `openwrt-ath9k` runs Minstrel-HT, ath9k's retries and its block-ack window as Linux v6.12 has
    them, but leaves out the short-preamble CCK rates, draws Minstrel's sample table from the seed,
    and takes the station to answer every RTS (the ESP32 does, even with a full ring).
  - The Broadcom ones (`consumer-broadcom`, `enterprise`) are guesses throughout: rate stepping,
    retries, queue size, packet lifetime.
  - The MediaTek ones (`openwrt-mt7915`, `keenetic-kn1011`, also `bench`) take the 15 transmissions
    per frame, the RTS before every A-MPDU and the firmware's rate intervals (500 ms, 100 ms after a
    change) from mt76 and MediaTek's own driver, and the fallback per frame (MCS 0, then single
    frames at 6 and 1 Mbit/s) from MicroStation's capture of the real router. Guesses: the tries at
    the chosen rate before MCS 0 (3), the error thresholds of the rate steps, that the next frames
    start at the rate one was delivered at, the HE rates, the BlockAckReq's tries, queue and
    lifetime. Against the capture the model stays at legacy rates longer after a stalled ring (about
    215 ms against 57-149) and gives the first frame up later (80-118 ms of unanswered tries against
    24-46): see docs/world.md, "MediaTek's MAC and firmware".
- The world's Bluetooth phone does not hop, applies no E0 encryption, and loses packets by the BLE
  1M error curve.
- BLE/WiFi coexistence: the device's own arbiter decides who has the radio. The radio is taken to be
  WiFi's while the station is associated and awake (ESP-IDF's WiFi slice) and BLE's otherwise,
  except for the access point's beacons, which WiFi always receives; grants by priority within a
  slice are not modelled (guesses). `world coex ble=P` gives BLE a fixed share of each scan window
  instead.
- BLE (`world ble` commands): peers are heard with a 1 MHz receiver's thermal noise and -97 dBm
  sensitivity; the slope of the error curve, a beacon's 0 dBm and the gap between an advertiser's
  three channels are guesses.
- The world's central asks for a 30 ms interval; its clock and a world peripheral's run a draw of up
  to ±20 ppm off the device's. With `--ble` an extended advertising set goes on the air as the
  legacy PDU of its kind. With `--ble`, the central's link is lost only by distance (its supervision
  timeout, 5 s); its data are not.
- Inbound connections to the device (from the host's network) are not modelled.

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
