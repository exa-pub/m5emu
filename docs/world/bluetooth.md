# BLE and Bluetooth in the world

BLE peers, the phone that connects to the device and the Bluetooth Classic phone share [the radio
medium](radio.md) with WiFi: positions, walls, path loss and interferers. A controller model
reaches them through two seams the station implements, `ble::BleAir` and `bt::BtAir`.

## BLE

**Peers** (`crates/world/src/ble.rs`): `world ble NAME beacon|ibeacon|sensor|phone [at X,Y]
[tx=DBM] [interval=MS] ...` puts an advertiser on the medium. Its events are `advInterval` plus
a 0-10 ms `advDelay` apart, each on channels 37, 38 and 39. The RSSI comes from the medium with
the peer's own shadowing draw; a PDU is lost by its SNR in a 1 MHz channel (the S3 datasheet's
sensitivities, -97 dBm on LE 1M, -93.5 on LE 2M) and by the share of a WiFi interferer in that channel. Whether a PDU
arrives is a draw from (seed, peer, event, channel), so asking in other windows gives the same
answer.

**The seam** is the link layer's: the advertising PDUs a receiver takes in on a channel in a
window, the answer to a SCAN_REQ, the device's own advertising, and in a connection the data
channel PDUs of the other end. A register-level link controller writes them into its receive
descriptors; a packet-level controller turns them into HCI events.

**Connections** (`ble/link.rs`): the world's central (`world ble central at X,Y`, the phone)
answers the device's connectable advertising with a CONNECT_IND, or an extended advertiser's
AUX_ADV_IND with an AUX_CONNECT_REQ, and runs the connection: anchors, channel selection
algorithms #1 and #2 (checked against the Core specification's sample data), acknowledgement
with SN and NESN, more data, supervision. It starts the feature and version exchanges as phones
do and accepts a connection parameter update. Its clock, and a world peripheral's, drifts off
the device's by a seeded draw, so the device's controller has to follow the anchors. A `sensor`
or `phone` peer the device connects to runs the same link layer with a small GATT server
(Generic Access, the sensor's Heart Rate service). The phone's GATT client (`ble
connect|discover|read|write|subscribe`, `esp_soc::ble::peer`) reaches the central through the
seam's host methods. The sources (Core v5.4 and Apache NimBLE's controller
as ESP-IDF v5.5 ships it) are in `link.rs`'s module documentation.

**Controllers on the device.** Each one's register facts and limits are in its source:

- the S3's and C3's own link controller, one model for both (`esp_soc::ble::lc`): advertising,
  scanning, connections as peripheral and central;
- the classic ESP32's own dual-mode controller (`crates/soc/esp32/src/btdm/`): advertising,
  scanning, connections as peripheral and central;
- the C6's and C5's own baseband (`esp32c6::ble_bb`): advertising, passive scanning, connections
  as the peripheral;
- with `--ble`, the packet-level controller (`esp_soc::ble`) in place of the firmware's at its
  VHCI (S3, C3, C5, C6); it puts an extended advertising set on the air as the legacy PDU of its
  kind (**guess**).

No controller model does LE encryption, and the world's links have no PHY update or encryption
procedure.

## Bluetooth Classic

The world's phone (`crates/world/src/bt/`) stands 1 m from the device unless `bt phone at X,Y`
places it. It does not hop (**guess**: both ends always meet on the hop the spec gives them), and
its packets and the device's are lost by the medium's SNR with the BLE 1M error curve
(**guess**). Its clock runs from a phase drawn from the seed; it transmits in its even slots.

- `bt inquire` sends ID trains with the GIAC and reports what answers (address, class, the
  EIR's name); `bt connect [ADDR]` pages, sends the FHS and polls as the master.
- Its link manager exchanges features (3- and 5-slot packets, encryption; no SSP, sniff or role
  switch) and pairs with a PIN when the device asks (legacy pairing: E22, E21 and E1, SAFER+
  checked against the specification's sample data). Encryption is accepted, but E0 is not
  applied on this air: both ends are models.
- Above it: L2CAP in basic mode, an SDP client and server, an RFCOMM serial port client (`bt
  spp`, `bt send TEXT`), an A2DP source streaming SBC at the stream's rate (`bt play tone HZ
  [SECONDS]`, `bt stop`; the encoder follows A2DP's Appendix B and is checked by decoding with
  BlueZ's libsbc), and an AVRCP target that answers every command NOT IMPLEMENTED. Constants
  are Bluedroid's (ESP-IDF v5.5).

On the device the ESP32's BR/EDR core runs the link driver's frames on this air
(`crates/soc/esp32/src/btdm/bredr.rs`): inquiry scan, page scan and the link as a slave.
