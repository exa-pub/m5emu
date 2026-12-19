# WiFi: MediaTek's MAC and firmware

The MediaTek [profiles](world-ap-profiles.md) (`openwrt-mt7915`, `keenetic-kn1011`, `bench`)
model the MT7915's [rate control](world-rate-control.md) and retries from mt76, MediaTek's own
driver `mt_wifi` and MicroStation's capture (`rate::Agbs`, `profile::TxRetry::PerMpdu`). In both
drivers rate adaptation runs in the chip's firmware: the driver sends the station's rates and the
algorithm and reads statistics back.

- **The count.** Every MPDU carries its own count of transmissions: 15 for every frame that
  wants an ACK (`MT_TXD3_REM_TX_COUNT` in [mt76][mt76-connac-mac-612]; `MT_TX_LONG_RETRY` 0x0f,
  [mt_fmac.h][mtwifi-fmac-h], written into every such descriptor in [mt_fmac.c][mtwifi-fmac]),
  counted alike in an A-MPDU and alone. One whose count is used up is given up, and a
  BlockAckReq moves the station's window past it. The hardware sends BlockAckReqs itself
  (`MT_AGG_MRCR_BAR_CNT_LIMIT`; their tries are a **guess**).
- **The table.** The n-th transmission goes at the n-th entry of the station's rate table, which
  the firmware writes from the rate it chose (`MtAsicMcsLutUpdateCoreAGBS`,
  [ra_ctrl_mt.c][mtwifi-ractrl]): the chosen rate and a row of a fallback table whose values
  are not public. The entries are the capture's: the chosen rate 3 times (**guess**), MCS 0 with
  the short GI 3 times, OFDM 6 Mbit/s twice and CCK 1 Mbit/s for the rest (OFDM 6 in 5 GHz). At
  an HT or HE entry a PPDU is an A-MPDU of what the window and 5.3 ms allow, at a legacy entry
  the head frame alone, so the frames of a failed A-MPDU go on and are given up one at a time.
- **The firmware's rate.** It climbs and falls along CCK 1, OFDM 6 and HT MCS 0-7 (short GI where
  the station offers it), the rates the capture saw data at; HE MCS 0 up for an HE station
  (**guess**). AGBS (`algo` 4 in `mt7915_mcu_bss_ra_tlv`, [mt7915/mcu.c][mt7915-mcu-612];
  `RATE_ALG_AGBS` in [ra_ctrl.h][mtwifi-ra]) judges the rate every 500 ms and 100 ms after a
  change: one down above 30 % failed transmissions, one up under 10 % (**guesses**: the
  firmware's thresholds are not public). A frame delivered at an entry below the chosen rate
  moves the chosen rate there at once (inferred from the capture).

**The capture** (MicroStation's working tree, `ai.tmp/artifacts/hardware-sniff.md` and
`sniff/data/`): an ESP32 sniffing the KN-1011 while the station's WiFi thread was stalled for
20-200 ms during a download. It shows the count, the RTS before every A-MPDU, the fall through
MCS 0 to single frames at 6 and 1 Mbit/s within one frame's budget, and legacy rates for tens to
hundreds of ms after the stall. It decoded data only at MCS 0-1 and legacy rates, so the
table's upper entries and how the firmware climbs back above MCS 1 are not in it. The model
stays at legacy rates longer and gives the first frame up later than the router (the numbers
are in the [known discrepancies](../crates/world/README.md#known-discrepancies)).

[mt76-connac-mac-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt76_connac_mac.c
[mtwifi-fmac]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/mac/mt_fmac.c "MediaTek mt_wifi 7.3.0.1 for the MT7915"
[mtwifi-fmac-h]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/include/mac/mac_mt/fmac/mt_fmac.h#L265
[mtwifi-ractrl]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/rate_ctrl/ra_ctrl_mt.c#L1224
[mtwifi-ra]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/include/rate_ctrl/ra_ctrl.h
[mt7915-mcu-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt7915/mcu.c
