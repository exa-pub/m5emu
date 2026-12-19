# The world around the device

Design, partly built (December 2026; what is built is listed under [Status](#status)). It describes how the emulator grows from one virtual
access point into a simulated environment: access points that behave like real ones at the
802.11 MAC level, a radio medium, BLE peers, and the physical quantities sensor chips read. All
of it can be scripted, runs the same way every time for a given seed, and can be changed live
from the page. Values marked **guess** are not backed by a source. Each one becomes a parameter,
and each one is listed in the README's known discrepancies when it ships.

## Status

- **Step 0** (built): `crates/world` holds the access point, the network and the NAT that were
  `esp-soc`'s `wifi.rs`, `net.rs` and `nat.rs`, behind the `Air` trait (`crates/world/src/air.rs`).
  `world::wifi::Station` replaces `StationLink`; the four chips' MAC adapters call `Air` only.
  UIFlow2 on Core2 and on CoreS3 give byte-identical `--debug wifi-frames` traces before and after.
- **Step 0b** (built): `--seed` seeds every chip's RNG from the `soc-rng` stream (the generator
  goes on across chip resets), `--epoch` sets the RTC through the board's `rtc` command and is
  what NTP answers from. The NAT's sockets go through `world::net::boundary`: `--record FILE` logs
  each result with its emulated µs and flow, `--replay FILE` plays it back and reports the first
  difference in what the guest sends, then closes the network. UIFlow2 on Core2 (REPL: connect,
  DNS, NTP, an HTTPS GET) runs twice closed and twice live-then-replay with equal instruction
  counts and `--debug wifi-frames` traces. Boundary 2 (page and API input) is recorded since (below).
  A divergence closes the network rather than going live.
- **Step 1** (built): the access point's frames contend for the medium (AIFS and a seeded
  backoff once it is busy), take their airtime (`crates/world/src/wifi/phy.rs`) and arrive at
  their end; `RX_GAP_US` is gone. Management, group and EAPOL frames go at 1 Mbit/s, unicast
  data at the link's rate (`--wifi ...,rssi=-61,rate=24`). `rx_ctrl` comes from `RxMeta` on all
  four chips (RSSI, noise floor, rate, HT fields). On the ESP32 a transmission completes when its
  exchange (contention, airtime, SIFS, ACK) is over, and the bus's tick budget follows
  `next_event_us` instead of polling the air every 256 cycles. Proof: UIFlow2 reports the
  configured RSSI on Core2 and CoreS3 (`w.status('rssi')`, which is `esp_wifi_sta_get_ap_info`);
  emulation got faster, not slower (5.6 s against 9.0 s user for 20 s of UIFlow2 on Core2 with
  the REPL network script), because WiFi no longer forces the short tick. The NAT relay no longer
  limits a download: it advertises 64 KiB and an MSS of 1460, fills the guest's window, fast-
  retransmits on three duplicate ACKs and probes a shut window as Linux does instead of pushing a
  byte into it. A 3 MB TCP download from a host server in the UIFlow2 REPL (`readinto` a fixed
  buffer) runs at 22 Mbit/s, in the range Espressif gives for the ESP32 ([iperf][idf-perf]),
  against 1.0 Mbit/s before step 1; recorded and replayed, it repeats exactly. The S3, C3 and
  C6 completed transmissions at once until step 5's first part below.
