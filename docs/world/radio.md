# The radio medium

`crates/world/src/radio.rs` holds where the access points, the device and the peers are, the walls
between them, the path loss, the noise and interference on each channel, and what that does to
each frame. WiFi, BLE and the Bluetooth phone share it. Until the first `world` command the WiFi
link is fixed (`--wifi ...,rssi=DBM,rate=MBIT`): every frame arrives at the configured RSSI.

## Propagation and errors

The formulas and their sources are in `radio.rs`'s module documentation. In short:

- **Geometry.** Positions in metres and floors; movement is a straight line at a speed,
  evaluated when a frame is sent.
- **Path loss.** The TGax residential model by default ([TGax scenarios][tgax]), single-slope
  log-distance ([ITU-R P.1238][p1238]) as the alternative, with log-normal shadowing of σ 5 dB
  drawn once per link from the seed. Walls have a material: drywall 3, brick 8, concrete 15 dB,
  **guesses** in the range of [NISTIR 6055][nist], or TGax's flat 5 dB. A 5 GHz channel loses
  20 log10(f / 2.4 GHz) more.
- **Noise.** Thermal noise in 20 MHz with a 7 dB noise figure (**guess**), about -94 dBm, plus
  interferers on overlapping channels.
- **Errors.** Each rate has the receive sensitivity Espressif measured (the [ESP32-S3's][s3-ds], for
  HE the [ESP32-C6's][c6-ds], table 6-4 of either), at both ends. A frame is lost by its bits: the
  bit error rate gives the sensitivity's PER there and falls two decades per dB around it
  (**guess** for coded waterfalls). Each MPDU of an A-MPDU is judged by what was on the air while
  it was.
- **What firmware sees.** RSSI is transmit power (20 dBm at both ends; the S3 sends at 18.5
  to 21 dBm by rate, an access point's is a **guess**) minus path loss, rounded to dBm, in `rx_ctrl` and in scan results; the noise floor goes into its field.

## Interference and contention

Other transmitters are busy-time processes (`radio::Source`), sampled when a frame is sent, never
stepped:

- `world bss NAME chan=N power=DBM duty=F [burst=MS]`: another BSS's traffic, on and off periods
  drawn from exponential distributions for the duty cycle (**guess** for the shape). At or above
  -82 dBm on the same channel it holds the medium and the access point and the station defer;
  below, it is noise. What is no 802.11 signal on the channel (the other two, and a BSS on another
  one) holds the medium from -62 dBm (IEEE 802.11-2020 17.3.10.6).
- `world microwave NAME [at X,Y] [eirp=DBM] [mains=50|60]`: on for half of each mains cycle, its
  leakage (0 dBm EIRP) spread over 2440-2475 MHz (**guesses**) and weakened by the path loss.
- `world interference chan=N power=DBM for T`: a burst with a fixed window.

BLE channels get the share of an interferer that falls into their 1 MHz.

## BLE and WiFi coexistence

The ESP32 family shares one radio between WiFi and Bluetooth, and the arbiter is in Espressif's
binary libraries. The world follows it: while the device's BLE controller has a scan window or
an advertising event, WiFi PPDUs for the device are lost, unless the station holds the radio
(associated and awake: ESP-IDF's WiFi slice); a scan in a WiFi slice hears nothing; the access
point's beacons always reach WiFi (**guesses**, `ble::Ble::granted`). `world coex ble=P` instead
gives BLE the first P % of each scan window whatever the station does.

The slices depend on the MAC's TBTT interrupt: with BLE on, ESP-IDF's `pm_tx_data_process` holds
data until the WiFi slice begins, and the slices are started from the TBTT interrupt
(`pm_coex_tbtt_process`). `esp_periph::mac_time` raises it.

[tgax]: https://mentor.ieee.org/802.11/dcn/14/11-14-0980-16-00ax-simulation-scenarios.docx "IEEE 802.11-14/0980r16 TGax simulation scenarios"
[p1238]: https://www.itu.int/rec/R-REC-P.1238 "ITU-R P.1238, indoor propagation"
[nist]: https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir6055.pdf "NISTIR 6055, attenuation in construction materials"
[s3-ds]: https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf "ESP32-S3 datasheet v2.2"
[c6-ds]: https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf "ESP32-C6 datasheet v1.6"
