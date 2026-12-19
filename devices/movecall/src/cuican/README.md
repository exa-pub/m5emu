# Movecall CuiCan (璀璨 AI 吊坠)

ESP32-S3 board with a 1.28" 240x240 TFT LCD (GC9A01, SPI) display; audio: ES8311 + AW8010AFCR.

Research records: `movecall-cuican-esp32s3` (fit good). Emulated as `--device movecall-cuican` ([mod.rs](mod.rs), [device.toml](device.toml)): the
GC9A01, the ES8311 with the amplifier's enable, the WS2812 and BOOT, 8 MB of flash. Proven with
xiaozhi v2.6.0 (`movecall-cuican-esp32s3`): it boots to the Wi-Fi configuration screen and plays
its prompt; BOOT starts the audio test.

Known discrepancies: the glass is taken to have its source lines reversed (xiaozhi mirrors X);
the AW8010 has no model (its enable is taken as the speaker's supply); where the BOOT key sits
is a guess.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI)
- Audio: ES8311 + AW8010AFCR; mics: 1 x AP2718AT; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [AW8010](../../../../crates/chips/src/audio/aw8010) | analog (GPIO enable) |
| mic | [AP2718AT](../../../../crates/chips/src/audio/ap2718at) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |

Other parts: status LED (GPIO21 (xiaozhi SingleLed); vendor page says one white indicator)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/movecall/cuican-ai-pendant-lights-up-y
- firmware: [xiaozhi board movecall/cuican-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/cuican-esp32s3)
- sources: [xiaozhi-esp32: cuican-esp32s3/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/cuican-esp32s3/config.json), [xiaozhi-esp32: cuican-esp32s3/movecall_cuican_esp32s3.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/cuican-esp32s3/movecall_cuican_esp32s3.cc), [blog.csdn.net](https://blog.csdn.net/klandor2008/article/details/146719686)

## Looks

- case: round pendant, 46.6 mm diameter x 9.6 mm, 23 g, black shell ([OSHWHub](https://oshwhub.com/movecall/cuican-ai-pendant-lights-up-y)); 3D files on MakerWorld
- two 1.28" 240x240 round GC9A01 LCDs on opposite faces; one side button (BOOT); USB-C (5 V, charging); one white LED; 1609 8 ohm 1 W speaker
- battery 120 mAh per the text, 401725 150 mAh per the BOM; mainboard 34.2 x 35.3 mm
- inputs: BOOT button GPIO0 (click toggles chat); side button (per vendor page; not in code)
- battery: 1S Li-ion, 401725 150 mAh in BOM (text says 120 mAh)

## Confidence

high - OSHWHub project page names module, display, codec, mic, amp, speaker, battery; flash 8 MB also set by CONFIG_ESPTOOLPY_FLASHSIZE_8MB. Pendant is double-sided with two 1.28in GC9A01 screens but the code drives one panel (wiring of the second, e.g. shared bus, not verified). Mic maker and charger part unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
