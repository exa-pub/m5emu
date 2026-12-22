# WiFi: the access point at the MAC level

The access point (`crates/world/src/wifi/`) beacons, answers probe requests, and runs open
authentication, association and the WPA2 four-way handshake; it advertises HT and WMM, and its
data goes to [the network](network.md) behind it. How it queues, aggregates, retries and
chooses rates follows a named implementation, its [profile](ap-profiles.md); the rates are
chosen by its [rate control](rate-control.md).

## Pipeline

```mermaid
flowchart TD
  eth["Ethernet from the network"] --> q["queue per station and TID<br/>limit, CoDel or lifetime"]
  q --> ps{"station dozing?"}
  ps -- yes --> psb["power-save buffer, TIM"]
  psb -- "PS-Poll, PM clear" --> agg
  ps -- no --> agg["A-MPDU: block-ack window,<br/>station's A-MPDU length, airtime"]
  agg --> rate["rate (series) from rate control"]
  rate --> edca["EDCA: AIFS, backoff, medium busy"]
  edca --> ppdu["PPDU on the medium"]
  ppdu --> rx["per-MPDU error at the station's SNR<br/>and what its ring takes"]
  rx --> ba["ACK / BlockAck / timeout"]
  ba --> fb["rate control feedback"]
  fb --> retry["retry, or give up + BlockAckReq"]
  retry --> agg
```

Airtime, SIFS, slot and the rate of control responses follow IEEE 802.11-2020 and 802.11ax-2021
(`wifi/phy.rs`). The contention window doubles on a failed exchange, back to CWmin on success.
QoS sequence numbers are assigned when a frame first leaves the queue, so queue and AQM drops
leave no hole.

## Block-ack agreements

The access point starts a block-ack agreement for TID 0 on the first QoS data (ADDBA request,
window 64), as mac80211's rate control does ([minstrel_ht][minstrel]). The station's Buffer Size
comes from its ADDBA response: ESP-IDF defaults to 6, or 16 with PSRAM allocation, range 2-32,
2-64 on HE chips ([ESP-IDF Kconfig][idf-kconfig]). How the transmit window follows from it is
the profile's (`profile::BaWindow`). The ESP32's association request gives an A-MPDU length
exponent of 0 (8191 bytes), in ESP-IDF's library and esp-radio's alike. Its MAC answers with a
64-frame scoreboard whatever its Buffer Size, per MicroStation's capture.

The access point declines the station's own ADDBA requests (status 37), so the station sends no
A-MPDUs: their transmit path is not modelled. A BlockAckReq after a subframe given up reaches
the station's firmware, which matters to firmware that reorders itself, as MicroStation does. A
BlockAckReq that gets no ACK is dropped after the single-frame tries and sent again after the
next acknowledged frame of the TID, as mac80211 does (`failed_bar_ssn`,
[status.c][mac80211-status-612]); the data go on meanwhile.

## Power save

The access point follows the Power Management bit of every frame the station sends. While the
station dozes, its unicast data wait in the power-save buffer (64 frames, mac80211's
`STA_MAX_TX_BUFFER`; more are dropped) and the TIM of each beacon carries its AID; group data
wait for the next DTIM beacon. A PS-Poll releases one frame (More Data set while more wait), a
frame with PM clear releases all. What waits for a station that leaves is dropped. The station's receiver is taken to be on all the time
(**guess**), so what it misses is up to the firmware.

## Several access points, failures and roaming

`world ap NAME ...` adds an access point with its own position and channel; it starts as a copy
of the serving one. The one the station associates with becomes the serving one. Access points
can be switched off and on and deauthenticate with any reason code. A message 2 whose MIC does
not verify is dropped, a message 4 too; message 1 goes again after 100 ms and then every second, four times in
all, then the station is deauthenticated with reason 15 ([wpa_auth.c][wpa-auth]). `ap NAME rekey`
runs the group key handshake, with the same retries: the new key takes the other key ID once the
station has confirmed it. An access point does not rekey by itself (hostapd's default with CCMP
is a day). Only open networks and WPA2-PSK (and FT-PSK) are offered: no SAE, no protected
management frames.

The `enterprise` profile runs what hostapd runs with `rrm_neighbor_report`, `bss_transition` and
`wpa_key_mgmt=WPA-PSK FT-PSK` with `ft_psk_generate_local` ([hostapd.conf][hostapd]):

- **802.11k**: a Neighbor Report Request gets the other access points of the SSID.
- **802.11v**: a BSS Transition Management Query gets hostapd's answer, a request with no
  candidates. `ap AP1 btm AP2 [disassoc=N]` sends a request with AP2 preferred and
  disassociation imminent; after N beacon intervals the access point disassociates with reason
  2 (hostapd's `set_disassoc_timer`, `ap_handle_timer`).
- **802.11r**: FT-PSK over the air, every access point deriving the keys from the passphrase
  itself: the initial mobility domain association (the FT key hierarchy of 802.11-2020 12.7.1.7,
  a four-way handshake with key descriptor version 3) and FT authentication and reassociation at
  another access point of the domain, with no handshake (`wifi/mod.rs`). ESP-IDF's station sends
  its plain RSNE before the FT one, so the last of each element counts, as in hostapd's parsers.

## 802.11ax and 5 GHz

A profile says whether the access point does HE (`openwrt-mt7915` does). It then sends HE
Capabilities as mt76 sets them for an MT7915 access point in 2.4 GHz (`mt7915_init_he_caps`,
without PPE thresholds, 20 MHz only), keeping its TWT responder bit though it answers no TWT
setup, and HE Operation with hostapd's defaults (PE 0, no TXOP RTS threshold, BSS color
disabled, basic HE-MCS 0-7). It sends to an HE station up to the highest MCS of its Rx HE-MCS
map at the 0.8 µs GI (**guess**: mt76 leaves the GI to the firmware, [mcu.c][mt7915-mcu-612]
`mt7915_mcu_sta_he_tlv`). A channel above 14 puts the access point in 5 GHz: OFDM rates with 6,
12 and 24 Mbit/s basic, management at 6 Mbit/s, no DS Parameter Set, no CCK.

[minstrel]: https://github.com/torvalds/linux/blob/master/net/mac80211/rc80211_minstrel_ht.c
[idf-kconfig]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/Kconfig
[mac80211-status-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/status.c
[wpa-auth]: https://w1.fi/cgit/hostap/tree/src/ap/wpa_auth.c
[hostapd]: https://w1.fi/cgit/hostap/plain/hostapd/hostapd.conf
[mt7915-mcu-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt7915/mcu.c
