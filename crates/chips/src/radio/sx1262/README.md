# SX1262

Semtech sub-GHz LoRa transceiver on SPI with BUSY and DIO1 lines.

- m5emu: [mod.rs](mod.rs), a stub of the SPI command interface (status, registers with the
  version string, the data buffer, the chip mode); no radio.
- Datasheet: [SX1261/2 (Semtech)](https://www.semtech.com/products/wireless-rf/lora-connect/sx1262)
- Driver: [RadioLib SX126x](https://github.com/jgromes/RadioLib/tree/master/src/modules/SX126x)
- Devices: [lilygo/t_deck](../../../../../devices/lilygo/src/t_deck)

## Known discrepancies

BUSY is never high; TX and RX never complete; nothing is sent or received.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any SPI transfer without a panic.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- The model is a stub: it answers enough for firmware to go on, nothing more.
