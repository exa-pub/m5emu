# Movecall Moji 2.0

Open-hardware ESP32-C5 desktop robot with a round 1.5" 360x360 IPS LCD (ST77916, QSPI); audio:
ES8311.

Emulated as `--device movecall-moji2` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST77916
on quad SPI, the ES8311, the WS2812, the BOOT key and the battery's divider. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C5, 1 cores at 240 MHz; flash size unknown, quad PSRAM (CONFIG_SPIRAM_MODE_QUAD) of
  unknown size
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |

Other parts: status LED (GPIO 10 behind the light guide)

## Links

- product: https://oshwhub.com/movecall/moji2
- sources: [xiaozhi board movecall/moji2-esp32c5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/moji2-esp32c5)
  ([config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji2-esp32c5/config.json), [README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji2-esp32c5/README.md))

## Looks

- case: matte white shell with a light guide, 46.3 x 46.3 mm acrylic front, 18 mm feet
  ([OSHWHub](https://oshwhub.com/movecall/moji2)); overall size not published; mainboard
  21 x 33.5 mm
- side: slide power switch; USB-C (charge and flash); BOOT (GPIO 28) on the board; 2828 4 ohm 3 W
  speaker
- battery: 1S Li-ion, 602040 550 mAh in the BOM (the text says 500 mAh)

## Known discrepancies

- The flash and PSRAM sizes are not published (16 MB and 8 MB assumed; xiaozhi's default is 16 MB
  flash).
- The amplifier is unnamed and taken as switched by the PA line; the mic is not named.
- The slide switch and the charger are not modelled.
- The shell's size and the places are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
