# ZTS6216

Zilltek microphone, analog.

## For the model

- Analog MEMS microphone into a codec input: passive, no model needed.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 6 proofs run on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (6 families, 7 variants)

[espressif/esp_spot](../../../../../devices/espressif/src/esp_spot), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [maza_ai/esp32_s3](../../../../../devices/maza_ai/src/esp32_s3), [maza_ai/esp32_s31](../../../../../devices/maza_ai/src/esp32_s31), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3)
