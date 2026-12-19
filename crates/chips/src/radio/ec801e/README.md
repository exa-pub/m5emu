# EC801E

Quectel 4G modem, UART (AT).

## For the model

- LTE Cat.1 module, AT commands over UART. m5emu: not modelled.
- Same bring-up as [ML307](../ml307/README.md) (baud probe, standard 3GPP commands); identified by an AT+CGMR reply starting with "EC801E" ([at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L23-L32)); the driver sends ATE0 first ([ec801e_at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ec801e/ec801e_at_modem.cc#L18-L19)).
- Data path uses Quectel commands: AT+QIOPEN / AT+QISEND / AT+QICLOSE (TCP/UDP), AT+QSSL*, AT+QMT* (MQTT), AT+QSCLK (sleep) ([ec801e_tcp.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ec801e/ec801e_tcp.cc#L101-L149)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [78/esp-ml307: src/ec801e](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ec801e/ec801e_at_modem.cc)

## Devices using it (3 families, 3 variants)

[alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2) (option), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3) (option), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3) (option)
