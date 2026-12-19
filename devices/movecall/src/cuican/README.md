# Movecall CuiCan (璀璨 AI 吊坠)

ESP32-S3 round AI pendant, double-sided with two 1.28" 240x240 TFT LCDs (GC9A01, SPI); audio:
ES8311 + AW8010AFCR, published on OSHWHub.

Emulated as `--device movecall-cuican` ([mod.rs](mod.rs), [device.toml](device.toml)): the
GC9A01, the ES8311 with the amplifier's enable, the WS2812 and BOOT, 8 MB of flash. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI)
- Audio: ES8311 + AW8010AFCR; mics: 1 x AP2718AT; 1609 8 ohm 1 W speaker; duplex full, echo
  reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [AW8010](../../../../crates/chips/src/audio/aw8010) | analog (GPIO enable) |
| mic | [AP2718AT](../../../../crates/chips/src/audio/ap2718at) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |

Other parts: status LED (GPIO 21, xiaozhi's SingleLed; the vendor page says one white indicator)

## Links

- product: https://oshwhub.com/movecall/cuican-ai-pendant-lights-up-y
- [xiaozhi board movecall/cuican-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/cuican-esp32s3)
- [CSDN article](https://blog.csdn.net/klandor2008/article/details/146719686)

## Looks

- case: round pendant, 46.6 mm diameter x 9.6 mm, 23 g, black shell; 3D files on MakerWorld;
  mainboard 34.2 x 35.3 mm
- a screen on each face; one side key (BOOT); USB-C (5 V, charging); one white LED
- inputs: BOOT GPIO 0 (click toggles chat); a side key (per the vendor page; not in the code)
- battery: 1S Li-ion, 401725 150 mAh in the BOM (the text says 120 mAh)

## Known discrepancies

- The glass is taken to have its source lines reversed (xiaozhi mirrors X).
- The AW8010 has no model (its enable is taken as the speaker's supply).
- Where the BOOT key sits is a guess.
- The code drives one panel; how the second is wired (a shared bus, say) is not verified.
- The microphone's maker and the charger part are unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
