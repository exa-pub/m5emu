# LMA3729T381-OY3S

LinkMems microphone, analog.

## For the model

- Analog MEMS microphone into a codec input: passive, no model needed.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (5 families, 5 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1)
