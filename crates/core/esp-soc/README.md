# esp-soc

The machine around an Espressif SoC — scheduler, device time, console, scripts, the board
interface, the web server and protocol — written once for every chip (`Machine<S: Soc>`).

It began as the `esp-soc` crate of [esp32sim](https://github.com/joakimeriksson/esp32sim-dev)
(MIT, see `LICENSE`) at commit `2f9443a`, with this project's changes on top: `BoardModel` gained
what a web-controlled board needs (`spi_exchange`, `host_command`, `host_state`, `host_info`, ...),
`SocBus` gained `take_audio`, `mic_input`, `flash_image` and `wifi_state`, the machine got `Host`
(pause, power, flashing from the page), and `machine/web.rs` and `web.rs` are this project's page
protocol and HTTP API. It is ours to change now; see `THIRD_PARTY.md`.

## Known discrepancies

- The CPU runs at the clock the firmware selects (crystal, PLL at 80/160/240 MHz, RC_FAST, with the
  divider), but the APB clock is taken to be 80 MHz whatever the CPU runs from: on the real chip it
  follows the crystal while the CPU does, so timers and UARTs clocked by APB run fast during the
  ROM's short phase on the crystal. An ESP32 CPU on the APLL is taken to run at 80 MHz.
- WiFi transmit rate: the ESP32, S3, C3, C6, C5 and S31 send each frame at the rate their library
  wrote into its PLCP1 word, once, and the library retries; an HE MCS 8 or 9 goes as HT MCS 7 (the
  world's access point is HT). The transmit result word carries the ACK's SNR as the station heard
  it, from the same path as the frame (not measured: the hardware's SNR estimate is not documented).
- The computer on the USB cable binds CDC-ACM and the video class (MJPEG only) and nothing else yet
  (no HID, no mass storage).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual): `scripts/regress.py --twice same+branch+snapshot` runs every proof again, as a
  branch and from a snapshot saved at a random time, byte for byte against the straight run;
  `--twice env:...` with virtual quanta, round batching or lazy device time off
  ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)): 1,440 of 1,440 and 120 of 120 identical
  (WP3); `crates/m5emu/tests/branch.rs` and `snapshot.rs` per SoC; lockstep with
  `M5EMU_LOCKSTEP_EAGER=1` (`devtime.rs`).
- E4: every proof runs on `Machine`.
- E3: 88 tests: the cost model (`tests/cost_model.rs`), parsers (`tests/parsers.rs`), the web
  server (`src/web/tests.rs`: Host check against DNS rebinding, origin check, answers of
  `POST /api/command`, every route), the protocol's message rules (`src/protocol.rs`), paths
  confined to `--files` (`src/host.rs`), JSON, ELF, BLE peer and link controller, the USB host and UVC.
  `crates/m5emu/src/api_spec.rs` holds `api/openapi.yaml` and the code together both ways.
  Robustness: the USB host enumerates random devices (`tests/usb_host_fuzz.rs`) and the phone's
  GATT client takes any answer (`tests/ble_peer_fuzz.rs`) without a panic.
- E3: `knobs.rs` names every environment variable and what it may change
  (`crates/m5emu/tests/knobs.rs` holds the source to it).
- Gaps: the determinism and snapshot comparisons run by hand, not in CI (the nightly workflow
  runs the round trips on three images and has not run yet); the web server's queues
  are bounded only by the run loop draining them ([R15](../../../docs/audit/risks.md#r15)).
