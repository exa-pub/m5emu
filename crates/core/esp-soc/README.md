# esp-soc

The machine around an Espressif SoC — scheduler, device time, console, scripts, the board
interface, the web server and protocol — written once for every chip (`Machine<S: Soc>`).

It began as the `esp-soc` crate of [esp32sim](https://github.com/joakimeriksson/esp32sim-dev)
(MIT, see `LICENSE`) at commit `2f9443a`, with this project's changes on top: `BoardModel` gained
what a web-controlled board needs (`spi_exchange`, `host_command`, `host_state`, `host_info`, ...),
`SocBus` gained `take_audio`, `mic_input`, `flash_image` and `wifi_state`, the machine got `Host`
(pause, power, flashing from the page), and `machine/web.rs` and `web.rs` are this project's page
protocol and HTTP API. It is ours to change now; see `THIRD_PARTY.md`.
