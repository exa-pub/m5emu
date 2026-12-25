# WiFi: the station and the `Air` seam

A chip's WiFi MAC model sees the world only through the `Air` trait (`crates/world/src/air.rs`),
which is chip-neutral; `wifi::Station` implements it. Each SoC crate's adapter translates
between it and the chip's descriptors and registers; the addresses (receive ring, PLCP words,
transmit result words) are in that crate's source. The access point behind the seam is in
[ap.md](ap.md), the medium in [radio.md](radio.md).

## What a SoC MAC model must expose

- **Time.** `next_event_us` names when something may be due and joins the bus's tick budget;
  `advance_to` lets the network behind the access point answer and the host's sockets be read.
- **The MAC's TBTT interrupt.** A dozing station wakes for a beacon by it (`esp_periph::mac_time`);
  without it a station never sees the TIM and gets what waits for it only when it sends something.
- **Frames without FCS.** The receive header's length counts it; the MAC does not store it, nor the
  MIC of a frame it decrypted (`esp_soc::rx_ring`). A transmit length counts it too.
- **Receive capacity.** At a PPDU's end the adapter asks `rx_due` with what its ring can take:
  on the ESP32 the descriptors the hardware may fill, walked from where it writes next while
  the owner bit is set, `has_data` is clear and `next` is non-zero, at most 64. It writes as
  many MPDUs of an A-MPDU as fit and reports the bitmap with `rx_result`; the world turns it
  into the station's answer: an ACK, a BlockAck, or nothing when nothing fit. A partial
  BlockAck when only some fit, and no RX FIFO that absorbs a frame or two, are **guesses**.
- **Pacing on the other chips.** The S3, C3, C6, C5 and S31 adapters pace
  (`RxView::paced`): one MPDU per PPDU, the air held while the ring is busy. The rule comes
  from esp32sim and works around the S3's library dropping frames when several filled
  descriptors are pending; which register it expects on bursts is not known, so it hides real
  backpressure there.
- **The receive header.** `rx_ctrl` comes from the PPDU's `RxMeta`: RSSI, noise floor,
  `sig_mode`, rate, MCS, short GI, width, the A-MPDU fields (`wifi_pkt_rx_ctrl_t` on the ESP32,
  S3 and C3, `esp_wifi_rxctrl_t` on the C6 and C5, [ESP-IDF types][idf-rxctrl]; the C5's is MAC
  version 3's 64 bytes, not the C6's 92). Firmware measures the access point's rate from these
  fields, so they have to be right (`esp_soc::rx_ctrl`).
- **Transmit rate and outcome.** The WiFi library writes the slot's PLCP1 word before the slot
  starts (`mac_tx_set_plcp1`); `esp_soc::rx_ctrl::tx_phy` decodes the rate it asks for into the
  PHY the medium judges the frame by. The slot completes when its exchange (contention,
  airtime, SIFS, ACK) is over, and the adapter writes the transmit result word the library
  reads (`TxOutcome::result_word`): success with the SNR of the access point's ACK, or ACK
  timeout. The station then tries a frame once: the library retries itself and chooses the
  rate again. Without a decoded rate the world takes the link's rate for unicast data and the
  lowest basic rate for the rest, and gives the frame 7 tries (**guess**).
- **Where the radio is tuned.** `tuned` tells the world the channel. Only the C5's adapter
  knows it, from the carrier frequency its PHY writes into the baseband. For the others the
  channel is the one in the station's last probe request (DS Parameter Set) or that of the
  access point it addresses, an approximation: their RF registers are not decoded. The
  station hears only access points on that channel.

## Why the outcome matters

The library notices a lost access point by its beacon timeout (6 s, `sta_reset_beacon_timeout`),
re-armed by every received management frame and every acknowledged data frame. With every
frame acknowledged it never runs out, so the ACK timeout is what makes the station drop the
connection out of range (reason 200, `WIFI_REASON_BEACON_TIMEOUT`, [reasons][idf-reasons]).
The ACK's SNR feeds the library's own rate control, so a station walked away steps down before
its frames fail.

## 802.11ax and 5 GHz

The C6, C5 and S31 are Wi-Fi 6 stations (`SOC_WIFI_HE_SUPPORT`), the C5 in 2.4 and 5 GHz; the P4
reaches the air through its co-processor. All are 20 MHz HE SU stations with one stream;
ESP-IDF v5.5's C6 and C5 advertise HE-MCS 0-7. To an access point that offers +HTC-HE they send
QoS data with the Order bit and an HT Control field: the C6's descriptor holds the field, the
C5's MAC inserts it itself, which the C5 and S31 adapters do, with the field empty. In 5 GHz
the 6 µs signal extension of 2.4 GHz is still counted (an approximation), and the C5's probe
requests carry no DS Parameter Set and channels 52 and up are scanned passively. HE airtime is in
`wifi/phy.rs`, HE error rates in `radio.rs`.

OFDMA and TWT are not modelled, because no firmware here asks for them: individual TWT is set up
by the application (`esp_wifi_sta_itwt_setup`, only in ESP-IDF's `examples/wifi/itwt`), UL OFDMA
needs trigger frames and DL OFDMA HE MU PPDUs, which an access point with one station does not
send.

[idf-rxctrl]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/include/local/esp_wifi_types_native.h
[idf-reasons]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/include/esp_wifi_types_generic.h
