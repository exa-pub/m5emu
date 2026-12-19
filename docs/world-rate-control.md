# WiFi: the access point's rate control

How the [access point](world-ap.md) chooses the rate of data to the station, and how its MAC
sends them again, per [profile](world-ap-profiles.md): Minstrel-HT with ath9k's retries, a
stepper for the Broadcom guesses, and [MediaTek's MAC and firmware](world-mediatek.md). The code
is `crates/world/src/wifi/rate.rs` and `profile.rs`.

## Minstrel-HT and ath9k

Minstrel-HT runs as Linux v6.12 runs it ([rc80211_minstrel_ht.c][minstrel-612]),
reimplemented from a reading of the source, because the Linux file is GPL-2.0-only and this
repository is MIT. Its rules (groups, the low-pass filter every 50 ms, the rate table, sampling,
sudden death) are in `rate.rs`'s module documentation. Beside them:

- **RTS/CTS.** Every try at an entry after the first goes behind an RTS/CTS: Minstrel flags it
  (`minstrel_ht_set_rate`) and ath9k sets the series' RTS flag from it (`ath_buf_set_rate`). Its
  rate is the band's first bitrate, because mac80211 picks an RTS rate only for legacy data
  ([rate.c][rate-612], `rate_fixup_ratelist`): 1 Mbit/s in 2.4 GHz (676 µs for RTS, CTS and two
  SIFS), 6 Mbit/s in 5 GHz. The ESP32 answers an RTS while its ring is full, per MicroStation's
  capture, so the exchange only costs time.
- **Retries** follow ath9k's split ([xmit.c][ath9k-xmit-612], `profile::TxRetry::Series`). The
  MAC sends an aggregate along its series until a block-ack comes or the series is used up;
  only then does Minstrel hear of it, and only once one of its subframes completed: tries ×
  subframes as attempts per entry, the acknowledged subframes as successes of the last
  (`ath_tx_rc_status`). A subframe is given up once its retries before a series reach 30, so
  after 40 tries with series of 10. An aggregate is formed only when every series rate is HT and
  the PPDU is no probe, and must fit 4 ms at the slowest series rate. Frames outside an agreement
  get no software retry.
- **No HE groups**: an HE station of an ath9k access point is an HT station.
- **Simplifications**: no short-preamble CCK rates, and Minstrel's sample table is drawn from the
  seed. The station is taken to answer every RTS, as the ESP32 does even with a full ring.

## The vendor stepper

Vendor firmware rate control is proprietary. For the Broadcom guesses it is a PER-threshold
stepper: one rate down after N failed PPDUs in a row or a PER above p_down, one up after T at a
PER below p_up. It hears one status per aggregate once the series is done with it, and counts
the PER over windows of T, one starting when the rate changes and when T passes without a step
up. N = 2, p_down = 30 %, p_up = 10 % and T = 100 ms are **guesses**, not fitted to any capture.

[minstrel-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rc80211_minstrel_ht.c "Linux v6.12"
[rate-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rate.c
[ath9k-xmit-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/ath/ath9k/xmit.c
