# Movecall Moji

ESP32-S3 board with a 1.28" 240x240 TFT LCD (GC9A01, SPI) display; audio: ES8311 + NS4150B.

Research records: `movecall-moji-esp32s3` (fit good). Emulated as `--device movecall-moji` ([mod.rs](mod.rs), [device.toml](device.toml)): the GC9A01,
the ES8311 with the NS4150B on its CTRL pin, the WS2812 and BOOT. Proven with xiaozhi v2.6.0
(`movecall-moji-esp32s3`): it boots to the Wi-Fi configuration screen and plays its prompt; BOOT
starts the audio test.

Known discrepancies: the glass is taken to have its source lines reversed (xiaozhi mirrors X);
where the BOOT key sits on the sphere is a guess.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x AP2718AT; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [AP2718AT](../../../../crates/chips/src/audio/ap2718at) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |

Other parts: status LED (GPIO21 (xiaozhi SingleLed); vendor page says one white indicator)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/movecall/moji-xiaozhi-ai-derivative-editi
- firmware: [xiaozhi board movecall/moji-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/moji-esp32s3)
- sources: [xiaozhi-esp32: moji-esp32s3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji-esp32s3/config.h), [makerworld.com.cn](https://makerworld.com.cn/zh/@MoveCall)

## Looks

- case: round, 49.7 mm diameter, 37 g, matte white shell, 0.5 mm clear acrylic front ([OSHWHub](https://oshwhub.com/movecall/moji-xiaozhi-ai-derivative-editi)); 3D files on MakerWorld
- front: 1.28" 240x240 round GC9A01 LCD and mic port; back: BOOT button and USB-C (5 V, no battery); one white LED; 2828 4 ohm 3 W speaker
- mainboard 21 x 31.3 mm; 15 mm rubber foot
- inputs: BOOT button GPIO0

## Confidence

high - OSHWHub page names module, display and panel, codec, mic, amp, speaker. Power section names no parts (USB-C 5 V; whether a battery is fitted is unclear). Mic maker unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
