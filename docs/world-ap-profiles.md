# WiFi: access point profiles

A profile (`crates/world/src/wifi/profile.rs`) is the parameters of a named access point
implementation: beacon interval and DTIM, EDCA, rate control, how data are sent again, the
longest A-MPDU, the block-ack window, RTS/CTS, the queue limit per station and TID, and the AQM.
`--wifi ...,profile=NAME`, `world ap NAME profile=NAME` and the page's WiFi tab pick one. How
the rates are chosen is in [world-rate-control.md](world-rate-control.md).

- **`openwrt-ath9k`** (the default): everything in mac80211 and the driver's software.
  - Beacon 100 TU, DTIM 2, best effort AIFSN 3 and CW 15-63 ([hostapd.conf][hostapd]).
  - Minstrel-HT with four rates per series, at most `max_rate_tries` 10 each
    ([init.c][ath9k-init]); an RTS/CTS before each try at a fallback entry
    ([rc80211_minstrel_ht.c][minstrel-612], [xmit.c][ath9k-xmit-612]).
  - 30 software retries per subframe, then drop and BlockAckReq ([ath9k.h][ath9k-h],
    [xmit.c][ath9k-xmit]); A-MPDUs of at most 4 ms ([xmit.c][ath9k-xmit]).
  - Block-ack window 8 << the station's A-MPDU exponent, half of it per A-MPDU
    ([main.c][ath9k-main-612]): with an ESP32 a window of 8 and at most 4 subframes.
  - fq's 8192 packets, all one station's when it is alone, and CoDel with target 20 ms and
    interval 100 ms ([fq_impl.h][fq], [tx.c][tx]).
- **`openwrt-mt7915`**: mac80211's queues and CoDel with the MT7915's firmware rate control and
  MAC ([MediaTek's MAC and firmware](world-mediatek.md)): 15 transmissions per MPDU
  ([mt76_connac_mac.c][mt76-connac-mac-612]), the station's Buffer Size as the window
  ([mt76_connac_mcu.c][mt76-connac-612]), an RTS before every A-MPDU (the packet-count threshold
  2, ibid.) at 12 Mbit/s (**guess**), A-MPDUs of at most 5.3 ms (**guess**, `aPPDUMaxTime`), and
  HE.
- **`keenetic-kn1011`**, also `bench`: the router MicroStation measured on, a Keenetic Giga
  KN-1011. It is an MT7621A with one MT7915DAN and an MT7975DN for both bands ([Keenetic's
  specification sheet][keenetic-spec], [iXBT's review][ixbt-kn1011]) and runs MediaTek's own
  driver, not mt76 ("Wi-Fi wireless driver ... version 7.5.0.0" in the [KeeneticOS 3.7
  notes][keenetic-37]). That driver, `mt_wifi`, is not public for KeeneticOS; other makers'
  trees carry release 7.3.0.1 for the MT7915 ([the Padavan tree][mtwifi-fmac]). The profile has
  MediaTek's MAC and firmware as `openwrt-mt7915`; the queue of 1024 packets, the 300 ms
  lifetime, DTIM 1, the longest A-MPDU and the BlockAckReq's 4 tries are **guesses**. HE is off:
  whether KeeneticOS turns it on in 2.4 GHz is not known.
- **`consumer-broadcom`**: rate control and queues in firmware, **guesses** throughout: DTIM 1,
  the vendor stepper, four rates of 7 tries, 10 tries per subframe, 4 ms A-MPDUs, the station's
  window, no RTS, 1024 packets per queue and a 300 ms lifetime.
- **`enterprise`**: `consumer-broadcom` with 802.11k, 802.11v and 802.11r
  ([world-ap.md](world-ap.md#several-access-points-failures-and-roaming)).

Not modelled: mac80211's airtime limits (AQL, 5 and 12 ms per station and AC,
[cfg80211.h][cfg80211]), the power-save buffer's totals (512 frames, 128 broadcast, expiry after
10 s, [sta_info.h][sta], [ieee80211_i.h][i_h]), the low-ack kick (50 lost and 1 s without an
ACK, [status.c][status]; OpenWrt's `disassoc_low_ack=1`, [hostapd.sh][owrt]) and hostapd's
`ap_max_inactivity` (300 s).

[hostapd]: https://w1.fi/cgit/hostap/plain/hostapd/hostapd.conf
[ath9k-init]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/init.c
[minstrel-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rc80211_minstrel_ht.c "Linux v6.12"
[ath9k-xmit-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/ath/ath9k/xmit.c
[ath9k-h]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/ath9k.h
[ath9k-xmit]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/xmit.c
[ath9k-main-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/ath/ath9k/main.c
[fq]: https://github.com/torvalds/linux/blob/master/include/net/fq_impl.h
[tx]: https://github.com/torvalds/linux/blob/master/net/mac80211/tx.c
[mt76-connac-mac-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt76_connac_mac.c
[mt76-connac-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt76_connac_mcu.c
[keenetic-spec]: https://keenetic.com/en/keenetic-hero-kn-1011
[ixbt-kn1011]: https://www.ixbt.com/live/comments/1673291
[keenetic-37]: https://support.keenetic.com/hero/kn-1011/en/24271-keeneticos-3-7.html
[mtwifi-fmac]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/mac/mt_fmac.c "MediaTek mt_wifi 7.3.0.1 for the MT7915"
[cfg80211]: https://github.com/torvalds/linux/blob/master/include/net/cfg80211.h
[sta]: https://github.com/torvalds/linux/blob/master/net/mac80211/sta_info.h
[i_h]: https://github.com/torvalds/linux/blob/master/net/mac80211/ieee80211_i.h
[status]: https://github.com/torvalds/linux/blob/master/net/mac80211/status.c
[owrt]: https://github.com/openwrt/openwrt/blob/main/package/network/config/wifi-scripts/files/lib/netifd/hostapd.sh
