# NT26

maker unknown 4G modem, UART (AT).

## For the model

- m5emu models it as 78/uart-eth-modem drives it ([mod.rs](mod.rs)), on a UART with its handshake lines (`Board::with_uart`, `with_uart_line`): 4-byte-header frames at 3 Mbit/s carrying AT commands and Ethernet frames, MRDY/SRDY with the 50 µs acknowledgement, the data device started by `AT+ECNETDEVCTL=2,1,1` and the handshake frame, and Ethernet into a network of its own, the operator's (DHCP, DNS; closed in the suite, a NAT to the host otherwise) ([uart_eth_modem.h](https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/include/uart_eth_modem.h#L330-L392), [control](https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/src/uart_eth_modem_control.cc), [transport](https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/src/uart_eth_modem_transport.cc), [WORKING_PRINCIPLE.md](https://github.com/78/uart-eth-modem/blob/f34953c9090ce934351143e00d49261a602c3c52/WORKING_PRINCIPLE.md)). xiaozhi's `Nt26Board` uses this path; `--debug modem` prints the AT traffic.
- esp-ml307 treats it as an EC801E: an AT+CGMR reply starting with "NT26K" selects the Quectel-style driver ([at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L33-L34)), so it speaks the [EC801E](../ec801e/README.md) command set (AT+QIOPEN etc.); that path is not modelled. Its maker is (unverified).
- Guesses (no AT manual or log of the module found): it is already set up as the driver leaves it (NAT mode, 3 Mbit/s); answers 1 ms after a command; registered at once; made-up revision, IMEI, IMSI and ICCID; `+ECNETDEVCTL: 2,1,1,<state>`; it sends only while MRDY is low and holds SRDY low while it has frames; the network is the world's 10.0.2.x.

## Known discrepancies

- Answers and registration are immediate, the signal and operator fixed, the identities made up; TLS
  is the SoC's own, carried through the module.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any AT command line without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [78/esp-ml307: src/ec801e](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ec801e/ec801e_at_modem.cc)

## Devices using it (2 families, 2 variants)

[alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2) (option), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3) (option)
