# SX1262

Semtech sub-GHz LoRa transceiver on SPI with BUSY and DIO1 lines.

- m5emu: [mod.rs](mod.rs), a stub of the SPI command interface (status, registers with the
  version string, the data buffer, the chip mode); no radio.
- Datasheet: [SX1261/2 (Semtech)](https://www.semtech.com/products/wireless-rf/lora-connect/sx1262)
- Driver: [RadioLib SX126x](https://github.com/jgromes/RadioLib/tree/master/src/modules/SX126x)
- Devices: [lilygo/t_deck](../../../../../devices/lilygo/src/t_deck)

## Known discrepancies

BUSY is never high; TX and RX never complete; nothing is sent or received.