- **Step 2** (built): the access point advertises HT and WMM, starts a block-ack agreement for
  TID 0 on the first QoS data (ADDBA request, window 64; the ESP32's library answers 6) and
  declines the station's own (status 37: its A-MPDU transmit path is not modelled). QoS data waits
  in the access point's queue and goes as A-MPDUs within the window, the station's A-MPDU length
  and 4 ms, at HT MCS 7. The ESP32 adapter counts the descriptors the MAC may fill (owner set,
  `has_data` clear, along `next`, at most 64), writes as many subframes as fit and reports the
  bitmap: a partial BlockAck (**guess**), none when nothing fit. Unanswered subframes go again
  with a doubling contention window (CW 15-63); after 30 tries (ath9k `ATH_MAX_SW_RETRIES`) a
  subframe is given up and a BlockAckReq moves the station's window; single frames get 10 tries
  (`max_rate_tries`). The S3, C3 and C6 keep their pacing (`RxView::paced`): one MPDU per PPDU,
  the air held while the ring is busy. Proof: world tests with a synthetic station
  (`crates/world/src/wifi/station.rs`): a 5 ms hold loses nothing; a 400 ms hold gives the first
  A-MPDU up after 30 tries over 45 ms and sends a BlockAckReq with the next sequence number.
  UIFlow2 on Core2 downloads 1 MB in A-MPDUs (275 of 2.9 MPDUs on average, none lost) and still
  replays bit for bit. Not done: the MicroStation run with longer holds (it needs a build of
  that firmware with `rxpace::HOLD_LIMIT_US` raised); the queue is unbounded (fq limits come
  with the profiles, step 3).
- **Step 3** (built, without virtual endpoints): profiles `openwrt-ath9k` (the default),
  `openwrt-mt7915`, `consumer-broadcom`, `enterprise`, `keenetic-kn1011` and `bench` (the Keenetic)
  (`crates/world/src/wifi/profile.rs`; `--wifi ...,profile=NAME`, the page's `wifi` message)
  set beacon interval and DTIM, EDCA, rate control, retry limits, the A-MPDU airtime, the queue
  limit per station and TID, and the AQM (CoDel 20/100 ms for mac80211, a lifetime for vendor
  firmware). Minstrel-HT, the vendor stepper and MediaTek's firmware and MAC ([below](#mediateks-mac-and-firmware)) are in `rate.rs`, with unit tests that pin the
  documented rules (EWMA 75 % every 50 ms, sampling every 20 ms, tries per 6 ms segment and 2
  under 20 %, the fast downgrade after more than 30 attempts under 25 %, CCK at the bottom).
  (Minstrel-HT was rewritten since after Linux v6.12's source: [Rate control as Linux runs
  it](#rate-control-as-linux-runs-it) below.)
  QoS sequence numbers are assigned when a frame first leaves the queue, so queue and AQM drops
  leave no hole. `rate=` or `mcs=` fixes the rate. `--debug air` prints rate changes, the retry
  series, missing block-acks, subframes given up and BlockAckReqs without an ACK.

  Retries follow ath9k's split (`drivers/net/wireless/ath/ath9k/xmit.c`): an aggregate goes to
  the hardware with the rate series the rate control chose when it was formed (`ath_buf_set_rate`:
  each entry's tries are Minstrel's `count`, sized to its 6 ms segment for the average A-MPDU, 2
  under 20 %), and the MAC sends the same subframes again along the series until a block-ack comes
  or the series is used up. Only then does the driver count: Minstrel gets tries × subframes as
  attempts per entry and the acknowledged subframes as successes of the last (`ath_tx_rc_status`,
  `minstrel_ht_tx_status`), and every unacknowledged subframe adds the series' tries to its
  retries (`ath_tx_set_retry`) and goes into a later aggregate until `ATH_MAX_SW_RETRIES` (30),
  then is given up with a BlockAckReq to one past the last given up (`ath_send_bar`). The
  BlockAckReq gets the single-frame tries; if none is acknowledged, mac80211 keeps its sequence
  number and sends it again after the next acknowledged frame of the TID (`failed_bar_ssn`,
  [status.c][mac80211-status-612]), and the data goes on meanwhile. An aggregate
  is formed only when every series rate is HT and the PPDU is no Minstrel probe, and it must fit
  4 ms at the slowest series rate (`ath_lookup_rate`). Frames outside an agreement get no
  software retry.

  **Validation case** (re-run December 2026 after the rewrite of Minstrel-HT, the block-ack
  window and the RTS/CTS of fallback entries below; [the MicroStation bench](#validation-case-microstations-full-ring)).
  MicroStation's Core2 `bringup` image, built from its tree, joins through its console and
  downloads 8 MB over HTTP with its TCP window raised to the 128 kB it reaches on a 110 ms path
  (`tcpcfg 131072`; with its own 24 kB at the emulator's short round trip the holds hardly reach
  the access point) and `rxpace 8 LIMIT`: the WiFi library's thread is held while the network
  task's queue is nearly full, up to LIMIT.

  *The earlier rows cannot be repeated.* They were run against a web server on the host
  (`--fast`, the NAT to the host's network), and how the host's sockets deliver in wall time
  decides how bursty the download is. Run again with the very binary that made them, the
  Keenetic row at 20 ms gave 1, 26 and 19.5 Mbit/s as the lowest rate with 34, 4 and 16 holds;
  the host runs fall into two regimes, a few holds and almost no fall, or 30-40 holds that drive
  the rate down to 1-2 Mbit/s. Against the world's HTTP server (`--no-internet`, the same seed)
  the runs repeat exactly, but there the firmware's queue fills only 1-8 times and no hold reaches
  its limit, before and after these changes. So the table below gives the host runs of now for
  continuity, and the comparison with the hardware moved to the experiment the hardware numbers
  came from ([below](#the-stall-experiment)).

  | Profile, hold limit | Lowest data rate | Subframes given up (BARs) | Back to the top rate after | Download | Holds | Before (December 14) |
  |---|---|---|---|---|---|---|
  | `keenetic-kn1011`, 15 ms | 1 Mbit/s | 6 (3) | 1.62 s | 2.6 MB/s | 36 | 2 Mbit/s, 8 (3), 1.76 s, 2.4 MB/s |
  | `keenetic-kn1011`, 20 ms | 65 Mbit/s | 3 (1) | - | 4.4 MB/s | 6 | 1 Mbit/s, 18 (7), 1.83 s, 2.4 MB/s |
  | `keenetic-kn1011`, 30 ms | 39 Mbit/s | 4 (1) | 0.47 s | 4.3 MB/s | 4 | 1 Mbit/s, 14 (5), 1.96 s, 2.4 MB/s |
  | `openwrt-ath9k`, 15 ms | 21.6 Mbit/s | 0 | 0.66 s | 3.0 MB/s | 71 | 39 Mbit/s, 21 (15), -, 2.8 MB/s |
  | `openwrt-ath9k`, 20 ms | 19.5 Mbit/s | 2 (2) | 0.86 s | 2.9 MB/s | 48 | 39 / 26 Mbit/s, 24-26 (18), 1.0 s, 3.0 MB/s |
  | `openwrt-ath9k`, 30 ms | 21.6 Mbit/s | 3 (3) | 0.77 s | 3.4 MB/s | 23 | 19.5 / 39 Mbit/s, 27-28 (14-16), 0.59 s, 2.9 MB/s |

  Run again after the fixes of December 19 ([below](#where-the-keenetics-numbers-come-from); host
  runs, so which regime a row falls into is chance): `keenetic-kn1011` at 15, 20 and 30 ms fell
  to 2, 2 and 6.5 Mbit/s, gave up 7 (3 BARs), 6 (3) and 15 (3) subframes, was back at the top
  rate after 1.76, 1.84 and 1.15 s and downloaded at 2.4, 2.4 and 2.3 MB/s with 44, 37 and 30
  holds: all three in the regime of many holds. `openwrt-ath9k`: 21.6, 26 and 21.6 Mbit/s; 0, 0
  and 3 (2); 0.88, 0.86 and 0.86 s; 3.1, 3.4 and 2.9 MB/s; 60, 44 and 29 holds, as before.

  Run again with MediaTek's MAC and firmware stepping ([below](#mediateks-mac-and-firmware); host
  runs again, beside the binary from before the change): `keenetic-kn1011` at 15, 20 and 30 ms
  fell to 1 Mbit/s in all three (the rate the firmware chose after a frame was delivered at its
  last entry), gave nothing up, was back at the top rate (now 72.2 Mbit/s: the ESP32 offers the
  short GI, which mt76 hands the MT7915's firmware) after 3.2, 1.75 and 1.73 s and downloaded at
  1.7, 2.2 and 2.2 MB/s with 47, 9 and 10 holds. The binary from before gave 2, 2 and 11 Mbit/s;
  6 (3 BARs), 6 (3) and 22 (3) subframes given up; 1.76, 1.74 and 1.15 s; 2.4, 2.4 and 2.6 MB/s;
  42, 35 and 28 holds. Climbing from 1 Mbit/s to the top takes nine quick intervals (0.9 s) at
  least, so a fall now lasts longer, and the download loses what goes at legacy rates meanwhile.

  (The first table of December 14 was `bench` when it stood for ath9k; both its rows and the
  later `openwrt-ath9k` ones are under "Before".) What changed, row by row:
  - **Keenetic.** Nothing of the Keenetic profile changed in that re-run (its stepper, window and
    tries are those of December 14; against the world's HTTP server its runs are byte for byte
    the same before and after; the fixes of December 19 came after it,
    [below](#where-the-keenetics-numbers-come-from)). The row at 15 ms fell into the regime of
    many holds, as all three did on December 14, and looks like them; the rows at 20 and 30 ms fell into the other one. The
    Minstrel rewrite gave the vendor profiles ath9k's rule of checking a subframe's retries
    before adding a series' tries, so a subframe goes up to 24 times where the MT7915's MAC
    stops at 15 (`MT_TXD3_REM_TX_COUNT`; before the rewrite: 12). Counting to 15 was tried: with
    the guessed table of three neighbouring HT rates the retries never reach a rate that works
    after a sudden fall, and `core2-v1.3/uplink-jump` stalls; the count and the table belong
    together (below).
  - **ath9k.** It gives almost nothing up now (0-3 against 21-28) and falls to about 20 Mbit/s
    whatever the limit. Three changes add up: ath9k hears of an aggregate only once a subframe
    completes, and gives one up only after 40 tries (series of 10, the check before the add); every
    try at a fallback entry costs 676 µs more behind RTS/CTS at 1 Mbit/s; and its A-MPDUs carry at
    most 4 subframes (the window of 8 from the ESP32's A-MPDU exponent 0) instead of 5. In the stall
    experiment below the first give-up moved from 57 to 96 ms of unanswered tries, past holds
    of 30 ms. The many holds at 15 ms (71) come from the smaller aggregates: more PPDUs per byte.

  How far the real access point falls is the hardware's, MicroStation's capture
  (`ai.tmp/artifacts/hardware-sniff.md` and `sniff/data/` in its working tree, 2026-12-11; an
  ESP32 on channel 7 sniffing the access point it measured on):

  <a id="the-stall-experiment"></a>**The stall experiment.** The capture held the receive ring by
  stalling the WiFi library's thread at scheduled times (esp-radio `wifi::rxhold`, six stalls 1.5 s
  apart during a download) and recorded RTS, CTS, block-acks and the frames it could decode. The
  same image with a console command that arms that schedule (`rxhold LEN`, added for this run
  only; the module is in MicroStation's tree) runs in the emulator against the world's HTTP
  server, deterministically, with the 128 kB window, so that every stall meets a full ring (on
  hardware 23 of 102 did, with an internet download at 0.7-0.85 MB/s). Per stall that met the
  ring, median/maximum over the six:

  | Stall | Hardware (`bench`): lowest rate; given up (ms after the first unanswered try); legacy rates after the release | `keenetic-kn1011` with the stepper, before the fixes below | the stepper after them | `keenetic-kn1011` now: MediaTek's MAC ([below](#mediateks-mac-and-firmware)) | `openwrt-ath9k` (now, where it changed) |
  |---|---|---|---|---|---|
  | 20 ms | 6 Mbit/s; none; 11 / 12 ms | 52 Mbit/s; none; none | 39 Mbit/s; none; none | 6 Mbit/s (in one stall; MCS 0 at 7.2 in the other five); none; 0 / 101 ms | 52 Mbit/s; none; none |
  | 30 ms | 1 Mbit/s; none; 103 / 496 ms | 52 Mbit/s; none; none | 39 Mbit/s; none; none | 1 Mbit/s; none; 217 / 222 ms | 57.7 Mbit/s; none; none |
  | 50 ms | 1 Mbit/s; 2 (24, 30 ms); 57 / 439 ms | 39 Mbit/s; none; none, 65 again after 203 / 328 ms | 39 Mbit/s; none; none, 65 again after 0 / 203 ms | 1 Mbit/s; none; 211 / 214 ms | 58.5 Mbit/s; none; none |
  | 100 ms | 1 Mbit/s; 1 (46 ms); 102 / 132 ms | 39 Mbit/s; 6 (46-57 ms); none, 300 / 439 ms | 26 Mbit/s; 6 (48-57 ms); none, 298 / 406 ms | 1 Mbit/s; 1 (80 ms); 216 / 219 ms | 57.7 Mbit/s; 2 (96-99 ms); none |
  | 200 ms | 1 Mbit/s; 5 (36-201 ms); 149 / 181 ms | 39 Mbit/s; 6 (46-58 ms); none, 107 / 313 ms | 13 Mbit/s; 7 (44-137 ms); none, 2 / 401 ms | 1 Mbit/s; 6, one per stall (102-118 ms); 220 / 223 ms | 43.3 Mbit/s; 8 (97-195 ms); none (before: 57.7 Mbit/s; 6 (97-102 ms)) |

  Unanswered A-MPDU attempts in a row (median/max) and how long they lasted (median), at 20, 30,
  50, 100 and 200 ms: hardware 4/5, 6/8, 6/8, 6/7 and 8/9 over 4, 8, 13, 14 and 12 ms; MediaTek's
  MAC now 4/4, 5/6, 5/5, 5/5 and 5/5 over 12, 18, 18, 18 and 18 ms (a frame's six A-MPDU
  transmissions, of which the first in a stall often still gets a partial block-ack); the
  stepper before 11.5/12, 18/18, 28/30, 41/54 and 32/80 over 15, 25, 44, 71 and 47 ms.

  The hardware made 4-8 unanswered A-MPDU attempts in a row (median 6) over 4-26 ms, each behind
  an RTS at 12, 6 or 24 Mbit/s, fell to MCS 0 within the first 2-4, then sent the frames singly
  at 6 and then 1 Mbit/s, up to 10 visible transmissions of one frame. The Keenetic profile made
  13-36 attempts about 1.3 ms apart at 65, 58.5 and 52 Mbit/s and gave up after 24; with the
  fixes below 11-82 at 65 down to 13 Mbit/s, each behind an RTS, giving up after 32; with
  MediaTek's MAC now three A-MPDU attempts at the chosen rate and three at MCS 0, then the frame
  alone at 6 and 1 Mbit/s, 15 transmissions of each frame. ath9k makes 12-116
  at its table's rates (43.3-72.2 Mbit/s), its Minstrel hearing nothing until a subframe
  completes.
  - **The new Minstrel cannot close the Keenetic gap:** the Keenetic runs the vendor stepper,
    which the rewrite did not touch. ath9k with the new Minstrel is further from the hardware
    than the Keenetic profile in a held ring: it reports nothing while a hold lasts.
  - **What the capture settles.** The retry budget is per frame and counts transmissions: 4-9
    A-MPDU attempts plus up to 10 single ones, about the 15 of `MT_TXD3_REM_TX_COUNT`, and the
    time to a give-up grows as the rate falls (24-201 ms); the profile's 32 tries at high rates
    give up after 44-57 ms. It contradicts the guessed rate table (mt7615's 4 HT
    rates with 2 slots of 2 tries): the MT7915's firmware falls through MCS 0 (short GI) to
    legacy single frames at 6 and 1 Mbit/s within one frame's budget, sends RTS before every
    A-MPDU attempt, and keeps legacy rates for tens to hundreds of ms after the release.
  - **What it does not settle.** The sniffing ESP32 decoded data only at MCS 0-1 and legacy
    rates (at -64 to -69 dBm), so the table's upper entries and the steps by which the firmware
    climbs back above MCS 1 are not in it. A monitor-mode capture with radiotap rates for every
    MCS (a Linux card next to the station) during the same stalls would give the full fallback
    table and the climb.

  <a id="where-the-keenetics-numbers-come-from"></a>**Where the Keenetic's numbers come from**
  (December 19, the 200 ms stall traced with `--debug air` and set beside the capture). Before the
  fixes, the first A-MPDU of a stall (4 MPDUs) went as one hardware series of 12 tries, 1.0-1.6 ms
  apart and without RTS: 4 at 65, 4 at 58.5, 4 at 52 Mbit/s. The stepper heard of it once, at the
  end of the series, and did not step: one failed series of the two it needs, and its error rate
  was counted since it had reached 65 Mbit/s seconds before, about 0 %. The second series went
  the same way; after it the stepper stepped to 58.5 and the subframes, at 24 tries (ath9k's
  rule: their 12 were under 15 before the second series), were given up 46 ms into the stall.
  The BlockAckReq then went at 1 Mbit/s again and again until the release, and nothing else could
  go. So the lowest rate of a stall was the bottom entry of a series, and the first give-up
  came after two series. The router, per frame: 4-9 A-MPDU attempts each behind an RTS, MCS 0
  within 2-4, then the frames one by one at 6 and 1 Mbit/s, about 15 transmissions, and the
  frames of one A-MPDU given up one at a time (36, 81 and 201 ms in one 200 ms stall).

  The divergences, and what each one is:

  | | Model before | The router (capture, sources) | Kind | Now |
  |---|---|---|---|---|
  | Error rate of the stepper | counted since the rate last changed: never reset at the top rate | the firmware rates per interval (500 ms, 100 ms quick: `DEF_RA_TIME_INTRVAL` and `DEF_QUICK_RA_TIME_INTERVAL` in [mt_wifi][mtwifi-ra], `interval` and `fast_interval` in mt76's `BSS_INFO_RA` [mt7915/mcu.c][mt7915-mcu-612]) | bug | counted over windows of `up_after_us` (100 ms) |
  | Rates in a series | 3 whatever the profile said | the profile says 4 (mt7615's table) | bug | `mrr_rates`: 4 × 4 tries |
  | A BlockAckReq without an ACK | sent again without limit, holding up all data | mac80211 drops it after the single-frame tries and sends it again after the next acknowledged frame of the TID (`failed_bar_ssn`, [status.c][mac80211-status-612]); the router went on with the next frames | bug | the same, for every profile (for the MT7915's own BARs, `MT_AGG_MRCR_BAR_CNT_LIMIT`, a **guess**) |
  | RTS/CTS | none | before every PPDU of 2 MPDUs or more: packet-count threshold 2 (`DEFAULT_RTS_PKT_THLD` in [mt_wifi][mtwifi-comm], `mt76_connac_mcu_set_rts_thresh` in [mt76][mt76-connac-612], called from [mt7915/main.c][mt7915-main-612]); RTS at 12 Mbit/s in 81-83 % of the capture, else 6 or 24 | missing mechanism | before every A-MPDU try at 12 Mbit/s (`openwrt-mt7915` too) |
  | Fallback table | neighbouring HT MCS, long GI | through MCS 0 (6.5 and 7.2 Mbit/s seen, so the GI changes) to OFDM 6 and CCK 1 Mbit/s, sent singly; mt76 gives the firmware the station's CCK and OFDM rates and its short GI (`mt7915_mcu_sta_rate_ctrl_tlv`); the table itself is in the firmware (MediaTek's AGBS rate adaptation, `RATE_ALG_AGBS`, whose tables mt_wifi only declares) | wrong guess | per MPDU: the chosen rate 3 times (**guess**), MCS 0 with the short GI 3, OFDM 6 Mbit/s 2 and CCK 1 Mbit/s the rest, legacy entries sent singly (proposal 1, [below](#mediateks-mac-and-firmware)) |
  | Transmissions of a frame | ath9k's rule (retries checked before a series' tries are added): 24, now 32 | 15 per MPDU, A-MPDU tries and single ones together (`MT_TXD3_REM_TX_COUNT` 15 in [mt76][mt76-connac-mac-612], `MT_TX_LONG_RETRY` 0x0f for every frame that wants an ACK in MediaTek's own driver, [mac/mt_fmac.c][mtwifi-fmac]) | guess kept on purpose | 15 per MPDU, for every frame that wants an ACK |
  | Rate steps between frames | down after 2 failed series or 30 % lost, up one rate after 100 ms under 10 % | legacy rates 11-149 ms after the release, the climb above MCS 1 not seen | guess | judged every 500 ms and 100 ms after a change (AGBS's intervals); the next frames start at the rate a frame was delivered at; one step per quick interval (proposal 2) |
  | Attempt spacing, give-ups | 1.0-1.6 ms, every subframe of an A-MPDU given up together | 2-5 ms (slower rates), one frame at a time at legacy rates | consequence of the table | 1-5 ms, one frame at a time |

  The block-ack window (the station's 6), the longest A-MPDU (5.3 ms: three full MPDUs at MCS 0
  with short GI, as the capture's MCS 0 A-MPDUs carried), the ESP32's missing block-ack and its
  CTS in a full ring agree with the capture. With the fixes the Keenetic falls further in a
  stall (to 39 Mbit/s at 20-50 ms, 13-26 at 100-200 ms) and goes on trying after a give-up, but
  it still never leaves HT and gives a whole A-MPDU up at once: what is left is the table. That
  is built since (proposals 1 and 2, [below](#mediateks-mac-and-firmware)).

  **The hardware and the driver.** The KN-1011 is an MT7621A with one MT7915DAN and an MT7975DN
  ([Keenetic's specification sheet][keenetic-spec], [iXBT's review][ixbt-kn1011]), and runs
  MediaTek's proprietary driver ("Wi-Fi wireless driver ... version 7.5.0.0" in the [KeeneticOS
  3.7 notes][keenetic-37]). That driver, `mt_wifi`, is the one MediaTek gives router makers; its
  7.x releases drive the MT7915 and other makers' firmware trees carry its source (version
  7.3.0.1 for the MT7915 in [the Padavan tree][mtwifi-fmac]). No source of KeeneticOS's own
  driver was found. In `mt_wifi`, as in mt76, rate adaptation runs in the chip's firmware (the
  driver sends the station's rates and the algorithm, AGBS, and reads statistics back), the
  hardware retries an MPDU up to 15 times at rates the firmware sets (the transmit descriptor
  names no rate unless the rate is fixed, `TXD_FR`), and RTS protects every A-MPDU. What neither driver shows is the table: the rates the firmware puts in
  it and how many tries each gets. For the MT7615, which mt76 drives with mac80211's Minstrel,
  mt76 writes that table itself (8 slots, 2 tries each, `mt7615_mac_set_rates`); the profile's
  "4 rates × 2 slots × 2 tries" is that, and the capture shows the MT7915's firmware writes a
  steeper one.

  **Proposals.** 1 (a MediaTek MAC for the vendor profiles) and 2 (the firmware's stepping after
  a fall) are built, [below](#mediateks-mac-and-firmware). Still open:
  3. *A capture that settles the rest:* a monitor-mode Linux card beside the station during the
     same stalls, with radiotap rates for every MCS: the table's first entries, the climb above
     MCS 1, and where the transmissions the ESP32 sniffer did not see go.

  <a id="mediateks-mac-and-firmware"></a>**MediaTek's MAC and firmware** (built, December 19:
  proposals 1 and 2; `rate::Agbs`, `Station::complete_mpdus`; `openwrt-mt7915`,
  `keenetic-kn1011` and `bench`, `profile::TxRetry::PerMpdu`). The Broadcom guesses
  (`consumer-broadcom`, `enterprise`) keep the stepper and ath9k's series per aggregate: nothing
  is known of their firmware, and no capture of one says otherwise.
  - *The count.* Every MPDU carries its own count of transmissions: 15 for every frame that
    wants an ACK (`MT_TXD3_REM_TX_COUNT` 15 in [mt76][mt76-connac-mac-612]; `MT_TX_LONG_RETRY`
    0x0f, [mt_fmac.h][mtwifi-fmac-h], written into every such frame's descriptor in
    [mt_fmac.c][mtwifi-fmac]), counted alike in an A-MPDU and alone. Unacknowledged MPDUs go
    again; one whose count is used up is given up, and a BlockAckReq moves the station's window
    past it. Single frames (management, data outside the queue) get the same 15; BlockAckReqs,
    which the hardware sends itself, keep `max_rate_tries` (4: `MT_AGG_MRCR_BAR_CNT_LIMIT`, not
    set by mt76, a **guess**).
  - *The table.* The n-th transmission of an MPDU goes at the n-th entry of the station's rate
    table, which the firmware writes from the rate it chose: mt_wifi's
    `MtAsicMcsLutUpdateCoreAGBS` ([ra_ctrl_mt.c][mtwifi-ractrl]) writes eight rates, the chosen
    one and a row of a fallback table (`HwFallbackTableBGN1SS` for one stream in 2.4 GHz with
    CCK), whose values are not public. The entries are therefore the capture's: the chosen rate
    3 times (**guess**: the capture saw MCS 0 within the first 2-4 attempts and could not decode
    the ones before), MCS 0 with the short GI 3 times (the three MCS 0 A-MPDUs of the traced
    50 ms stall), OFDM 6 Mbit/s twice and CCK 1 Mbit/s for the rest (7), never faster than the
    chosen rate; in 5 GHz OFDM 6 takes the rest. A PPDU goes at the entry of the queue's head;
    at an HT or HE entry it is an A-MPDU of what the window and 5.3 ms allow (three MPDUs at
    MCS 0), at a legacy entry the head alone. So the frames of a failed A-MPDU go on one at a
    time and are given up one at a time. RTS/CTS before every A-MPDU, as before.
  - *The firmware's rate.* The rates it climbs and falls along are CCK 1, OFDM 6 and HT MCS 0-7
    (short GI where the station offers it), as the capture saw data at 1, 6, 6.5, 7.2, 13 and
    14.4 Mbit/s and never at 2, 5.5, 11 or the other OFDM rates; HE MCS 0 up for an HE station
    (**guess**). AGBS (mt76 selects it for the MT7915: `algo` 4 in `mt7915_mcu_bss_ra_tlv`,
    [mt7915/mcu.c][mt7915-mcu-612]; `RATE_ALG_AGBS` 4 in [ra_ctrl.h][mtwifi-ra]) judges the rate
    every 500 ms and 100 ms after a change (`interval`, `fast_interval` in the same function;
    `DEF_RA_TIME_INTRVAL`, `DEF_QUICK_RA_TIME_INTERVAL`): one down above 30 % of failed
    transmissions in the interval, one up under 10 % (the firmware table's `TrainDown` and
    `TrainUp` are not public: **guesses**). And a frame delivered at an entry below the chosen
    rate moves the chosen rate there at once: in the traced 50 ms stall the next frames went at
    1 Mbit/s right after one was delivered at 1 Mbit/s (inferred; AGBS's quick response is in
    the firmware). After a held ring the rate thus starts at legacy rates and climbs one step
    per quick interval.
  - *Against the capture* (the stall table above). Lowest rate: as the hardware from 30 ms on (1
    Mbit/s); at 20 ms MCS 0 in five stalls and 6 Mbit/s in one, the hardware 6 in both stalls
    that met the ring. Unanswered A-MPDU attempts in a row: 4-6 against 4-9. The legacy rates
    after the release last 211-223 ms (1 Mbit/s for a quick interval, then 6), the hardware's
    57-149 ms in the median (11 at 20 ms, up to 496): longer, and the traced 50 ms stall went
    from 1 to 6 Mbit/s and MCS 0 within 55-90 ms, so AGBS climbs faster than one step per
    100 ms in some way not known. Given up: a frame after 80-118 ms of unanswered tries, one per
    stall; the hardware gave the first up after 24-46 ms and 2-3 in a 200 ms stall. In the
    capture a frame given up had at most 1-3 transmissions at 1 Mbit/s after 6-9 A-MPDU attempts
    and two at 6 Mbit/s, fewer than 15 seen: the rest are transmissions the sniffer missed (it
    caught 79-86 % of exchanges) or tries in exchanges whose block-ack left the frame out. The
    model counts all 15 and spends 7 of them at 1 Mbit/s, 12 ms each. Which of the hardware's
    transmissions the capture misses is what proposal 3 would settle; the numbers here were not
    fitted to it.
  - *Proofs:* world tests (`mediateks_table_falls_per_mpdu_through_mcs0_to_single_legacy_frames`,
    `mediateks_firmware_starts_where_a_frame_was_delivered_and_climbs_per_quick_interval`,
    `mediatek_falls_per_mpdu_and_gives_the_frames_of_an_a_mpdu_up_one_at_a_time`), the stall
    experiment above, and `core2-v1.3/uplink-jump`: the TCP acknowledgements now reach the
    station through the jump (the first after it on its fourth transmission, at MCS 0, 2 ms
    in), the upload goes on at 330 kB/s as before, and the rate swings between MCS 0 and MCS 3
    (7.2-28.8 Mbit/s) every 300 ms at 90 m. The HE proofs of the C5 and C6 still get every MPDU
    at HE MCS 7.

- **Step 4** (built, one access point): `crates/world/src/radio.rs`. The first world command
  (`world <cmd>` in `--script`, `{"t":"world","cmd":...}` on the page and the API) puts the access
  point at the origin and the device 2 m east on a radio medium; until then the link stays the
  fixed one. Positions in metres and floors, straight-line movement at a speed, walls with a
  material, TGax or single-slope log-distance path loss, σ 5 dB shadowing per link from the seed,
  thermal noise with a 7 dB noise figure plus interferers on overlapping channels (above -82 dBm
  they hold the medium), and per-MPDU errors from the SNR: 10 % PER at the standard's minimum
  sensitivity for each rate, a bit error rate falling two decades per dB around it (**guess**). The firmware's
  `rx_ctrl` RSSI and noise floor come from the medium, frames lost on it are not delivered (no
  ACK, no block-ack: the access point retries and Minstrel reacts), and the station's frames reach
  the access point by the same PER with up to 7 tries (**guess**; a single try at the rate the
  library chose since step 5's third part). The page's WiFi tab takes
  world commands and shows RSSI, SNR, positions and the data rate; the API's state carries them.
  Proof: UIFlow2 on Core2 walking away at 5 m/s from 2 m reports `w.status('rssi')` -26, -55,
  -66, -76, -83, -87, -90, -93 dBm as the model gives, down to the noise. Not reached: the beacon
  timeout (reason 200) at the cell edge. The firmware keeps the last RSSI and stays associated
  for minutes without a beacon: its beacon-loss detection (likely a MAC timer or the transmit
  error bits of its null frames) is not modelled.
- **Virtual endpoints and boundary 2** (built): `crates/world/src/net/endpoint.rs` puts a TCP/UDP
  source, a sink, an echo and an HTTP server (`GET /N` answers N bytes) at 10.0.2.100-103, with
  the NAT's TCP in front of them and nothing from the host: in closed mode (`--no-internet`) a
  3 MB download from the source runs at 22.6 Mbit/s with equal instruction counts run after run.
  `--record` also writes the page's and the API's input with the cycle it was applied at, and
  `--replay` applies it at that cycle instead of what the page sends: a session driven through the
  API in real time (Ctrl-C, `print(6*7)`, a touch) replays under `--fast` with the same
  instruction count. A replay needs the page server running, as the recording had: it shapes when
  input is polled.
- **Step 7, 802.11k/v/r** (built): the `enterprise` profile runs what hostapd runs with
  `rrm_neighbor_report`, `bss_transition` and `wpa_key_mgmt=WPA-PSK FT-PSK` with
  `ft_psk_generate_local`.
  - **Advertising.** RM Enabled Capabilities with neighbour reports, Extended Capabilities with
    BSS Transition, FT-PSK beside PSK in the RSNE, and a Mobility Domain element
    (802.11-2020 9.4.2.44, 9.4.2.26, 9.4.2.24, 9.4.2.45).
  - **802.11k.** A Neighbor Report Request gets the other access points of the SSID.
  - **802.11v.** A BSS Transition Management Query gets hostapd's answer: a request with no
    candidates. `world ap AP1 btm AP2 [disassoc=N]` sends a request with AP2 as the preferred
    candidate and disassociation imminent. After N beacon intervals (`N * beacon_int * 128/125`
    ms, hostapd's wnm_ap.c `set_disassoc_timer`) the access point disassociates with reason 2
    (sta_info.c `ap_handle_timer`).
  - **802.11r, initial association.** A station that picks FT-PSK gets the initial mobility
    domain association: an FTE with R0KH-ID and R1KH-ID in the association response, and a
    four-way handshake with key descriptor version 3 (AES-128-CMAC). Its PTK comes from the FT
    hierarchy: PMK-R0, PMK-R1 and PTK through the 802.11 KDF with SHA-256 (12.7.1.7; hostapd's
    `wpa_derive_pmk_r0`, `wpa_derive_pmk_r1`, `wpa_pmk_r1_to_ptk`). Message 3 carries PMKR1Name,
    the MDE, the FTE and the two timeout intervals.
  - **802.11r, transition.** FT authentication (algorithm 2) at another access point of the
    domain derives PMK-R0 from the passphrase with the R0KH-ID the station names, checks
    PMKR0Name, and answers with its ANonce. The reassociation's MIC (sequence 5) is checked, and
    the response carries its own MIC (sequence 6) and the group key wrapped with the KEK; the
    keys are in place with no four-way handshake.
  - **ESP-IDF's elements.** ESP-IDF's station sends its plain RSNE before the FT one, so the
    last of each element counts, as in hostapd's parsers.
  - **Crypto.** SHA-256, HMAC-SHA256, the KDF and AES-128-CMAC are in `esp-periph::crypto`,
    checked against FIPS 180-4, RFC 4231 and RFC 4493 vectors. hostapd has no KDF vector, so the
    KDF is checked against Python's hashlib.
  - **Proof.** ESP-IDF v5.5's `examples/wifi/roaming/roaming_11kvr`, built for the ESP32 and the
    S3 (stored under `ai.tmp/firmware/test/esp-idf-roaming-11kvr/` with its sdkconfig and a
    note), on the Core2 and the CoreS3 with AP2 of the SSID 20 m further away on channel 11:
    - it connects to AP1 as "WPA2-PSK-FT";
    - it reports "RRM supported", "BTM supported" and a neighbour report naming AP2 on
      channel 11;
    - at `world ap AP1 btm AP2` it answers status 0, sends FT authentication and reassociation
      to AP2 (no EAPOL), and logs "connected with M5EMU ... 02:53:49:4d:00:02" 20 ms (ESP32) or
      30 ms (S3) after "disconnected reason=207";
    - it then renews DHCP through AP2 with protected frames.
  - **UIFlow2.** It turns none of this on. On a BTM request it is disassociated when the timer
    runs out and authenticates with AP1 again. On AP loss it roams: with AP2 of the same SSID
    on channel 11, `world ap AP1 off` makes it lose AP1's beacons, scan, and associate with AP2
    (connected, channel 11, -51 dBm at 15 m) about 9.7 s later.
- **Step 6** (built): several access points (`world ap AP2 ssid=Lab psk=... chan=11 at 30,0`;
  the first is AP1), each with its own position on the medium, switched off and on (`ap AP1
  off`), and deauthenticating on command (`ap AP1 deauth reason=3`). The station's channel is
  the one its last probe request names (DS parameter set) or the one of the access point it
  addresses (an approximation: the RF registers are not decoded); it hears only access points
  on it. The access point the station associates with becomes the serving one. A message 2
  whose MIC does not verify is dropped, message 1 goes again after 100 ms and then every second,
  four times in all, and then the station is deauthenticated with reason 15 (hostapd's
  `wpa_auth.c` timers). `net captive on` puts a captive portal in front: every name resolves to
  10.0.2.104, which answers HTTP with a 302 until a POST, and other traffic to the outside is
  refused. Proof, UIFlow2 on Core2: `w.scan()` lists `M5EMU` on channel 6 at -34 dBm and `Lab`
  on 11 at -59 dBm as the model gives for 5 m and 25 m; a wrong passphrase ends in status 15
  (the firmware's own handshake timeout comes after three copies of message 1); with the
  portal on a GET gets the 302, a POST gets in and the network is reachable again; `ap AP1
  off` leaves the station disconnected and finding no access point (status 201).
- **Step 5, second part** (built, ESP32): the outcome of each transmission reaches the WiFi
  library. `lmacProcessTxComplete` (libpp's `lmac.o`) reads a status word per TX slot at
  0x3FF7_4270 - 0x3C × slot (`hal_mac_get_txq_pmd`) and dispatches on bits 15:12: 0 success,
  1 RTS error, 2 CTS timeout, 4 TX error, 5 ACK timeout. The adapter writes 5 when the medium
  lost the frame on all its tries. That is what makes the library notice a lost access point:
  its 6 s beacon timeout (`sta_reset_beacon_timeout`, armed for the inactive time) is re-armed by
  every received management frame (`sta_recv_mgmt`) and by every acknowledged data frame
  (`pm_tx_data_done_process`), so with every frame "acknowledged" it never ran out. The error
  model also changed: a frame is lost by its bits (a BER that gives 10 % PER at the threshold),
  so short frames do not survive far below it as they did with a length-scaled PER curve.
  Proof: MicroStation walking away at 5 m/s logs `wifi: disconnected, reason BeaconTimeout`
  after `cnx_beacon_timeout_process` and five `send_ap_probe` calls (traced with
  `M5EMU_TRACE_FN`), then finds no access point; UIFlow2's `w.status('rssi')` raises "Wifi Not
  Connected" at the same point. The S3, C3, C6 and C5 report the outcome the same way: their
  `lmacProcessTxComplete` has the same jump table (0 success, 5 ACK timeout). The S3 and C3 read
  the status word through `hal_mac_get_txq_pmd` at 0x6003_4320 - 76 × queue. The C6 and C5 read it
  through `hal_mac_get_txq_complete` at 0x600A_54E8 - 116 × queue and 0x600A_5514 - 120 × queue.
  Proof: UIFlow2 on the CoreS3, out of range at 400 m, reports status 200 (beacon timeout).
  MicroPython 1.29 on the C5 board, after connecting, does the same (below). The C3 and C6 have
  no board to run firmware on yet; their tests check the status word.
  Making the C5 connect at all took three fixes:
  - its receive header is MAC version 3's 64-byte `esp_wifi_rxctrl_t`, not the C6's 92 bytes,
    so the library had read the frame length from the wrong word and dropped every frame;
  - its PHY's channel switch waits for a done bit that the model now latches;
  - its AES block now runs through the AHB DMA, which the supplicant needs to unwrap the group
    key in message 3.
  The rate the PLCP words ask for is decoded since (step 5, third part, below).
- **Step 5, third part** (built): the station transmits at the rate its library chose. ESP-IDF's
  `mac_tx_set_plcp1` (libpp, v5.5) writes the slot's PLCP1 word before the slot starts: bits 11:0
  the length, bits 16:12 the `wifi_phy_rate_t` code (above 0x1F modulo 32), bit 25 HT (the C6 and
  C5: bits 26:25 HT, HE or VHT). The words are at 0x3FF7_4258 - 0x3C × slot (ESP32),
  0x6003_42F8 - 76 × slot (S3), 0x600A_5488 - 116 × queue (C6) and 0x600A_54B0 - 120 × queue
  (C5); `esp_soc::rx_ctrl::tx_phy` turns them into the PHY the medium judges the frame by
  (MCS 8 and 9 of the C6's and C5's HE codes as HT MCS 7: the world's access point is HT). The
  station now tries a frame once and reports the outcome: the library retries itself
  (`lmacProcessAckTimeout` -> `lmacProcessShortRetryFail`/`LongRetryFail` -> `lmacRetryTxFrame`)
  and chooses the rate again; before, the world tried up to 7 times at a fixed rate. `--debug
  air` prints each change of the station's data rate, and the run's summary counts its data
  frames by rate. Proof (`core2-v1.3/uplink`, seed 1): UIFlow2 on the Core2, placed 30, 60 or
  90 m from the access point before it associates, uploads 292 kB to the world's sink; the
  library sends at 52, 26 and 13 Mbit/s (MCS 5, 3, 1) and the upload takes 136, 274 and 412 ms;
  at 2 m it sends at 72.2 Mbit/s (MCS 7, short GI). The CoreS3 does the same (72.2 Mbit/s at 2 m,
  13 at 90 m).
- **Step 5, fourth part** (built): the rest of the transmit result word, and the C3 and S31.
  - **What the library reads.** `hal_mac_get_txq_pmd` (libpp of ESP-IDF v5.5, ESP32) copies the
    slot's word bytewise: bits 7:0 (passed to `lmacProcessTxRtsError`/`lmacProcessTxError`),
    15:8 (the status in 15:12), 23:16 (127, "unknown", unless bit 24 is set), 31:24.
    `lmacProcessTxSuccess(slot, bits 23:16)` stores the byte as the ACK's SNR in the frame's
    control block (+13); `lmacTxDone` -> `rcUpdateTxDone` hands it to `rcUpdateAckSnr`, which keeps
    the last value and an average (3/4 old) in the rate-control block (+0, +1), and passes the
    frame's retry count (+5, counted by `lmacProcessShortRetryFail`) to `rcTxUpdatePer`: 5 or more
    retries add 1 to a penalty, 8 or more 2, under 3 clear it, and at 7 `rcLowerSched` steps the rate
    down; a frame that reaches its retry limit counts as the schedule's full tries. Every update
    interval (`trc_calc_duration` over 125 ms, 100 frames) `rcUpdateRate` asks `rssi_margin(average
    SNR, rate)` whether the rate has the SNR it needs: thresholds from 8 dB (1 Mbit/s) to 33 dB, the
    margin (SNR - threshold) / 2 × 3 capped at 32; without margin it lowers the schedule. The S3's
    and C3's reader takes bits 23:16 whatever bit 24 says (it clears that bit), the C5's
    `hal_mac_get_txq_complete` takes them as byte 2, the S31's reads the same word (+0x153C).
  - **The model** (`world::TxOutcome::result_word`): an acknowledged frame reports the SNR at
    which the station heard the access point's ACK, from the same path a SIFS after the frame
    (the configured RSSI over the noise floor on the fixed link), with bit 24; a lost one ACK
    timeout. The retry counts are the library's own: it retries each frame itself.
  - **C3 and S31.** The C3's `mac_tx_set_plcp1` writes the S3's word at the S3's address
    (0x6003_42F8 - 76 × slot); the S31's writes the C5's fields at 0x2010_54D8 - 124 × queue. Both
    now send at the rate their library chose.
  - **Proofs.** `core2-v1.3/uplink-walk`: UIFlow2 uploads to the world's sink while the device
    walks from 2 to 100 m at 10 m/s; the station steps down from 72.2 Mbit/s through 65, 58.5, 52,
    39, 26 and 19.5 to 13 and moves 1.2 MB in its last 2 s at 100 m (4.8 Mbit/s). `kevin-c3/uplink`
    and `esp32-s31-function-coreboard-1/uplink`: ESP-IDF's `scripts/idf-example/tcp_upload` 60 m
    from the access point sends at 26 Mbit/s (C3) and at 52 down to 19.5 (S31). With the SNR the
    walk runs about as before: the v5.5 library stepped down on its retry counts already, the
    earlier stall was not the station's.
  - **What stalls instead.** Moved at once from 2 to 90 m (no walk), an upload stops: the
    station's frames go out along its retry schedule (72.2, 58.5, then 6 Mbit/s) and arrive, but
    the access point's Minstrel keeps sending the TCP acknowledgements at 52-65 Mbit/s, where none
    arrives. Its probabilities only fall by the EWMA in intervals with attempts, the stalled TCP
    sends a frame per retransmission timeout, and sampling probes only rates above the best one,
    so no slower rate is tried for many seconds. Read against Linux since: [Rate control as
    Linux runs it](#rate-control-as-linux-runs-it).
- <a id="rate-control-as-linux-runs-it"></a>**Rate control as Linux runs it** (built). The
  stall above came from a Minstrel-HT written from its documented rules. Read against Linux
  v6.12 ([rc80211_minstrel_ht.c][minstrel-612], [rate.c][rate-612], ath9k's
  [xmit.c][ath9k-xmit-612] and [main.c][ath9k-main-612]), it differed where a sudden fall is
  decided, and `crates/world/src/wifi/rate.rs` now does what Linux does (described under [Rate
  control](#rate-control), reimplemented, not copied):
  - a rate's probability goes through a second-order low-pass filter in each 50 ms interval
    that had attempts, not the old EWMA: a rate that always worked falls 100, 71, 34, 3 % over
    three intervals of failures (the first stays at 100 % when the filter has no older output);
  - a rate never tried takes the best probability of the faster tried rates of its group, so
    the slower rates under a failing one count as good and take its place one table at a time;
    with nothing above 10 % every entry is HT MCS 0, which is also where a new station starts,
    sampling its way up;
  - the table is max_tp[0], max_tp[1], max_tp[2] and max_prob, a sample goes in front of entries
    1-3, and no sample is slower than the table's slowest rate;
  - the fast downgrade is Linux's "sudden death" check, which moves max_tp[0] to the best rate of
    the next lower group (short GI to long GI), not to a slower rate of its group;
  - ath9k tells the rate control of an aggregate only once one of its subframes completed,
    acknowledged or given up (`rc_update` in `ath_tx_complete_aggr`): an unanswered aggregate
    that is sent again reports nothing. A subframe is given up once its retries before a series
    reach 30, so after 40 tries with series of 10 (the check comes before `ath_tx_set_retry`
    adds);
  - the short-GI group is used when the station's HT capabilities offer it (the ESP32's do):
    data to it goes up to 72.2 Mbit/s.

  The Broadcom guesses keep the stepper, which sees every aggregate (firmware rate control, its
  rules unpublished); the MediaTek profiles run MediaTek's MAC and AGBS since ([above](#mediateks-mac-and-firmware)). Proofs (`core2-v1.3/downlink-jump`, `/uplink-jump`) and numbers, UIFlow2
  on the Core2, seed 1, the device moved at once from 2 to 90 m 1.3 s into a TCP transfer:

  | Transfer, profile | Before | Now |
  |---|---|---|
  | download from the world's source, `openwrt-ath9k` | nothing more in 12 s | resumes after 1.9 s |
  | upload to the world's sink, `openwrt-ath9k` | nothing more in 25 s | resumes after 94 s |
  | upload, `consumer-broadcom` (and before MediaTek's MAC, `openwrt-mt7915`, `keenetic-kn1011`) | (same stepper) | resumes after 1.2 s, 305 kB/s |
  | upload, `openwrt-mt7915`, `keenetic-kn1011`, MediaTek's MAC (December 19) | | never stops: each acknowledgement falls to MCS 0 on its own, 330 kB/s |

  (Measured before the block-ack window and the RTS/CTS of fallback entries changed, below;
  the proofs still pass.)

  - **Download.** The source retransmits every 0.3 s; each retransmission's frames complete
    (given up) and the access point walks from 72.2 to 21.6 Mbit/s (MCS 2, short GI), the rate
    it settles on when the device is at 90 m from the start. The transfer stays slow (22 kB/s)
    for 34 s more: the ESP32's own library keeps starting each of its TCP acknowledgements at
    72.2 Mbit/s and dozes between them; once it steps down (26, 19.5 Mbit/s) the download runs
    at 870 kB/s, as from the start at 90 m. That part is the station's library.
  - **Upload, ath9k.** The access point has nothing to send but TCP acknowledgements, one per
    lwIP retransmission (1, 3, 6, 12, 24 and 48 s apart), and each gives Minstrel one status when
    it is given up. Minstrel needs about three intervals with attempts per rate it leaves and never
    samples below its table, so the sixth retransmission, 94 s after the jump, is the first to
    arrive (at 28.8 Mbit/s, MCS 3 with short GI). This is what Linux does with this traffic;
    a walk (`uplink-walk`) never stalls.
  - **The block-ack window** (built since: [The transmit window of a block-ack
    agreement](#the-transmit-window-of-a-block-ack-agreement)).

- <a id="the-transmit-window-of-a-block-ack-agreement"></a>**The transmit window of a block-ack
  agreement** (built). 802.11 bounds the originator by the Buffer Size the recipient gives in
  its ADDBA response (9.4.1.14). mac80211 keeps that size, capped at the hardware's
  `max_tx_aggregation_subframes`, and hands it to the driver as `params.buf_size` when the
  session becomes operational ([agg-tx.c][agg-tx-612], `ieee80211_process_addba_resp`,
  `ieee80211_agg_tx_operational`); it enforces nothing itself, because the driver forms the
  aggregates. What the drivers do with it:
  - **ath9k** does not read it. On `IEEE80211_AMPDU_TX_OPERATIONAL` it sets the window to
    `IEEE80211_MIN_AMPDU_BUF << ampdu_factor`, 8 shifted by the station's A-MPDU length
    exponent ([main.c][ath9k-main-612], `ath9k_ampdu_action`). `ath_tx_form_aggr` stops an
    aggregate at half of that (`h_baw`), and `BAW_WITHIN` keeps every subframe inside it
    ([xmit.c][ath9k-xmit-612]). The previous note here took the ESP32's exponent to be 3 (a
    window of 64); the ESP32's association request says 0, in both ESP-IDF's library (UIFlow2)
    and esp-radio's (MicroStation): A-MPDUs of at most 8191 bytes. So ath9k's window with an
    ESP32 is 8, and its A-MPDUs take at most 4 subframes; the model had taken 6 and the 8191
    bytes, which allow 5. `[emu] air` now prints "block-ack window 8 (the station's 6)".
  - **mt76** hands the size to the MT7915's firmware as the session's `ba_winsize`
    ([mt76_connac_mcu.c][mt76-connac-612]), so `openwrt-mt7915` keeps the station's 6;
    `keenetic-kn1011` (MediaTek's own driver) and the Broadcom guesses keep it too
    (`profile::BaWindow`).
  - **The ESP32's MAC** answers with a 64-frame scoreboard whatever its Buffer Size: its
    BlockAck starts at the last frame received minus 63, every received frame set (MicroStation's
    capture below). The station never sees more than ath9k's 8 here, so nothing depends on it.
  Proof: a world unit test (`ath9k_sizes_its_window_from_the_a_mpdu_exponent_not_the_buffer_size`)
  and the bench rows below.

- **Step 5, first part** (built): the S3, C3 and C6 adapters, like the ESP32's, complete a
  transmission when its exchange (contention, airtime, SIFS, ACK) is over, not at once. Not
  yet: the outcome from the access point's SNR, PLCP rate decoding and the error bits (they need
  the radio medium of step 4 and a trace of the blob's `lmac` retry path).

- **Step 11, BLE on the medium** (built: advertising, scanning and connections, as a peripheral
  and as a central, on the S3's, C3's and classic ESP32's own controllers; advertising, scanning
  and connections as a peripheral on the C6's and C5's; all of it through `--ble`'s
  packet-level one). `crates/world/src/ble.rs`,
  `crates/world/src/ble/link.rs`.
  - **Peers.** `world ble NAME beacon|ibeacon|sensor|phone [at X,Y] [tx=DBM] [interval=MS] ...`
    puts an advertiser on the medium: its events are `advInterval` + a 0-10 ms `advDelay` apart
    (Core v5.4 Vol 6 Part B 4.4.2.2), each on 37, 38 and 39. The RSSI comes from the same path
    loss and walls as WiFi with the peer's own shadowing draw; a PDU is lost by the SNR in a
    1 MHz channel (-97 dBm sensitivity, the S3 datasheet's, at 30.8 % PER for 37 bytes) and by
    the share of a WiFi interferer that falls into it. Whether one arrives is a draw from (seed,
    peer, event, channel): asking in other windows gives the same answer. `ble central at X,Y`
    places the phone that connects.
  - **The seam** (`world::ble::BleAir`) is the link layer's: the advertising PDUs a receiver
    takes in on a channel in a window, the answer to a SCAN_REQ, the device's own advertising.
  - **The S3's controller.** The factory images of the Waveshare RLCD-4.2 and Touch-LCD-3.49
    hung in ROM's `r_rwip_time_get` (S3 0x4002bd50), polling the clock latch at 0x6003101c.
    The S3's link controller is the C3's: the same registers at 0x6003_1000, the same ROM code
    (`r_rwip_time_get`, `r_emi_get_mem_addr_by_offset` at S3 0x4000a360 / C3 0x40006976) and a
    byte-equal `em_base_reg_lut` (S3 0x3ff1f526, C3 0x3ff1f518). So the C3's model moved to
    `esp_soc::ble::lc` and serves both, enabled on the S3 when the firmware first touches the
    block (source 8, `ETS_RWBLE_INTR_SOURCE`). The S3's `ip_funcs` table, read from a running
    controller, maps the interrupt bits: 1 TX (`r_sch_prog_tx_isr`), 2 RX
    (`r_sch_prog_rx_isr`), 5 end of event (the app's end ISR), 6 skip.
  - **Scanning.** A scan event is control structure format 9 (`r_lld_scan_start`): the window
    in CS+26 (`r_lld_scan_sched`: 625 µs slots with bit 15, else µs), the receive descriptors
    from RXDESCPTR (+0x24, EM 0x1000) along their links, laid out as ROM's readers take them
    apart (`r_lld_rxdesc_check`, `r_lld_scan_process_pkt_rx`, `_legacy_adv`, `_adv_rep`: the
    done bit, the link label, the error bits, the header, the RSSI through
    `r_rf_rssi_convert`, the payload in the buffer at +18). The event is set started (state 2,
    which `r_sch_prog_rx_isr` asserts), each PDU raises RX at its last bit, a scannable one in
    an active scan gets a SCAN_REQ and the world's SCAN_RSP, and the window's end raises END.
    Format 8 is a passive scan (NimBLE, MicroPython's `gap_scan`), 9 an active one (Bluedroid's
    GATTC demo). Guesses: the core hops 37, 38, 39 from window to window (CS+22 is a constant
    0x8027 and the channel field ROM writes stays zero on the S3), the channel and timestamp
    fields of a descriptor.
  - **Proofs.** The two factory images run to their test screens and count the world's three
    peers (RLCD-4.2 "BLE : 3", Touch-LCD-3.49 "scan: (3,1)"; new regression proofs `factory`).
    ESPHome on the Home Assistant Voice PE and the ReSpeaker Lite, which stopped after setup,
    now enable BLE and advertise Improv (their `setup` proofs check it).
    ESP-IDF v5.5's `ble_ibeacon` receiver on the CoreS3 (`ai.tmp/firmware/test/esp-idf-ble-ibeacon/`)
    prints each iBeacon's major, minor and "RSSI of packet" -40 and -62 dBm, the model's for
    1 m at 0 dBm and 11.2 m at 4 dBm. NimBLE's `blehr` with `--ble`
    (`ai.tmp/firmware/test/esp-idf-blehr/`): the world's central connects, discovers the four
    services, reads the device name and the body sensor location, subscribes and gets a
    heart-rate notification each second; walked to 300 m it is lost after the 5 s supervision
    timeout ("disconnect; reason=520", 0x208).
  - **Cost.** None for firmware that does not start BLE (the core joins the device set at its
    first register access). xiaozhi on the RLCD-4.2 runs the same instructions in the same time (7.6 s user
    for 15 s, before and after). The factory image scanning for 3.5 s with three peers takes 4.5 s
    user for 12 s, as without peers (0.9 % more instructions: the firmware's own report handling).
  - **The C6 on the medium** (packet level). The C6's native NimBLE transport (`--ble` with the
    application's ELF, the packet-level controller in place of the chip's own) now steps the
    world's air as the S3's does: its advertising goes on the medium, the central's RSSI and
    link loss follow distance. The controller learned the extended advertising commands
    (Core v5.4 Vol 4 Part E 7.8.53-7.8.61: set parameters, data, enable; an extended set goes on
    the air as the legacy PDU of its kind, **guess**), the resolving list, data length and PHY
    preferences (accepted), and reports a connection to an extended advertiser with LE Enhanced
    Connection Complete and LE Advertising Set Terminated. ESP-IDF v5.5 images (`v5.5`, no patch
    level) are accepted. Proof (`esp32-c6-lcd-1.69/bleprph`): ESP-IDF v5.5's `bleprph` advertises
    (extended), the world's central connects, discovers its services (1800, 1801, 1811, the
    custom one) and reads the device name "nimble-bleprph".
  - **The C5 at the packet level, and scanning** (built). The native transport is generic over
    the bus (`esp32c6::ble::NativeBus`): the C5's application reaches its controller through the
    same entry points (`esp_bt_controller_*`, `ble_transport_to_ll_*_impl`,
    `r_ble_hci_trans_buf_*`, read off ESP-IDF v5.5's bleprph for both), so `--ble` replaces the
    C5's controller as it does the C6's. Proof (`esp32-c5-touch-lcd-1.69/bleprph`): the C5 board's
    bleprph advertises, the world's central connects, discovers its services and reads its name.
    The packet-level controller also takes LE Set Extended Scan Parameters and Enable (Core v5.4
    Vol 4 Part E 7.8.64-65) and answers with LE Extended Advertising Reports of the world's legacy
    PDUs (a unit test; the duration and period are not timed: the scan runs until disabled, a
    **guess** at what a host asking for none wants). Proof (`esp32-c6-lcd-1.69/ble-scan`): a NimBLE
    observer (`scripts/idf-example/ble_scan`) on the C6 board hears the world's beacon 3 m away at
    -38 dBm and its iBeacon 12 m away at -71 dBm. The C6's and C5's own controllers: below.
  - **The link layer in the world** (built, `world::ble::link`). The world's central (`ble
    central at X,Y [interval=MS]`, the phone) and a world peer the device connects to speak data
    channel PDUs, so a controller model that runs the firmware's own link layer can be connected
    to. The central answers the device's connectable ADV_IND T_IFS after it with a CONNECT_IND
    (Core v5.4 Vol 6 Part B 2.3.3.1): a random access address that keeps the rules of 2.1.2, a
    random CRC initialisation value and hop increment (5-16), all 37 data channels, WinSize 2,
    WinOffset 0, a 30 ms interval (**guess**: what phones ask for varies), a 5 s supervision
    timeout, ChSel when the advertiser set it. It sends the first PDU of each event at its anchor
    (transmitWindowDelay 1.25 ms + WinOffset after the CONNECT_IND, then every interval: 4.5.3,
    4.5.1), on the channel of Channel Selection Algorithm #1 or #2 (4.5.8, checked against the
    spec's sample data of Vol 6 Part C 3), acknowledges with SN/NESN and sends an unacknowledged
    PDU again (4.5.9), goes on within an event while either side set MD in its last PDU
    (4.5.6), and loses the link after six intervals without a PDU before it is established
    (0x3e) and after the supervision timeout after (0x08). Its clock runs off the device's by a
    draw of -20..+20 ppm (**guess** at the spread; it declares 31-50 ppm), so its anchors drift
    and the device's slave has to follow them; a world peripheral's clock drifts likewise, and
    it resynchronises to the device's first PDU of every event and widens its window by both
    sleep clock accuracies times the time since that anchor (4.5.7) plus 32 µs. It starts the feature exchange and then the version exchange as phones
    do, answers feature, version, length and ping requests (LL_UNKNOWN_RSP otherwise), ends the
    link on LL_TERMINATE_IND once acknowledged, and accepts an L2CAP Connection Parameter Update
    Request with LL_CONNECTION_UPDATE_IND six events ahead. Every PDU's loss is the medium's
    (RSSI and SNR, the coexistence arbiter). The sources are the Core specification and Apache
    NimBLE's controller as ESP-IDF v5.5 ships it (`ble_ll_conn.c`, `ble_ll_utils.c`,
    `ble_ll_ctrl.h`, esp-nimble cc3ac5416b46). The phone's GATT client (`ble connect|discover|
    read|write|subscribe`, esp_soc's peer) reaches the central through `BleAir`'s host methods
    when the device runs its own controller. A world peripheral (a `sensor` or `phone` peer the
    device connects to with a CONNECT_IND) runs the same link layer with a small GATT server
    (Generic Access, the sensor's Heart Rate service); no controller model initiates yet.
  - **Connections on the S3's and C3's own controller** (built). Read off the C3 ROM, the S3
    ROM and ESP-IDF v5.5's controller library (its replacements of `ip_funcs` slots:
    `r_lld_adv_pkt_rx_connect_ind_hack`, `r_lld_con_sched_hack`, `r_lld_con_tx_eco`, ...):
    - an advertising event listens T_IFS after a connectable PDU; a CONNECT_IND for its AdvA
      (the core filters: `r_lld_adv_pkt_rx_connect_ind`, C3 0x40016012, checks neither the
      address nor the filter policy) goes into a receive descriptor and ends the event;
      software takes it at END (`r_lld_adv_frm_cbk` returns at once for RX, C3 0x400175be);
    - a descriptor's timestamp (+8, +10, +12) is the PDU's sync word: ROM subtracts twice
      `exp_sync_pos[rate]` half-µs (`r_lld_adv_pkt_rx_connect_post`, `r_lld_con_rx_sync_time_
      update`), which the library's `r_lld_core_init` sets to ((REG 0x90 >> 8) & 0x7f) + 40 µs
      on 1M. It had been the last bit's time; scan reports carry the same stamp now;
    - a slave connection event is control structure format 3 (`r_lld_con_start`: 2 + (role !=
      0)): the access address at CS+12, the unmapped CSA #1 channel in CS+22 bits 5:0 (bit 14:
      CSA #2, computed by the core from the event counter CS+80), the channel map in CS+34..38,
      the TX descriptors from CS+28 (0x1400 + 126 x link, linked in a ring), the receive window
      as twice CS+26 from the event's start (the scheduler puts the start half a window before
      the anchor); the core answers T_IFS after the master's PDU, the TX descriptor software
      handed over (+0 bit 15 clear) or an empty PDU, with its own SN/NESN, and continues while
      either MD is set; it raises RX for every PDU it takes (software resynchronises the anchor
      and refreshes supervision only from descriptors), and TX when a descriptor is acknowledged
      (it sets its done bit; `r_lld_con_tx` frees done descriptors from the TX interrupt);
    - CS+26 and ET+10 with bit 15 count 312.5 µs units (`r_lld_scan_sched` and `r_sch_prog_push`
      build them as bit 15 | ceil(half-µs / 625)), not 625 µs: scan windows were twice as long
      as programmed;
    - the BT controller's ROM data (`.data_btdm`, 12 bytes: the MISC task's handler table, which
      frees an ACL buffer released in the link controller's interrupt) is copied by ROM's
      `btdm_controller_rom_data_init` from where `_data_start_btdm_rom` points, past what the
      ROM ELFs hold (S3 0x40057d28, C3 0x4005966c); the image is now placed there, as on the
      ESP32. Without it every ACL response leaked a buffer and the link stalled after ten.
    The C3's link controller now joins its device set at the firmware's first access, as the
    S3's does (it had been enabled only through the machine API).
    Checked since against RivieraWaves' register headers of the same BLE 5.0 core (Atmosic's
    ATM22xx SDK, [reg_em_ble_cs.h](https://github.com/iarsystems/ewarm-atmosic-example-projects/blob/14987e6f27107f5f7a01ad2e616f07cf26f91832/ATM2/ATM22xx-x1x/include/reg_ble/reg_em_ble_cs.h), [reg_em_ble_rx_desc.h](https://github.com/iarsystems/ewarm-atmosic-example-projects/blob/14987e6f27107f5f7a01ad2e616f07cf26f91832/ATM2/ATM22xx-x1x/include/reg_ble/reg_em_ble_rx_desc.h):
    90-byte control structures and 20-byte receive descriptors, field for field the C3's): the
    core keeps SN, NESN and LASTEMPTY in TXRXCNTL (CS+24, bits 13, 12, 14), which
    `r_lld_con_start` zeroes (C3 0x4001ba6c), and moves TXDESCPTR (CS+28) as descriptors are
    acknowledged (TXDONE, +0 bit 15); HOPCNTL bit 14 selects CSA #2; status bit 6 is SN_ERR. The
    model had kept the sequence numbers in a hidden copy and now keeps them there.
    **Inferred** (ROM never reads it): that CS+26 is half the window. Proofs
    (`cores3/bleprph`, `esp-hi/bleprph`): ESP-IDF v5.5's NimBLE `bleprph` on the S3 and the C3
    without `--ble`: the world's central connects ("connection established; status=0"),
    discovers the four services, their characteristics and descriptors, and reads the device
    name "nimble-bleprph".
  - **The S3's and C3's controller as a central** (built). An initiating event is control
    structure format 14 (`r_lld_init_start`, C3 0x4001f484..4a0: `snez(ext) + 14`): a scan
    window (CS+22, CS+26 as for scanning) in which the core answers only its target's
    connectable PDU (CS+44..50 under filter policy 0, the filter accept list at EM 0xc00 under
    policy 1; ROM takes the first error-free connectable descriptor as the answered one,
    `r_lld_init_process_pkt_rx`, 0x4001de7a) with the CONNECT_IND software prepared in the TX
    descriptor at CS+28 (header +2, LLData at +4 from `r_lld_init_connect_req_pack`; InitA from
    CS+6, AdvA the advertiser's), marks it done and ends the event, with no TX interrupt
    (`r_lld_init_frm_cbk` asserts on one). Software computed WinOffset (CS+30) for a CONNECT_IND
    at the event's start and reads the one sent from CS+68: the core moves it on by the 1.25 ms
    units elapsed, modulo the interval (CS+34) (**guess** at the rounding: the CONNECT_IND's end
    rounded up to 312.5 µs as `r_lld_init_*` rounds it). Master events (format 2) transmit at
    the event's start and listen T_IFS after each PDU, with the same descriptors, sequence
    numbers and interrupts as a slave's. With CSA #1, CS+22 bits 5:0 hold the last event's
    unmapped channel (0 for event 0) and the core adds the hop increment: read from the master's
    events, whose world peer follows Vol 6 Part B 4.5.8.2. Proof (`cores3/blecent`): ESP-IDF
    v5.5's NimBLE `blecent` finds the world's sensor advertising the Alert Notification service,
    connects ("Connection established"), discovers its GATT (the world peer's server) and ends
    the link because the service is not there (reason 534, as it does on hardware with such a
    peer).
  - **The classic ESP32's own controller** (built: advertising and scanning). Its baseband core
    at 0x3FF7_1000 is RivieraWaves' dual-mode BT/BLE 4.2 IP (`crates/soc/esp32/src/btdm/mod.rs`),
    driven by the mask ROM's `r_ld_*` / `r_lld_*` / `r_ea_*` and ESP-IDF's `libbtdm_app`, which
    patches many of them (IDF v3.3's in the M5StickC factory test, v5.5's in the examples). The
    controller first asserted on the core's VERSION (`r_ld_reset` 0x4003c724, "ld.c line 343");
    then it waited in `r_rw_schedule` for DEEPSLCNTL bit 15 (modem sleep). Modelled: identity,
    resets, the native clock (CLKN in 312.5 µs half slots, a half-microsecond fine counter), the
    two halves' interrupt controllers (sources 6 and 7), the event arbiter's fine timer (a slot
    target at +0xb8, `ea_prog_timer` 0x40014f88) and gross timer (+0xb4), the software
    interrupt, deep sleep timed on the low-power clock DPORT_BT_LPCK_DIV_* select, and the BLE
    half's event table: 16 four-byte entries at EM 0 indexed by the slot (`r_lld_evt_schedule`
    0x40047a01), each naming a 90-byte control structure. Format 4/5 advertises: the transmit
    descriptor chain from CS+0x16 (the PDU, then the scan response), AdvA from BDADDR (+0x224),
    ADVCHMAP (+0x290) and ADVTIM (+0x2a0, 1500 µs between channels); then END (bit 3,
    `r_lld_evt_end_isr`). Format 8/9 scans: the window in CS+0x14, the 12-byte receive descriptors
    from RXDESCPTR (+0x22c, EM 0x948) laid out as `r_lld_pdu_rx_handler` reads them, the RX
    interrupt every CS+4[15:12] PDUs (`r_lld_evt_rx`), the event's count in CS+0x54. The core
    joins the device set at its first register access. Guesses: in the README's known
    discrepancies. Proofs: the M5StickC and StickC Plus factory tests get past their Bluetooth
    start to the IMU page (`factory`), and the StickC's BLE page advertises "M5-135"
    (`stickc/ble`); ESP-IDF v5.5's NimBLE blehr advertises on the world's air and the
    `ble_scan` observer hears the world's beacon 3 m away at -38 dBm and its iBeacon 12 m away
    at -71 dBm (`bread-compact-esp32/blehr`, `/ble-scan`).
  - **Connections on the classic ESP32's own controller** (built). The BLE half is RivieraWaves'
    BLE 4.2 core (version 8.0.9), whose exchange memory Beken's BK3435 SDK describes
    ([reg_ble_em_cs.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_cs.h), [reg_ble_em_rx_desc.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_rx_desc.h),
    [reg_ble_em_tx_desc.h](https://github.com/Yulong007/bk3435_BLEMesh_DesignKit/blob/ee1069fba8a137ccea16c3a1c247ec8972248e24/sdk/plactform/src/include/reg_ble_em_tx_desc.h), version 8.0.10): the ESP32's 90-byte
    control structure is that layout with the receive threshold moved into LINK (CS+4 bits
    15..12) and the fields from SYNCWL two bytes lower, as the values `r_lld_con_start` and
    `r_lld_evt_move_to_slave` write from a CONNECT_IND show (access address CS+6, CRC
    initialisation CS+0xa, channel map CS+0x1c..0x20 with 37 good channels, RXMAXBUF 27, event
    counter CS+0x4a):
    - an advertising event takes a CONNECT_IND addressed to it T_IFS after a connectable PDU
      into a receive descriptor and ends; the PDU's sync time goes into BTCNTSYNC0/1 and FCNTSYNC
      (CS+0x4e..0x52), from which `r_lld_evt_move_to_slave` places the transmit window (936 -
      FCNTSYNC µs into the slot: the 312 µs of a CONNECT_IND after its access address, so the
      core times a PDU 40 µs after its first bit);
    - a connection event (format 3 a slave's, 2 a master's) begins FCNTOFFSET (CS+2) µs into
      its slot; with FH_EN the core adds the hop increment to HOPCNTL's channel index (CS+0x10)
      at the start and uses the sum, remapped through the map, as the channel (software steps the
      index for events that did not happen, `r_lld_evt_channel_next` 0x40046aac); a slave listens
      33 µs after the start for RXWINCNTL (CS+0x14: µs, or 625 µs slots with bit 15), which
      `lld_evt_slave_time_compute` (0x40046818) centres on the expected sync; the first PDU
      sets the sync time and EVTRXOK (FCNTSYNC bit 15), which `r_lld_evt_end` counts for
      supervision;
    - SN, NESN and LASTEMPTY live in TXRXCNTL (CS+0x12); the transmit descriptor is the one at
      TXDESCPTR (CS+0x16, which `r_lld_pdu_tx_prog` points at the first one not done before each
      event), marked done (+0 bit 15, `r_lld_pdu_check`) when acknowledged; a repeated PDU is
      stored with SN_ERR (bit 5), which `r_lld_pdu_rx_handler` drops (mask 0x13f), one that
      acknowledges nothing with NESN_ERR (bit 6); TXRXDESCCNT (CS+0x54) counts the event's
      received and acknowledged descriptors;
    - an initiating event (format 15) answers only its target (ADV_BD_ADDR, CS+0x26, under
      filter policy 0) with the CONNECT_IND whose LLData software put in the transmit descriptor,
      InitA from BDADDR; it moves WINOFFSET (CS+0x18) on by the 1.25 ms units from the event's
      start to the CONNECT_IND's end (**guess**: rounded up, so the transmit window, which counts
      from that end, holds the anchor software planned) into TXWINOFFSET (CS+0x3e), which `r_lld_evt_move_to_master`
      (0x40047ba0) reads with the advertiser's sync time.
    Proofs: the world's central connects to NimBLE's `blehr` (`bread-compact-esp32/blehr-gatt`),
    discovers its services, reads the device name and the body sensor location and, subscribed,
    gets a heart-rate notification each second; walked to 300 m the link ends after the 5 s
    supervision timeout ("disconnect; reason=520"). NimBLE's `blecent` on the ESP32 connects to
    the world's sensor, discovers its GATT and ends the link (`bread-compact-esp32/blecent`, reason
    534 as on the S3). Not yet: the advertiser's answer to a SCAN_REQ (the world sends the device
    none), Bluetooth Classic events, encryption.
  - **The C6's and C5's own controllers** (built: advertising, scanning, peripheral
    connections). The baseband at 0x600A_1000 (`esp32c6::ble_bb`, shared with the C5) runs the
    72-byte schedule items that ESP-IDF v5.5's `libble_app` lower link layer keeps in SRAM, read
    off the library's object files (the C6's and C5's `r_ble_phy_isr`, `r_ble_lll_sched_run` and
    `r_ble_phy_init` are the same instruction for instruction; no `r_ble_*` code of the mask ROM
    is used), with the controller's own single-step stand-in for the hardware (`ble_single_*`,
    which replays its write-backs in software) as the key to the layout. Scheduler: items linked
    through 20-bit pointers from the base at +0x844, started from +0x8FC with +0x28, stopped
    with +0x2C; state at +0x900/+0x904, the µs clock at +0x924, interrupt source 4, status
    ST1 bit 3 recycles an item. Link states carry transmit and receive cursors over buffer
    headers; the core inserts AdvA and TargetA into PDUs. What an item does follows from its
    access address and the PDU at its transmit cursor: it advertises, scans, or runs a
    connection event as the peripheral. ESP-IDF v5.5's `bleprph` advertises with extended PDUs
    (ADV_EXT_IND on 37-39, a connectable AUX_ADV_IND on a secondary channel at 2M), so the
    world's central learned extended advertising: it answers the AUX_ADV_IND with an
    AUX_CONNECT_REQ on its channel and PHY, with CSA #2 and the 2.5 ms transmitWindowDelay (Core
    v5.4 Vol 6 Part B 2.3.4, 4.5.3, 4.5.8.1); links carry their PHY (LE 1M or 2M airtimes).
    Without `--ble`, the C6's and C5's `ble connect|discover|read` go to the phone's GATT client
    on the world's central. Proofs: `esp32-c6-lcd-1.69/bleprph-own` and
    `esp32-c5-touch-lcd-1.69/bleprph-own` (connects, discovers 1800, 1801, 1811 and the custom
    service, reads "nimble-bleprph"); `ble-scan-own` on both (NimBLE hears the beacon and the
    iBeacon). `--ble` keeps the packet-level controller. Guesses: in the C6 README. Not yet:
    active scanning, the central role, LE Coded, per-packet interrupts.
  - **Not yet.** LE encryption on any own controller.

- **Step 14, Bluetooth Classic (BR/EDR) on the ESP32's own controller** (built: inquiry scan,
  page scan and the link as a slave; the world's phone as the master with LMP, legacy pairing,
  L2CAP, SDP, an RFCOMM serial port client, an AVDTP SBC source and a minimal AVRCP target).
  `crates/soc/esp32/src/btdm/bredr.rs`, `crates/world/src/bt/`.
  - **The core.** The BR/EDR half shares the BLE half's event table: `r_ld_fm_prog_push`
    (ESP-IDF v5.5 `libbtdm_app`, the ROM's at 0x4003a9d4) writes mode 1 and the offset of a
    102-byte control structure (from EM 0x1DEE, indexed 0..6 for the links, 7 inquiry, 8
    inquiry scan, as RivieraWaves' `em_map_bt.h` orders them), and the core runs the frame at
    the entry's slot. The fields are those of RivieraWaves' BT core headers
    ([reg_em_bt_cs.h](https://github.com/CcrealB/PTN101x/blob/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/ip/bt/import/reg/reg_em_bt_cs.h),
    [em_map_bt.h](https://github.com/CcrealB/PTN101x/blob/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/ip/bt/api/em_map_bt.h),
    a 10.x core) moved to where the ESP32's 8.0 core keeps them, read off `ld_pscan_em_init`
    (0x4003e5e8), `ld_pscan_frm_cbk` (0x4003ebe4) and `ld_iscan_frm_cbk` (0x4003b76c): FRCNTL's
    format (5 page scan, 3 slave connect, 9 inquiry scan), BITOFF at +2 (the µs from the native
    slot to the master's: RXBIT - 68 in `ld_pscan_frm_cbk`), CLKOFF at +4/+6, LINKCNTL's LT_ADDR
    and label at +8, the access code's address at +0xa, TXRXCNTL +0x18, WINCNTL +0x1a, TXDESCPTR
    +0x1c, the sync time RXCLKN at +0x52/+0x54 (native slots) and RXBIT/FRRXOK at +0x56, RXID at
    +0x60. Receive descriptors are 14 bytes (a ring of four from EM 0x2382, CURRENTRXDESCPTR at
    +0x2c), transmit descriptors 10 bytes; their layouts are the headers'. An inquiry scan hears
    the phone's ID, answers with the FHS from its descriptor (the native clock filled in) and the
    EIR packet that follows it; a page scan hears the phone's page, takes its FHS into a receive
    descriptor and records the sync time from which software computes the clock and bit offsets;
    a slave frame listens at its native slot + BITOFF, writes the master's packet into a
    descriptor and answers a slot later with the descriptor at TXDESCPTR or a NULL. The ARQ scheme
    (BB:7.6: SEQN of the first packet 1, ARQN, TXDONE on acknowledgement, RXSEQERR on a packet sent
    again) is the model's; nothing in the ROM or the library reads the 8.0 core's copy of it.
    Interrupts: bit 14 at a frame's end (`r_ld_fm_frame_isr`), on the slot boundary after its last
    packet (**guess**; `ld_acl_resched` reads the clock then to program the frame after next),
    bit 17 for an entry the radio was too busy to run (its time in SKETCLKN +0xbc,
    `r_ld_fm_sket_isr`), bit 1 per packet only when TXRXCNTL's RXTHR asks (the ROM's
    `ld_pscan_frm_cbk` asserts on an RX callback, "ld_pscan.c line 791"), and the clock interrupt
    (bit 0) once a slot, not each half slot: `ld_acl_clk_isr_hack` takes the clock in slots and
    programs the frame two slots on when its parity matches, so a half-slot interrupt programmed
    every frame twice ("E:double push"). The frame takes its event table entry as it starts (a
    scan window longer than 16 slots passes its own entry again).
  - **The phone** (`world::bt`). It stands 1 m from the device unless `bt phone at X,Y` places it;
    its packets and the device's are lost by the medium's SNR (the BLE 1M curve, **guess**), and
    hopping is not modelled. Its clock runs from a phase drawn from the seed; it transmits in its
    even slots. `bt inquire` sends ID trains with the GIAC and reports what answers (address,
    class, the EIR's name); `bt connect [ADDR]` pages, sends the FHS (LT_ADDR 1) and polls; the
    link polls every 40 slots, at once after a packet with data, and every slot until the first
    answer (newconnectionTO). Its link manager (opcodes and PDUs of RivieraWaves'
    [co_lmp.h](https://github.com/RT-Thread/rt-thread/blob/310cafd2029829f3d6b20ec559bef7a8026b56fc/bsp/n32/n32gxx_lxx/libraries/N32WB452_Firmware_Library/n32wb452_ble_driver/inc/co_lmp.h))
    exchanges features (3- and 5-slot packets, encryption, no SSP, sniff or role switch),
    version and the host connection, answers name, clock offset, timing accuracy, slot and
    extended feature requests, refuses role switch and sniff, and pairs with a PIN when the device
    sends IN_RAND (legacy pairing: E22 with the phone's address, the address of the device that
    received IN_RAND, Vol 2 Part H 3.2.1; combination keys with E21; mutual authentication with
    E1; SAFER+ checked against the spec's sample data, Vol 2 Part G 10). Encryption is accepted;
    E0 is not applied on this air (both ends are models). L2CAP (basic mode, MTU 1021),
    an SDP client (ServiceSearchAttribute) and server (an A2DP source and an AVRCP target
    record), RFCOMM with credit-based flow control (`bt spp`, `bt send TEXT`), AVDTP (discover,
    capabilities, configuration, open, the media channel, start, suspend) streaming RTP packets
    of SBC frames (44.1 kHz stereo, 16 blocks, 8 subbands, loudness, bitpool 35 or the sink's
    maximum; the encoder follows A2DP's Appendix B and decodes with BlueZ's libsbc) at the
    stream's rate (`bt play tone HZ [SECONDS]`, `bt stop`), and an AVRCP target that answers every
    AV/C command NOT IMPLEMENTED. Constants are Bluedroid's (ESP-IDF v5.5).
  - **Proofs.** The Atom Echo's Bluetooth speaker firmware (ESP-IDF v3.x era, the ROM's
    unpatched link driver): found by inquiry as "M5_SPEAKER_T1", paired, streamed three seconds
    of a 1 kHz sine and plays it to I2S (the report's loudest tone is 1000 Hz at -6.2 dBFS);
    its AVRCP controller connects (`atom-echo/bt-speaker`). ESP-IDF v5.5's `bt_spp_acceptor`
    (`bread-compact-esp32/spp`): inquiry finds "ESP_SPP_ACCEPTOR", the phone connects, finds the
    serial port on channel 1 by SDP, pairs with the PIN the example gives, and the example counts
    the lines the phone sends. ESP-IDF v5.5's `a2dp_sink` (`bread-compact-esp32/a2dp`). The M5StickC
    factory test programs no BR/EDR frame (its Bluetooth page is BLE).
  - **Cost.** None while no BR/EDR frame is programmed; a link costs a frame every two slots
    (as on the hardware, the firmware's own work). Ten emulated seconds of the speaker streaming
    run in under 3 s.
  - **Not yet.** The device as a master (inquiry, page, master frames: format 8, 4, 2 frames end
    without anything on the air), SSP and Secure Connections, sniff, role switch, SCO/eSCO, EDR
    packet types, AFH and hopping, E0.

- **Step 8, interference** (built). `radio::Source`: busy-time processes sampled when a frame
  is sent, never stepped.
  - `world bss NAME chan=N power=DBM duty=F [burst=MS]`: another BSS's traffic, exponential
    bursts (mean 1.5 ms) and gaps for the duty cycle (**guess** for the shape). At or above
    -82 dBm it holds the medium for the access point and the station (they defer to the end of
    the burst); below, it is noise.
  - `world microwave NAME [at X,Y] [eirp=DBM] [mains=50|60]`: on for half of each mains cycle,
    its leakage (0 dBm EIRP) spread over 2440-2475 MHz (**guesses**), weakened by the path loss:
    3 m away it is -52 dBm on channel 11 and nothing on channel 1.
  - A frame meets whatever was on while it was in the air (each MPDU of an A-MPDU its own
    stretch), not only at its end. BLE channels get the share of an interferer that falls into
    their 1 MHz.
  - Coexistence: while the device's BLE controller scans (the S3/C3 link controller's windows,
    `--ble`'s scan windows) or advertises, WiFi PPDUs for it are lost unless the station holds
    the radio (associated and awake, below); `world coex ble=P` instead gives BLE the first P %
    of each scan window whatever the station does.
  - **Proof**, UIFlow2 on Core2, a 2 MB download from the world's source (10.0.2.100) 5 m from
    the access point, a BSS on channel 6 at -60 dBm: 22.4 Mbit/s with none, 17.5 at 25 %
    busy, 10.4 at 50 %, 5.3 at 75 % (71, 279 and 941 subframes sent again; 30, 138, 461
    A-MPDUs without a block-ack: bursts that begin during a PPDU). A microwave oven 1 m from
    the device at 30 m from the access point (-83 dBm on channel 6, just under CCA): 8.9
    Mbit/s against 22.4, 524 A-MPDUs without a block-ack; Minstrel steps to 58.5 Mbit/s and
    back, since the oven's off half-cycles keep MCS 7 the best rate on average.
  - **Coexistence on the S3** (built since): with BLE scanning (MicroPython's `gap_scan` on the
    CoreS3) ESP-IDF's WiFi had stopped sending. With BLE on, `pm_tx_data_process` holds data
    until `pm_is_in_wifi_slice_threshold` says the WiFi slice has begun, and the slices are
    started by `pm_coex_tbtt_process`, which `pm_tbtt_process` runs on the MAC's TBTT interrupt
    (`wDev_ProcessFiq`: bits 1-4 of `hal_pwr_interrupt_get_event`, 0x6003_5118, go to
    `wdev_process_tbtt`; libpp of ESP-IDF v5.5). The S3 model never raised it. It does now
    (`MacPmTimers` in `crates/soc/esp32s3/src/periph.rs`, read off `hal_set_sta_tbtt`,
    `tsf_hal_set_tbtt_*` and `tsf_hal_set_timer_*`): the TBTT start (0x6003_5020, low 26 bits),
    interval in TU and early time (0x6003_5030), the TSF timers (0x6003_505C + 8n), the
    interrupt enable at 0x6003_5110, and the free-running µs counter `hal_now` reads at
    0x6003_5000 (it read 0, so frame ageing never ran). The load strobes in 0x6003_500C clear
    themselves (the library ORs into what it reads and never clears them; kept, they reloaded
    a stale TSF at every TBTT update). The world follows the arbiter: the radio is WiFi's while
    the station is associated and awake, BLE's while it dozes for a BLE slice (a scan hears
    nothing in a WiFi slice), and beacons are always received (**guesses**, `world::ble::Ble::
    granted`); `coex ble=P` keeps the fixed share. Proofs (`cores3/coex`, `cores3/coex-idf`):
    UIFlow2's MicroPython downloads 200 kB from the world's HTTP server in 1.0 s while
    `gap_scan` runs (0.78 s without) and the scan reports the world's beacon; a NimBLE + WiFi
    station built from `scripts/idf-example/coex_scan` with ESP-IDF v5.5 downloads 100 kB in
    0.17-0.27 s while scanning (0.12 s alone), five times over, with advertising reports.
    The station's own transmit rate follows its library since (step 5, third part).
  - **Cost**: none without sources (an empty list); UIFlow2's download runs the same
    instructions in the same time as before.
- **Step 9, power save** (built). The access point follows the Power Management bit of every
  frame the station sends it. While the station dozes its unicast data wait in the power-save
  buffer (64 frames, mac80211's `STA_MAX_TX_BUFFER`; more are dropped) and the TIM of each
  beacon carries its AID bit; group data waits for the next DTIM beacon (bitmap control bit 0).
  A PS-Poll releases one frame (More Data set while more wait); a frame with PM clear
  releases everything. `world net ping every MS` makes the gateway ping the device, `net ping
  off` reports the round trips. The station's receiver is taken to be on all the time
  (**guess**), so what it misses is up to the firmware.
  - **Proof**, UIFlow2 on Core2 (`openwrt-ath9k`: beacons 102.4 ms, DTIM 2), 80 pings 250 ms
    apart: with MicroPython's default `PM_PERFORMANCE` (ESP-IDF's `WIFI_PS_MIN_MODEM`) the
    station dozes between frames and the round trip is 0.3-103 ms, median 51.5 ms: one beacon
    interval at most. With `PM_POWERSAVE` (max modem) it is 0.3-199 ms, median 103 ms: the
    DTIM period. With `PM_NONE` 0.2-0.8 ms. Without the buffering every answer came at once.
  - **Cost**: none measurable (the same download, the same instructions).
- **Step 13, 802.11ax and 5 GHz** (built: HE SU on the C6 and C5, the C5 in 5 GHz).
  - **Which chips.** The C6, C5 and S31 have Wi-Fi 6 (`SOC_WIFI_HE_SUPPORT` in their
    `soc_caps.h`, linked from the SoC READMEs), the C5 in 2.4 and 5 GHz; the P4 has no radio and
    reaches the air through its co-processor, a C6 on the boards here. All are 20 MHz HE
    stations, one stream. ESP-IDF v5.5's C6 and C5 advertise HE-MCS 0-7 (`he_mcs9_enabled`
    off by default).
  - **What the library puts on the air.** `mac_tx_set_plcp1` (libpp, C6 and C5, v5.5) sets
    bits 26:25 of the slot's PLCP1 word to 1 for HT, 2 for HE (bit 31 of the frame's control
    word: the peer is an HE access point) and on the C5 3 for VHT; the `wifi_phy_rate_t` codes
    0x10-0x19 are MCS 0-9 with the long guard interval, 1.6 µs in HE, 0x1A-0x23 with the short
    one, 0.8 µs. `esp_soc::rx_ctrl::tx_phy` decodes them into `Phy::He`. To an access point
    that offers +HTC-HE the stations send QoS data with the Order bit and an HT Control field;
    the C6's descriptor holds the field, the C5's MAC (version 3) inserts it itself (its CCMP
    header follows QoS Control in the descriptor), which the C5 and S31 adapters now do.
  - **The medium.** HE SU PPDUs (IEEE 802.11ax-2021 27.4.3: the legacy preamble, RL-SIG,
    HE-SIG-A, HE-STF, one HE-LTF, 12.8 µs symbols plus the GI, N_DBPS of the 242-tone RU,
    the packet extension taken as 0) and per-MPDU errors from the HE MCS sensitivities of table
    27-51 (MCS 0-7 as HT, 8 -59, 9 -57, 10 -54, 11 -52 dBm). A 5 GHz channel loses 20 log10(f /
    2.4 GHz) more (TGax), 7 dB on channel 36. The 6 µs signal extension is counted in 5 GHz too
    (**approximation**).
  - **The access point.** A profile says whether it does HE: `openwrt-mt7915` does (the MT7915
    is an 802.11ax radio). It then sends HE Capabilities as mt76 sets them for an MT7915 access
    point in 2.4 GHz (`mt7915_init_he_caps`, without the PPE thresholds and with 20 MHz only)
    and HE Operation with hostapd's defaults (PE 0, no TXOP RTS threshold, BSS color disabled,
    basic HE-MCS 0-7), takes the station's highest HE MCS from its Rx HE-MCS map, and its
    firmware rate control (the stepper) runs over HE MCS 0 up to it with the 0.8 µs GI (**guess**
    at the GI: mt76 leaves the guard interval to the firmware's rate control unless one is
    fixed, and only tells it whether the station takes one HE-LTF with 0.8 µs,
    `STA_REC_HE_CAP_SU_PPDU_1LTF_8US_GI`, [mcu.c][mt7915-mcu-612] `mt7915_mcu_add_rate_ctrl`,
    `mt7915_mcu_sta_he_tlv`; what the firmware then picks is not public). Minstrel-HT has no HE groups, so `openwrt-ath9k` stays HT. A channel above 14 puts
    the access point in 5 GHz: OFDM rates with 6, 12 and 24 Mbit/s basic, management at 6 Mbit/s,
    no DS Parameter Set (hostapd's), no CCK in either rate control.
  - **The C5's radio.** In 5 GHz the C5's probe requests carry no DS Parameter Set, and channels
    52 and up are scanned passively, so the channel can no longer be guessed from its frames. Its
    PHY writes the carrier frequency into the baseband at every channel change: `phy_nrx_freq_set`
    (libphy, reached from `phy_chip_set_chan`) puts round((2^31 - 1) / f / 8) into 0x600A_7848
    bits 23:0. The C5 adapter reads it back (2412 ... 2472, 2484, 5180 ... 5885 MHz in a scan) and
    tells the world through `Air::tuned`.
  - **Proofs** (`scripts/idf-example/tcp_upload`, built with ESP-IDF v5.5, which now also prints
    the negotiated PHY mode): `esp32-c6-lcd-1.69/uplink-he` (the C6 associates "phy:ax", HE20,
    uploads 5 m from the access point at 14.7 Mbit/s, both sides at HE MCS 7, 86.0 Mbit/s),
    `uplink-ht` (the same with `openwrt-ath9k`: HT20, 72.2 Mbit/s, the same 14.7 Mbit/s: the
    TCP stack, not the air, limits it at 5 m), `esp32-c5-touch-lcd-1.69/uplink-he` (HE20 in 2.4
    GHz) and `uplink-5ghz` (channel 36: "connected with M5EMU, aid = 1, channel 36", HE20, RSSI
    -47 dBm against -40 in 2.4 GHz, 14.8 Mbit/s at HE MCS 7). At 40 m (seed 1, not a proof):
    in 2.4 GHz the C5 and C6 hear the access point at -72 dBm, send at HE MCS 4 with the 1.6 µs
    GI (48.7 Mbit/s) and upload 12.8 Mbit/s; the C5 on channel 36 hears it at -79 dBm, sends at
    HE MCS 2 (24.3 Mbit/s), gets HE MCS 4 (51.6 Mbit/s) from the access point and uploads 9.3
    Mbit/s.
  - **OFDMA and TWT** (step 3 of the plan): not modelled, because no firmware here asks for them.
    Individual TWT is set up by the application (`esp_wifi_sta_itwt_setup`), which only ESP-IDF's
    `examples/wifi/itwt` calls; the stations log "twt_responder: 0" from this access point's
    Extended Capabilities. UL OFDMA needs trigger frames and DL OFDMA HE MU PPDUs, which an access
    point with one station does not send; the C6 announces UL MU data disable (its OM control).
    The access point's HE Capabilities keep mt76's TWT responder bit, but it answers no TWT setup.

- **Step 12, the physical world** (built). `world::ambient`: `world ambient temperature|
  humidity|pressure|light V [over T]`, `ambient sound DB [tone HZ] [at X,Y]`, `pose
  roll|pitch|yaw DEG [over T]`, `battery PCT [over T]`, as steps or linear ramps. The machine
  samples it every 50 ms while something changes and hands it to the board as the page's
  commands (`env`, `light`, `imu`, `battery`) and as microphone samples (a tone at the level
  the distance leaves, -26 dBFS at 94 dB SPL), so any device with such a part follows and the
  page stays device-neutral. The accelerometer reads the reaction to gravity in the device's
  axes after yaw, pitch and roll; the gyroscope the body rates while a ramp turns it.
  - **Proofs**: the RLCD-4.2's factory screen, with the temperature ramped to 35 °C and the
    humidity to 70 % over 4 s, shows 30° and 69 % through its SHTC3 (its reading of the
    default 23 °C is 18°: the firmware's own offset). UIFlow2 on the CoreS3 (BMI270):
    `M5.Imu.getAccel()` gives (0, 0, 1) lying flat, the gyroscope 90 °/s about x while
    `pose roll 90 over 1s` runs, then (0, 1, 0), and (-1, 0, 0) after `pose pitch 90`;
    `battery 25` makes `M5.Power.getBatteryLevel()` 25. The microphone tone has no firmware
    proof yet.
  - **Cost**: one comparison per scheduling round while nothing changes.
- **Cellular networks** (built). A part that carries its own TCP/IP and offers sockets (a
  modem driven by AT commands, `chips::radio::ml307`) is a station on a `VirtualNet` of its
  own, the operator's, through `world::net::stack`: DNS lookups, TCP connections (the peer's
  window honoured, no retransmission: the link is a cable) and UDP datagrams, as events. The
  network has the world's clock and endpoints; with `--internet` and neither `--record` nor
  `--replay`, a NAT of its own to the host (not recorded). `BoardModel::networks` hands these
  networks to the emulator.
  A modem that carries Ethernet frames instead (the NT26K on its framed UART, an RNDIS dongle
  on the S3's USB host port) hands them to its `VirtualNet` as a station does.
  - **Proof**: the xiaozhi ML307 builds (Bread Compact, Xingzhi Cube, ATK-DNESP32S3-BOX2) make
    their OTA check through the module's HTTP client: the name resolves, the connection is
    refused on the closed network, and with the host's network it connects and fails at TLS. The
    NT26 build gets its address by DHCP through the module and makes the same check over lwIP.
    The Korvo-2's RNDIS build does the same through the dongle (`esp32-s3-korvo-2/rndis`); with
    the host's network it gets through its OTA check to the activation code.

## Principles

- **Model mechanisms, not measurements.** An AP is a set of mechanisms (queues, aggregation, rate
  control, retries, power-save buffering) whose parameters come from a named implementation.
  Field measurements, the MicroStation ones included, are validation cases.
- **Emulated time only.** The world never reads the wall clock. Wall time enters only through the
  real-network NAT, and tests do not use it.
- **Pay for what happens.** The world is event-driven. An idle world costs one comparison per
  scheduling round, and a busy one costs a few hundred nanoseconds per PPDU, not per CPU cycle.
- **Layering stays as CLAUDE.md says.** SoC models expose hardware facts (descriptors, PLCP,
  `rx_ctrl`), chips read the world through host-facing traits, the page draws what the world
  describes, and nothing knows the board.

## Where it lives

```
crates/world            new; knows no SoC, chip or board; replaces esp-soc's wifi.rs, net.rs, nat.rs
  clock.rs              event queue in emulated µs, seeded RNG streams, journal
  space.rs              positions, trajectories (piecewise linear), walls, floors
  radio/                medium: transmitters, channels, path loss, noise, interferers, SNR -> PER
  wifi/                 BSS + AP: management, WPA2 (from wifi.rs), queues, A-MPDU/BA, rate control,
                        PS, 11k/v/r, profiles
  net/                  DHCP/DNS/NTP, NAT, virtual endpoints, WAN link model (from net.rs, nat.rs)
  ble.rs                peers on the medium, the controller's link layer (from ble.rs, ble/peer.rs)
  ble/link.rs           connections: the central's and a peer's link layer, a small GATT server
  ambient.rs            temperature, humidity, pressure, light, sound sources, device pose
  scenario.rs           timeline parser/executor (the --script syntax), live commands
crates/soc/<chip>       per-chip MAC adapter against the Air trait: descriptor capacity, rx_ctrl
                        encoding, PLCP decoding, delayed TX completion with success/error, tuned channel
crates/chips            new host-facing traits (EnvironmentSensor, LightSensor, Microphone source);
                        MotionSensor, PowerChip and RealTimeClock get their values from the world
crates/board-kit        generic board samples world.ambient(now, device pose) for each part by trait kind
crates/m5emu            builds the World from --world/--seed/--script and hands each SoC its Air
web/ + api/             a device-neutral world panel: floor plan, entities, link charts
```

The esp32sim code is now our own, so the world **replaces** `StationLink`/`VirtualAp` rather than
wrapping them. The frame builders and the WPA2 handshake move into `world::wifi` as they are,
and `StationLink`'s pacing constants go away. The `Air` trait (below) is the only thing a SoC
sees. One world can later serve several emulated devices: each is a station entity with its own
`Air` handle.

### What a SoC MAC model must expose

The `Air` seam is chip-neutral. The chip adapters translate between it and their registers:

```rust
trait Air {
    fn next_event_us(&self) -> Option<u64>;                    // feeds the bus's tick budget
    fn rx_due(&mut self, now_us: u64, rx: &RxView) -> Option<Ppdu>;   // MPDUs + RxMeta, at PPDU end
    fn rx_result(&mut self, ppdu: PpduId, accepted: u64, now_us: u64); // bitmap -> ACK / BA / nothing
    fn station_tx(&mut self, frame: &[u8], tx: TxVector, now_us: u64) -> TxOutcome; // acked?, done_at_us
    fn tuned(&mut self, channel: u8, rx_on: bool);
}
// RxView { free_descriptors, free_bytes };  RxMeta { rssi_dbm, noise_dbm, phy: Legacy|Ht|He{mcs, sgi, bw},
// ampdu: Option<(count, index)>, channel, secondary, timestamp_us }
```

**The receive path today.** The classic ESP32 (`crates/soc/esp32/src/bus.rs`, `wifi_air_step` /
`wifi_rx_deliver`) treats the ring as busy only when `rx_next == 0`. The S3, C3 and C6
(`crates/soc/esp32s3/src/bus.rs`, from esp32sim) treat it as busy while the *last delivered* descriptor still
has `has_data`, which allows one frame in flight. That pacing works around the S3 library dropping
frames when several filled descriptors are pending. `StationLink::next_rx` delivers at most one
frame per `RX_GAP_US` (400 µs, whatever the size or rate). It waits while the ring is busy and
after `RX_STALL_US` (50 ms) hands the frame over anyway, and it is dropped. The AP's queue is
unbounded, nothing is acknowledged or retried, `rx_ctrl` always says −40 dBm at 1 Mbit/s, and
`tx_done` completes at once with success.

**What must change for backpressure:**

1. **Capacity, not "busy".** Count the descriptors the hardware may fill: walk from `rx_next`
   while `owner` is set, `has_data` is clear and `next` is non-zero (ESP32: until `next == 0`),
   capped at 64. Do this only when a PPDU is due.
2. **Per-MPDU acceptance.** Write as many MPDUs of an A-MPDU as fit, and report the bitmap. No MPDU
   accepted means no BA: MicroStation saw this on the ESP32 with its own ring. Whether the
   hardware sends a partial BA when only some MPDUs fit, and whether an internal RX FIFO absorbs a
   frame or two, is a **guess**: the default is a partial BA and no FIFO (`rx_fifo_bytes = 0`).
3. **Faithful `rx_ctrl`.** RSSI, noise floor, `sig_mode`/`rate`/`mcs`/`sgi`/`cwb`,
   `aggregation`/`ampdu_cnt` from `RxMeta`: `wifi_pkt_rx_ctrl_t` on ESP32/S3, `esp_wifi_rxctrl_t`
   on C6/C5 ([ESP-IDF types][idf-rxctrl]). Firmware measures the AP's rate collapse from these
   fields, so they have to be right.
4. **TX completion with an outcome.** Decode the rate from PLCP1. Esp32-open-mac documents part
   of it; the rest is **unknown** and has to be confirmed from `--debug wifi` traces. Complete the
   slot at `done_at_us` (backoff + airtime + SIFS + ACK) with success, or set the error bit
   (`0xcc0` on ESP32). Which bits the blob's `lmac` retry path reads is **unknown**: trace it
   before modelling station-side failures.
5. **Tuned channel and receiver state.** Nothing tracks the channel today (`rx_ctrl` takes it from
   the one AP). With several APs the adapter must know where the radio is tuned. That should
   come from the RF/PLL register writes, which have **not been reverse-engineered**. Until then
   the channel is the one in the last probe request or (re)association request (a labelled
   approximation).
6. **S3 pacing.** The one-frame-in-flight rule hides real backpressure. Find out which register
   the S3 library expects on bursts, using the Atech JTAG oracle (esp32sim's `hw/difftest*.sh`)
   under bulk traffic. Then drop the rule in `crates/soc/esp32s3` (C3 and C6 likewise).

## Time model

- **One clock.** World time is emulated µs, derived from the SoC's cycle count. The bus calls
  `advance_to(now)` from its tick, as it calls `StationLink` today. `next_event_us()` joins
  `board.next_deadline()` in `refresh_tick_budget`, so a frame lands at its due µs instead of on
  the next 400 µs poll. With WiFi on, the bus now ticks every 256 cycles (`MAX_TICK_DEFER`).
  A world that names its next event could let it defer up to `QUIET_TICK_DEFER`, a speed gain
  that comes free.
- **Continuous state is closed-form.** Positions, ramps and fading are functions of t, evaluated
  when needed: when a frame is sent, a sensor is read or the page asks. Nothing is stepped.
  Path loss per link is cached and invalidated when its endpoints' trajectory segment changes.
- **Only observable frames are materialised.** Other BSSs, background stations and microwaves are
  busy-time processes: renewal on/off intervals drawn from the seed. They are sampled when the
  AP or the station contends for the medium. Beacons of foreign APs are generated only while the
  station is tuned to their channel. Expected cost at full WiFi throughput: about 2000 PPDUs/s
  × (a cached path loss, a table PER lookup, one RNG draw per MPDU), plus Minstrel's update every
  50 ms. That is well under 1 % of a CPU-bound run (**to be measured** in step 1).
- **Determinism.** Fix the seed and the scenario, and the run is the same (next section). RNG
  streams are SplitMix64 over (seed, entity id, purpose), so adding a BLE peer does not change
  WiFi losses. Collections are ordered (`BTreeMap`/`Vec`). Floating point is deterministic per
  binary. Traces may differ by an ulp across libm implementations unless the `libm` crate is
  used (open question).
- **`--fast` changes nothing in the world**: it only stops pacing emulated time to the wall clock.
  It matters for the NAT to the real internet, whose peers answer in wall time. Deterministic tests
  therefore use **virtual endpoints** instead: in-world TCP/UDP servers (sink, source at a rate,
  echo, RTP-like stream) bound at addresses the NAT routes to the world. A WAN link model
  (delay, bandwidth, loss) sits between the AP and every endpoint, the real NAT included.

## Determinism and the real-network boundary

A run is a function of the firmware, the flash and card images, the seed, the epoch, the
scenario and the **boundary log**. The host's clock, entropy and network reach the guest only
through the named boundaries below. Each one stamps what it hands in with the emulated µs it
takes effect at. That makes a live session recordable and replayable.

**Where host state leaks in today**, and what replaces it. Measurements show UIFlow2 on Core2
with realistic timing running a different number of instructions each run.

| Leak | Where | Replacement |
|---|---|---|
| hardware RNG seeded from `SystemTime` nanoseconds | `crates/soc/esp32/src/periph.rs` (`Wdev::new`) | a world RNG stream (`soc-rng`), the same on every chip |
| RTC starts at the host time | `crates/chips/src/rtc/bm8563/mod.rs` | `world.epoch` |
| NTP answers with the host time | `crates/world/src/net/mod.rs` (NTP; was `esp-soc/src/net.rs`) | `world.epoch` + emulated time |
| NAT: connects finish, bytes arrive and DNS answers at wall-clock moments | `crates/world/src/net/nat.rs` (was `esp-soc/src/nat.rs`), `host_resolver()` | boundary 1 |
| page, API and camera input arrive at wall-clock moments | `crates/core/esp-soc/src/machine/web.rs`, `rt_pace` | boundary 2 |

The RNG seed alone can change control flow even offline: in the TCP stack, in TLS, in MicroPython's
hashing. It may well matter more than the NAT, so remove it first and measure again.

**Boundaries:**

1. **Real network**: the NAT relay, the host resolver and the Ethernet relay. Host threads do
   socket work in wall time. What they produce enters the world only at the next network poll
   (a fixed emulated period, today `NET_POLL_US`), as an event: connect result, received bytes,
   DNS answer, ICMP error. A record holds the flow, the emulated µs and the payload.
2. **Live input**: page, API, camera, microphone. Applied at the next emulated µs and journaled
   like a scenario line.
3. **Epoch**: the host clock when the run starts, unless `--epoch` fixes it. The value is
   recorded.

**Modes:**

- **Closed** (`--net virtual` with virtual endpoints, `--seed`, `--epoch`): no boundary is open.
  The run is bit-for-bit repeatable, including under `--fast`. CI and the world's tests use this
  mode.
- **Live**: boundaries are open. The seed is drawn at random and printed, and `--record FILE`
  writes the seed, the epoch and every boundary event.
- **Replay** (`--replay FILE`): the NAT opens no sockets. It plays the recorded events back at
  their emulated µs and compares the guest's outbound bytes per flow with the recording. On the
  first difference it reports the µs and the flow, then either stops or goes live (option).
  TLS replays too, because the guest's randomness comes from the recorded seed, so it sends the
  same ClientHello and the recorded server bytes still match.

Acceptance test: run UIFlow2 twice in closed mode, and twice live-then-replay. All four runs
should have equal instruction counts and equal `--debug wifi-frames` traces.

## WiFi: the access point at the MAC level

### Pipeline per AP

```
Ethernet in -> classify (TID from DSCP) -> per-station/TID queue (fq_codel, AQL) -> PS buffer if dozing
  -> scheduler (airtime DRR) -> aggregate (<= BA window, <= max duration, <= peer's max A-MPDU length)
  -> rate from rate control (MRR chain) -> EDCA backoff + medium busy -> PPDU on air
  -> per-MPDU PER at station SNR + station's acceptance -> BA/ACK (or timeout)
  -> rate-control feedback -> retry (next MRR stage) / drop + BAR / dequeue
```

Airtime comes from the standard ([IEEE 802.11-2020][ieee]): at 2.4 GHz SIFS 10 µs and slot 9 µs;
DSSS preamble 192/96 µs; ERP-OFDM 20 µs + 6 µs signal extension; HT-mixed 1SS preamble 36 µs,
4/3.6 µs symbols; HE SU 13.6 µs symbols (0.8 µs GI). The ACK/BA timeout is SIFS + slot + PHY
start delay. The station's BA window comes from its ADDBA response: ESP-IDF defaults to 6, or 16
with PSRAM allocation, range 2–32, 2–64 on HE chips ([ESP-IDF Kconfig][idf-kconfig]). The AP
starts the TX BA session itself, as mac80211's rate control does on the first QoS data
([minstrel_ht][minstrel]). A BAR (BlockAckReq) after a dropped subframe goes to the station's
firmware, which matters to firmware that reorders itself, as MicroStation does.

### AP profiles

`--world` or the page picks a profile and may override any parameter. Sources are linked below.

| Parameter | `openwrt-ath9k` (mac80211, all in software) | `openwrt-mt7915` | `consumer-broadcom` | `enterprise` |
|---|---|---|---|---|
| Beacon / DTIM | 100 TU / 2 ([hostapd.conf][hostapd]) | same | 100 / 1 **guess** | 100 / 1 **guess** |
| EDCA BE (AP) | AIFSN 3, CW 15–63 ([hostapd.conf][hostapd]) | same | same **guess** | same |
| Rate control | Minstrel-HT (below) | firmware (`HAS_RATE_CONTROL`, [mt7915][mt7915]): AGBS, 500 / 100 ms ([mt7915/mcu.c][mt7915-mcu-612]), thresholds **guess** | vendor model **guess** | vendor model **guess** |
| Rates per chain / tries | 4 rates, `max_rate_tries` 10 ([ath9k init.c][ath9k-init]) | per MPDU: chosen rate ×3 **guess**, MCS 0 ×3, OFDM 6 ×2, CCK 1 for the rest (MicroStation's capture) | **guess** 4 / 7 | **guess** |
| Subframe retries | software, 30 per subframe, then drop + BAR ([ath9k.h][ath9k-h], [xmit.c][ath9k-xmit]) | 15 transmissions per MPDU, A-MPDU and single alike ([mt76_connac_mac.c][mt76-connac-mac-612]), then drop + BAR | **guess** 7–15 | **guess** |
| Max A-MPDU duration | 4 ms ([xmit.c][ath9k-xmit]) | **guess** 5.3 ms (`aPPDUMaxTime`) | **guess** 4 ms | **guess** |
| Block-ack window | 8 << the station's A-MPDU exponent, half of it per A-MPDU ([main.c][ath9k-main-612]) | the station's Buffer Size ([mt76_connac_mcu.c][mt76-connac-612]) | the station's **guess** | **guess** |
| RTS/CTS | before each try at a fallback entry, 1 Mbit/s ([rc80211_minstrel_ht.c][minstrel-612], [xmit.c][ath9k-xmit-612]) | before every A-MPDU (packet-count threshold 2, [mt76_connac_mcu.c][mt76-connac-612]), at 12 Mbit/s **guess** | none **guess** | none **guess** |
| Queue (all stations) | fq: 4096 flows, 8192 packets, 16 MB (4 MB without VHT), quantum 300 ([fq_impl.h][fq], [tx.c][tx]) | same | **guess** 512–1024 packets per station | **guess** |
| AQM / lifetime | CoDel target 20 ms, interval 100 ms, ECN ([tx.c][tx]); no MSDU lifetime | same | lifetime **guess** 200–500 ms, no AQM | **guess** |
| Airtime limits | AQL 5 ms / 12 ms per station per AC, 24 ms threshold ([cfg80211.h][cfg80211]) | same | ATF **guess** | **guess** |
| PS buffer | 64 per station, 512 total, 128 broadcast, expire 10 s ([sta_info.h][sta], [ieee80211_i.h][i_h]) | same | **guess** 64 | **guess** |
| Low-ack kick | ≥50 lost and ≥1 s since the last ACK ([status.c][status]); OpenWrt `disassoc_low_ack=1` ([hostapd.sh][owrt]) | same | **guess** off | min-RSSI kick **guess** −75 dBm |
| Inactivity | `ap_max_inactivity` 300 s ([hostapd.conf][hostapd]) | same | **guess** | **guess** |
| EAPOL retries | first timeout 100 ms, then 1 s, 4 tries, then deauth reason 15 ([wpa_auth.c][wpa-auth]) | same | **guess** same | same |
| Roaming | none | none | none | 11k neighbour report, 11v BTM, 11r FT ([hostapd.conf][hostapd]) |

The `bench` profile is the AP MicroStation measured on, a Keenetic Giga KN-1011, and stands for
`keenetic-kn1011`. That router is an MT7621A with one MT7915DAN (with MT7975DN) for both bands
([Keenetic's specification sheet][keenetic-spec], [iXBT's review][ixbt-kn1011]). It runs
MediaTek's own driver: the KeeneticOS 3.7 notes say "Updated Wi-Fi wireless driver to new
version 7.5.0.0" ([release notes][keenetic-37]); mt76 has no such version. That driver is not
public, so the profile takes what mainline mt76 shows of the same firmware and MAC:
- the firmware chooses rates (`HAS_RATE_CONTROL`, `STA_REC_RA` with `auto_rate`) with AGBS
  (`algo` 4), judged every 500 ms and 100 ms after a change;
- a frame that wants an ACK goes at most 15 times (`MT_TXD3_REM_TX_COUNT`), counted per MPDU
  across A-MPDU and single tries;
- the hardware falls back per MPDU along a table the firmware writes; its values are not public,
  so the entries are MicroStation's capture's: MCS 0, then single frames at 6 and 1 Mbit/s
  ([MediaTek's MAC and firmware](#mediateks-mac-and-firmware));
- the hardware sends BARs itself (`MT_AGG_MRCR_BAR_CNT_LIMIT`);
- every A-MPDU goes behind RTS/CTS (the packet-count threshold 2 of mt76 and of MediaTek's own
  driver), at 12 Mbit/s as in the capture.

MediaTek's own driver for the MT7915 (`mt_wifi`) shows the same count, threshold and firmware
rate adaptation: [Where the Keenetic's numbers come from](#where-the-keenetics-numbers-come-from).

The stepper's thresholds, the queue of 1024 packets, the 300 ms lifetime, DTIM 1 and the
longest A-MPDU are **guesses**.

### Rate control

**Minstrel-HT** as Linux v6.12 runs it ([rc80211_minstrel_ht.c][minstrel-612]), reimplemented
from a reading of the source, because the Linux file is GPL-2.0-only and this repository is MIT:

- **Groups.** Rates are grouped by modulation family, guard interval and width, in Linux's
  order: HT20 long GI, HT20 short GI (when the station's HT capabilities offer it), CCK (beside
  HT only on hardware with `SUPPORTS_HT_CCK_RATES`, which ath9k sets), OFDM (only without HT).
- **Statistics.** Each rate counts attempts and successes. When a status arrives more than 50 ms
  (`update_interval = HZ/20`) after the last update, every rate with attempts feeds its success
  ratio into a second-order low-pass filter (`minstrel_filter_avg_add`; coefficients 0x1499 and
  -0x92e in 1/4096 on the last two outputs). A rate never tried takes the best probability of
  the faster tried rates of its group.
- **Throughput** is the probability (zero under 10 %, capped at 90 %) per time of an average
  1200-byte frame (for HT its share of a 16-frame A-MPDU's symbols) plus its share of the PPDU
  overhead, by the average A-MPDU length (an EWMA of 96/128).
- **The rate table** with ath9k's four rates (`max_rates`): max_tp[0], max_tp[1], max_tp[2],
  max_prob. Nothing above 10 %: every entry is HT MCS 0, where a new station starts. max_prob is
  the most probable rate, or of those above 75 % the one with the best throughput; never CCK
  while max_tp[0] is HT, never a rate faster and less probable than max_tp[0]. Each entry gets
  the tries that fit a 6 ms segment with Minstrel's contention estimate (CW 15 doubling to 1023),
  at most `max_rate_tries` (10 for ath9k), 2 under 20 %; entries after the first use RTS/CTS and
  their count with it. Minstrel flags them `IEEE80211_TX_RC_USE_RTS_CTS` (`minstrel_ht_set_rate`)
  and ath9k sets the series' RTS flag from it (`ath_buf_set_rate`), so every try at a fallback
  entry goes behind an RTS and the station's CTS. Their rate is the band's first bitrate:
  mac80211 picks an RTS rate only for legacy data and leaves `rts_cts_rate_idx` 0 for MCS data
  ([rate.c][rate-612], `rate_fixup_ratelist`), which is 1 Mbit/s in 2.4 GHz (676 µs for RTS,
  CTS and two SIFS) and 6 Mbit/s in 5 GHz. The ESP32 answers an RTS while its ring is full
  (MicroStation's capture), so the exchange only costs time (`profile.rts_on_fallback`).
- **Sampling.** Every 20 ms (`MINSTREL_SAMPLE_INTERVAL`), and at once after each update, one
  frame goes at a sample rate with one try, in front of the table's entries 1-3, and is sent
  alone (ath9k does not aggregate a probe). Sample rates come in kinds taken in turn INC, JUMP,
  INC, JUMP, INC, SLOW: the slowest rate of each group faster than max_tp[0]; a rate of a group
  faster than the whole table, picked along a random permutation per group; one between the
  table's fastest and slowest under 95 %. None is slower than the table's slowest.
- **Sudden death.** When max_tp[0] or max_tp[1] has more than 30 attempts in the interval and
  under a quarter succeeded, it is replaced at once by the best rate of the next lower group
  with no more streams (`minstrel_downgrade_rate`).
- **What it hears.** A status names the entries tried and their tries, and the MPDUs
  acknowledged at the last; every MPDU of an A-MPDU counts as an attempt at each try. ath9k
  reports an aggregate only when one of its subframes completes (acknowledged or given up).

**Vendor firmware** rate control is proprietary. Broadcom FullMAC chips choose rates in
firmware, and so do Qualcomm ath10k/ath11k and MediaTek mt7915+, which set `HAS_RATE_CONTROL`
in their Linux drivers. MediaTek's (AGBS) and the MT7915's fallback per MPDU are modelled from
mt76, MediaTek's own driver and MicroStation's capture: [MediaTek's MAC and
firmware](#mediateks-mac-and-firmware). The others' (the Broadcom guesses) are modelled as a per-rate
PER-threshold stepper with these parameters: step down after N consecutive failed PPDUs or PER
> p_down, probe up after T ms at PER < p_up, and treat a missing BA as all failed. It hears one
status per aggregate, once the hardware's series is done with it (so N counts aggregates that
failed through every try of their series), and counts the PER over windows of T: one starts
when the rate changes and when T passes without a step up. N = 2,
p_down = 30 %, p_up = 10 % and T = 100 ms are **guesses**, to be fitted against captures of real
APs (one sniffer and a test station that withholds BAs).

### Power save, failures, roaming

- **Power save.** The AP tracks the PM bit of the station's frames. While the station dozes, its
  frames go to the PS buffer, the TIM bit is set, and buffered broadcast follows DTIM beacons.
  PS-Poll and a frame with PM=0 release the buffer. The station's receiver is assumed on, until
  the radio power registers are known (**guess**). The test is ESP-IDF's `power_save` example
  with `WIFI_PS_MIN_MODEM`: downlink latency is bounded by the DTIM period.
- **Failures.** A wrong PSK means the AP checks message 2's MIC (today's AP logs a mismatch and
  carries on). It retransmits message 1 on the hostapd schedule, then deauthenticates
  with reason 15. Scripted deauth/disassoc take any reason code. Beacon loss reaches firmware as
  `WIFI_REASON_BEACON_TIMEOUT` (200) ([reasons][idf-reasons]) from geometry alone. A captive
  portal is a `net` mode: DNS answers the portal address and HTTP returns 302 until a POST.
- **Roaming.** Several BSSs can share an SSID on different channels and positions. 802.11k
  neighbour reports (action frames), 802.11v BSS transition requests (scriptable: "AP1 sends BTM to
  AP2"), and 802.11r FT authentication carry the MDIE/FTIE and the PMK-R0/R1 hierarchy
  ([802.11-2020 §13][ieee]). They are tested against ESP-IDF's `examples/wifi/roaming`. FT needs
  HMAC-SHA256-based key derivation (KDF-SHA256) in `esp-periph::crypto` (not present yet).

## Radio medium

- **Geometry.** Positions are in metres (x, y, floor). Walls are 2D segments, each with a material.
  Trajectories are lists of (t, point) plus speed-based `move` commands.
- **Path loss.** The default is the TGax residential model: 40.05 + 20 log10(f/2.4) +
  20 log10(min(d, 5)) + 35 log10(d/5) beyond 5 m + 18.3·F^((F+2)/(F+1)−0.46) for F floors + 5 dB
  per wall, with log-normal shadowing σ 5 dB ([TGax scenarios][tgax]). Log-distance with
  exponent n ([ITU-R P.1238][p1238]) is the alternative. Walls can have materials instead of the
  flat 5 dB: drywall 3, brick 8, concrete 15 dB, all **guesses** in the range of [NISTIR
  6055][nist]. TGax draws shadowing iid per link. Spatially correlated shadowing
  ([Gudmundson][gud]) is the option for moving devices, and per-frame Rician fading is off by
  default (**guess** when on).
- **SNR and errors.** Noise is −174 dBm/Hz + 10 log10(BW) + NF (7 dB, **guess**), giving about
  −94 dBm at 20 MHz, plus active interferers on overlapping channels (adjacent-channel
  rejection from the 802.11 spectral mask). The PER per MCS comes from AWGN BER curves (the
  ns-3 NIST/YANS models, [Pei & Henderson][pei]). A table at 0.5 dB steps for 1500-byte frames
  is scaled by length: PER(L) = 1 − (1 − PER₁₅₀₀)^(L/1500).
- **What firmware sees.** RSSI = TX power + antenna gains − path loss (± fading), rounded to
  integer dBm, in `rx_ctrl` and in scan results. The noise floor goes into its field. Station TX
  power comes from the firmware's `esp_wifi_set_max_tx_power` register, if found (**unknown**),
  and is 20 dBm otherwise.
- **Interference and contention.** Other BSSs are a duty cycle and burst length per channel.
  Above −82 dBm they defer the AP's and the station's access, and below it they add noise.
  A microwave oven is 50 % on at mains frequency, strongest on channels 7–11, at about
  −40…−60 dBm nearby (**guess**). BLE coexistence on the same chip is a time share: while the
  emulated BLE controller has a connection event or scan window, WiFi RX is lost (**guess**).
  The ESP32 shares one radio, so the share is real, but the arbiter is in the blob. Scenario
  bursts ("interference 200 ms on ch 6 at −60 dBm") are the same processes with a fixed
  window.
- **Bands and 802.11ax** (built, step 13). 2.4 GHz for all chips, plus 5 GHz for the C5. HE20
  SU PPDUs, MCS 0-11 on the medium (the C6's and C5's libraries offer MCS 0-7). OFDMA/TWT are
  left out and listed as discrepancies until a firmware uses them.

## BLE

The controller is the chip's own on the S3 and C3 (the link controller model, with the world's
link-layer central of `world::ble::link`) or the packet-level replacement in
`crates/core/esp-soc/src/ble.rs` (`--ble`). The world adds peers
with positions, TX power, advertising interval and data, and connection parameters. RSSI in
advertising reports, losses and the supervision timeout (disconnect reason 0x08) come from the
same medium at 2402–2480 MHz. Advertising events are generated only while the controller scans.
Today's scripted central and Battery Service peer become one peer kind among several (beacon,
phone central, sensor peripheral).

## Physical world for sensors

`ambient(t, pose)` returns temperature, humidity, pressure, illuminance, a sound field (sources
at positions with a level in dB SPL and a signal: tone, noise, WAV, or the page's microphone),
and the device pose and its first two derivatives. The board kit gives each part what its trait
asks for:

- `MotionSensor::set_motion`: acceleration = trajectory acceleration − gravity, rotated into the
  device frame by its orientation quaternion. Gyro = angular velocity. The board's description
  places the chip's axes (looks/config), so chips stay board-agnostic.
- `PowerChip`: ambient temperature, USB/5 V events from the timeline. The cell model stays in the
  chip.
- `RealTimeClock` and NTP: `world.epoch` + emulated time.
- New traits: `EnvironmentSensor` (T/RH/p), `LightSensor` (lux), and a microphone source that
  sums the sound field at the device (−6 dB per doubling of distance). It feeds the existing
  I2S/PDM path the page's mic frames use today.

## Scenarios and live control

One syntax for `--script`, `--world FILE`, the page and the API: time, then a command. The
existing input commands (`touch`, `serial`) live alongside.

```
0     seed 42; profile openwrt-ath9k
0     ap AP1 ssid=lab psk=secret chan=6 at 0,0 tx=20
0     wall 5,-10 5,10 concrete
0     device at 2,0
5.0   move device to 30,0 speed 1
10.0  ap AP2 ssid=lab psk=secret chan=11 at 35,0
12.0  interference chan=6 power=-60 for 200ms
15.0  ap AP1 btm AP2
20.0  ap AP1 deauth reason=3
```

## HTTP API and page (sketch; `api/openapi.yaml` follows at implementation)

- `{"t":"world","cmd":{...}}` over the WebSocket and `POST /api/command`. Commands mirror the script
  (`ap`, `move`, `place`, `wall`, `interference`, `peer`, `ambient`, `profile`, `set` for one
  parameter, `scenario` load/pause). The reply carries the emulated µs the command took effect at.
- `GET /api/world` returns entities, walls, profiles with effective parameters, and per-link
  state (RSSI, SNR, current MRR chain, queue depth and sojourn, retries, drops, BA window).
- The `state` message gains a compact `world` member: per-link RSSI, rate, retries/s and drops/s.
- `GET /api/world/pcap` gives the air as radiotap pcap (both directions, with rates and RSSI),
  for Wireshark. It also makes AP-side behaviour checkable in tests.
- `GET /api/world/journal` returns the replayable script of the session so far.
- The page gets a floor-plan canvas (drag entities, draw walls), an AP panel with profile and
  parameters, and live charts of rate, RSSI and queue per link. It draws only what
  `/api/world` describes.

## Steps

Each step is small, keeps every existing golden run passing, and ends in a firmware run that
shows it.

| # | Change | Proof |
|---|---|---|
| 0 | `crates/world` with clock, seed and journal; `Air` trait; `wifi.rs`/`net.rs`/`nat.rs` moved in behind it unchanged; SoC buses call `Air` instead of `StationLink` | `--debug wifi-frames` traces byte-identical before and after |
| 0b | Determinism: SoC RNG, RTC and NTP from the world; NAT events stamped at the poll boundary; `--record`/`--replay` | UIFlow2 on Core2: equal instruction counts in closed mode and under replay |
| 1 | Airtime-timed PPDUs replace `RX_GAP_US`; `rx_ctrl` from `RxMeta` (fixed link); TX completes after airtime; tick budget from `next_event_us`; measure cost | an iperf-style TCP download firmware gets ESP32-like rates ([Espressif iperf numbers][idf-perf]); `esp_wifi_sta_get_ap_info` RSSI matches; emulation speed within 2 % |
| 2 | Descriptor capacity and per-MPDU acceptance on ESP32; AP queue, ADDBA, A-MPDU ≤ BA window, BA/no BA, software retries, drop + BAR (`openwrt-ath9k`, fixed rate) | world unit test with a synthetic station that withholds BAs: retry/drop timeline as in ath9k; MicroStation firmware loses no segment with holds shorter than the retry budget |
| 3 | Minstrel-HT and the vendor stepper; profiles; virtual endpoints (bulk TCP source) | validation case below; unit tests pin Minstrel against the documented rules (fast downgrade at >30 attempts / <25 %) |
| 4 | Medium: geometry, path loss, walls, noise, PER; RSSI from position; `move` | "walk away at 1 m/s": firmware RSSI follows the model; beacon timeout (200) at the cell edge |
| 5 | Station TX outcome from the AP's SNR; PLCP rate decoding; error bits | the blob's own rate control steps down (rates of transmitted frames in pcap) |
| 6 | Several APs, channel tracking, scans with RSSI, MIC check + EAPOL retries, deauth/disassoc reasons, captive mode | ESP-IDF `scan` example lists both APs with model RSSI; wrong PSK → reason 15 |
| 7 | 11k/v, then 11r FT | ESP-IDF `examples/wifi/roaming` roams on BTM and on RSSI |
| 8 | Interference, contention, BLE coexistence share | throughput falls with duty cycle; a 200 ms burst shows as retries in pcap |
| 9 | Power save buffering, TIM/DTIM | ESP-IDF `power_save`: latency ≤ DTIM period; PS buffer overflow drops at 64 |
| 10 | S3 (then C3/C6) adapters: capacity, pacing removed after the JTAG experiment | same tests as 2–3 on the S3 e-paper board |
| 11 | BLE peers on the medium | scan RSSI by distance; supervision timeout when out of range |
| 12 | Ambient, pose → IMU, epoch; new sensor traits | rotate 90° in a scenario: accelerometer axes swap in firmware output; ENV readings follow a ramp |
| 13 | HE rates and `esp_wifi_rxctrl_t` on C6/C5, 5 GHz on C5 | C6 firmware reports HE MCS from the model (built: see Status) |
| 14 | BR/EDR on the ESP32's own controller; a phone with LMP, L2CAP, SDP, RFCOMM, A2DP, AVRCP | the Atom Echo's speaker firmware plays the phone's tone (built: see Status) |

### Validation case: MicroStation's full ring

MicroStation (`docs/decisions/receive-window.md`) held its ESP32 ring for 20 and 30 ms during
downlink bulk traffic. Its bench AP fell to 6 Mbit/s within a 20 ms hold and to 1 Mbit/s from
30 ms, took up to 150 ms to climb back and gave frames up from about 24 ms. Those numbers come
from its capture (`ai.tmp/artifacts/hardware-sniff.md` in MicroStation's working tree): six
scheduled stalls of the WiFi library's thread per download, 20 to 200 ms long; the 150 ms is the
median time at legacy rates after the longest stalls, the longest was about 0.5 s. The emulator
runs the same experiment with the same firmware ([the stall experiment](#the-stall-experiment)),
deterministically against the world's HTTP server, and the earlier `rxpace` runs (holds while
the network task's queue is full, up to 15, 20 or 30 ms) beside it. The firmware reads the rates
from `rx_ctrl`, as it did on hardware. Where the result is off, either the profile is the wrong
AP or a mechanism is wrong; the capture says which. The test is not to be tuned to pass.

## Modelled faithfully, approximated, faked

- **From standards and sources:** airtime and IFS, the BA window and BAR, ADDBA, retry chains,
  Minstrel-HT, fq_codel/AQL/PS-buffer limits of mac80211, the hostapd timers, TIM/DTIM, the
  11k/v/r frame formats, TGax path loss, thermal noise, AWGN PER curves.
- **Approximated:** contention from foreign BSSs as busy-time processes (no frame-level
  simulation), the PER of a whole MPDU from one SNR per PPDU, a PPDU delivered at its end rather
  than per MPDU, the station's tuned channel taken from its frames.
- **Simplified:** the NAT's TCP relay to the host (`net/nat.rs`): segments that do not start
  at the next expected byte are dropped whole (no reassembly of overlaps or out-of-order
  data), a fixed 300 ms retransmission timer without backoff or give-up, SYNs dropped silently
  when its 64 flows are busy, no window scaling, SACK or congestion control. The closed
  world's servers are behind the same relay, so this shapes throughput proofs too (R19 of
  [the risk register](audit/risks.md#r19)).
- **Faked, flagged as guesses:** vendor rate control and queue sizes, wall materials,
  microwave and coexistence patterns, partial BA and the RX FIFO, receiver on/off in power save,
  enterprise kick thresholds, OFDMA/TWT (absent).

## Biggest unknowns

- The S3 library's behaviour with several filled descriptors (the pacing rule), which blocks
  faithful backpressure on the S3, C3 and C6.
- RF channel and power registers (tuning, receiver on/off, TX power), and the PLCP rate bits and
  TX error semantics the blob's `lmac` reads.
- Partial-BA behaviour and any RX FIFO in the Espressif MAC.
- Vendor firmware rate control and queue sizes in consumer APs: guesses until measured with a
  sniffer.
- Cross-platform floating-point determinism of traces.

## References

The sources are linked where they are used; the targets are listed here.

[ieee]: https://standards.ieee.org/ieee/802.11/7028/ "IEEE 802.11-2020"
[minstrel]: https://github.com/torvalds/linux/blob/master/net/mac80211/rc80211_minstrel_ht.c
[minstrel-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rc80211_minstrel_ht.c "Linux v6.12"
[rate-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rate.c
[agg-tx-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/agg-tx.c
[mt76-connac-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt76_connac_mcu.c
[mt7915-mcu-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt7915/mcu.c
[mt7915-main-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt7915/main.c
[mt76-connac-mac-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/mediatek/mt76/mt76_connac_mac.c
[mac80211-status-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/status.c
[mtwifi-fmac]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/mac/mt_fmac.c "MediaTek mt_wifi 7.3.0.1 for the MT7915"
[mtwifi-fmac-h]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/include/mac/mac_mt/fmac/mt_fmac.h#L265
[mtwifi-ractrl]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/rate_ctrl/ra_ctrl_mt.c#L1224
[mtwifi-comm]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/embedded/include/rtmp_comm.h
[mtwifi-ra]: https://github.com/hanwckf/rt-n56u/blob/23387b278a7cf728748af606760758f5d59d1451/trunk/proprietary/rt_wifi/rtpci/7.3.0.1/mt7915/include/rate_ctrl/ra_ctrl.h
[ath9k-xmit-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/ath/ath9k/xmit.c
[ath9k-main-612]: https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/drivers/net/wireless/ath/ath9k/main.c
[tx]: https://github.com/torvalds/linux/blob/master/net/mac80211/tx.c
[fq]: https://github.com/torvalds/linux/blob/master/include/net/fq_impl.h
[cfg80211]: https://github.com/torvalds/linux/blob/master/include/net/cfg80211.h
[sta]: https://github.com/torvalds/linux/blob/master/net/mac80211/sta_info.h
[i_h]: https://github.com/torvalds/linux/blob/master/net/mac80211/ieee80211_i.h
[status]: https://github.com/torvalds/linux/blob/master/net/mac80211/status.c
[ath9k-h]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/ath9k.h
[ath9k-xmit]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/xmit.c
[ath9k-init]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath9k/init.c
[mt7915]: https://github.com/torvalds/linux/blob/master/drivers/net/wireless/mediatek/mt76/mt7915/init.c
[hostapd]: https://w1.fi/cgit/hostap/plain/hostapd/hostapd.conf
[wpa-auth]: https://w1.fi/cgit/hostap/tree/src/ap/wpa_auth.c
[owrt]: https://github.com/openwrt/openwrt/blob/main/package/network/config/wifi-scripts/files/lib/netifd/hostapd.sh
[idf-rxctrl]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/include/local/esp_wifi_types_native.h
[idf-kconfig]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/Kconfig
[idf-reasons]: https://github.com/espressif/esp-idf/blob/master/components/esp_wifi/include/esp_wifi_types_generic.h
[idf-perf]: https://docs.espressif.com/projects/esp-idf/en/latest/esp32/api-guides/wifi.html
[tgax]: https://mentor.ieee.org/802.11/dcn/14/11-14-0980-16-00ax-simulation-scenarios.docx "IEEE 802.11-14/0980r16 TGax simulation scenarios"
[p1238]: https://www.itu.int/rec/R-REC-P.1238 "ITU-R P.1238, indoor propagation"
[nist]: https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir6055.pdf "NISTIR 6055, attenuation in construction materials"
[gud]: https://doi.org/10.1049/el:19911328 "Gudmundson, correlation model for shadow fading, 1991"
[keenetic-spec]: https://keenetic.com/en/keenetic-hero-kn-1011
[ixbt-kn1011]: https://www.ixbt.com/live/comments/1673291
[keenetic-37]: https://support.keenetic.com/hero/kn-1011/en/24271-keeneticos-3-7.html
[pei]: https://www.nsnam.org/~pei/80211ofdm.pdf "Pei & Henderson, validation of OFDM error rate model in ns-3, 2010"

Also relevant: [esp32-open-mac](https://github.com/esp32-open-mac) (the MAC registers), esp32sim's
`docs/wifi-plan.md` and `wifi-c6-plan.md` (the S3/C6 MAC), and ns-3's
`MinstrelHtWifiManager` for a second reading of Minstrel-HT.
