# Minsi K08 Dual Network (敏思科技)

ESP32-S3 board with a 240x240 TFT LCD (ST7789, SPI) display; audio: MAX98357.

Research records: `minsi-k08-dual` (fit good). Emulated as `--device minsi-k08-dual` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(no chip select), the INMP441 and MAX98357 on I2S, the WS2812, BOOT and volume keys, the
charger's status on GPIO 3. Proven with xiaozhi v2.6.0 (`minsi-k08-dual`): it starts on the 4G
module and waits for it; a double click of BOOT switches to Wi-Fi and reboots into the Wi-Fi
configuration screen, which plays its prompt; volume + then raises the volume.

Known discrepancies: the ML307R has no model; the glass's orientation (a quarter turn, source
lines reversed) is inferred from xiaozhi's swap/mirror/offset settings; the board is taken to be
on USB and charging (GPIO 3 high); the battery ADC and the lamp on GPIO 18 (which is also the
microphone's data line in the board code) are not modelled; the looks are estimated (no photo).

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (README: ESP32S3N16R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal (R8) PSRAM
- Display: 240x240 TFT LCD (ST7789, SPI)
- Audio: MAX98357; mics: 1 x INMP441; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://item.taobao.com/item.htm?id=889892765588
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/minsi-k08-dual)

## Looks

- inputs: BOOT GPIO0; volume up GPIO47; volume down GPIO46
- battery: large battery (README, capacity unknown); ADC1 CH0 voltage

## Confidence

medium - Module, amp and mic named in the vendor README; pins from code. It is a retrofitted K08 'transparent mecha' speaker. Battery capacity, speaker and price unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 4 modelled parts, not inmp441, ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
