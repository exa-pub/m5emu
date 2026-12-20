# ML307

China Mobile IoT 4G modem, UART (AT).

## For the model

- m5emu models it at the AT-command level ([mod.rs](mod.rs)), on a UART of the board
  (`Board::with_uart`): identification, SIM, registration, signal and operator queries, the default
  PDP context, the module's HTTP client (`AT+MHTTP*`) and TCP sockets (`AT+MIP*`), which reach the
  world through the module's own IP stack (`world::net::stack`) on a network of its own, the
  operator's. That network is closed in the regression suite (names resolve, connections are
  refused) and has a NAT to the host's network otherwise (not recorded by `--record`). `--debug
  modem` prints the commands and answers.
- Bring-up as xiaozhi firmware does it (esp-ml307): probe "AT" at 115200, then 921600, 460800 ...
  9600, switch with AT+IPR ([at_uart.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc#L421-L430), [L460](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc#L460)); identify by AT+CGMR, whose reply must start
  with "ML307" ([at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L23-L39)); then AT+CPIN?, AT+CEREG=2 / AT+CEREG?, AT+CGSN=1, AT+ICCID,
  AT+CSQ, AT+CFUN ([at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L65-L160)). An ML307R reports `ML307R-DL-MBRH0S00` ([a xiaozhi log](https://github.com/xinnan-tech/xiaozhi-esp32-server/issues/2077)).
- Data path uses China Mobile's own commands: AT+MIPCALL (PDP), AT+MIPOPEN / AT+MIPSEND /
  AT+MIPCLOSE (TCP/UDP), AT+MSSLCFG, AT+MQTT*, AT+MHTTP* ([ml307_tcp.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_tcp.cc#L119-L183), [ml307_http.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_http.cc),
  [ml307_at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_at_modem.cc#L81)).

## Known discrepancies

- Guesses (the AT manual is not public): no echo; answers 1 ms after the command; registered at once
  with CSQ 25 on "CHINA MOBILE", the signal and operator fixed; made-up IMEI and ICCID; the HTTP
  request's form and 1024-byte body pieces; the error codes of a failed socket open and a
  disconnect.
- Not modelled: the module's own TLS (an HTTPS request or a socket that asks for it fails its
  handshake once TCP is up), MQTT, UDP sockets, sleep, the DTR and RI lines.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 8 proofs reached it (8 with console checks, 8 with a golden picture) on 7 devices, of 25 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 7 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any AT command line without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [78/esp-ml307: src/ml307](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ml307/ml307_at_modem.cc) (the driver xiaozhi boards use)
- [78/esp-ml307: at_uart.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_uart.cc) (framing, URCs, baud detection)
