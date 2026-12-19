# esp-soc

The machine around an Espressif SoC — scheduler, device time, console, scripts, the board
interface, the web server and protocol — written once for every chip (`Machine<S: Soc>`).

It began as the `esp-soc` crate of [esp32sim](https://github.com/joakimeriksson/esp32sim-dev)
(MIT, see `LICENSE`) at commit `2f9443a`, with this project's changes on top: `BoardModel` gained
what a web-controlled board needs (`spi_exchange`, `host_command`, `host_state`, `host_info`, ...),
`SocBus` gained `take_audio`, `mic_input`, `flash_image` and `wifi_state`, the machine got `Host`
(pause, power, flashing from the page), and `machine/web.rs` and `web.rs` are this project's page
protocol and HTTP API. It is ours to change now; see `THIRD_PARTY.md`.

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E5 (manual): `crates/m5emu/tests/branch.rs` and `snapshot.rs` compare branched and restored
  runs with uninterrupted ones on ten configurations (every SoC, both co-processor pairs);
  lockstep with `M5EMU_LOCKSTEP_EAGER=1` checks lazy device time (`devtime.rs`).
- E4: every proof runs on `Machine`.
- E3: 92 tests: the cost model (`tests/cost_model.rs`), parsers (`tests/parsers.rs`), the web
  server (`src/web/tests.rs`), JSON, ELF, BLE peer and link controller, WS2812, DCS panel.
- Gaps: virtual quanta and round batching are claimed bit-exact but never compared with plain
  rounds; environment knobs change scheduling unlogged ([R9](../../../docs/audit/risks.md#r9),
  [R12](../../../docs/audit/risks.md#r12)); unbounded queues and the API's trust in callers
  ([R14](../../../docs/audit/risks.md#r14), [R15](../../../docs/audit/risks.md#r15)).
