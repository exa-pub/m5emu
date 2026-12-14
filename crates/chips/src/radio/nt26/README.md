# NT26

maker unknown 4G modem, UART (AT).

## For the model

- LTE Cat.1 module, AT commands over UART. m5emu: not modelled.
- esp-ml307 treats it as an EC801E: an AT+CGMR reply starting with "NT26K" selects the Quectel-style driver ([at_modem.cc](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/at_modem.cc#L33-L34)), so it speaks the [EC801E](../ec801e/README.md) command set (AT+QIOPEN etc.). Its maker is (unverified).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [78/esp-ml307: src/ec801e](https://github.com/78/esp-ml307/blob/e05390b934c43eca1a4c5a6e7eacb2e99b91bd43/src/ec801e/ec801e_at_modem.cc)

## Devices using it (2 families, 2 variants)

[alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2) (option), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3) (option)
