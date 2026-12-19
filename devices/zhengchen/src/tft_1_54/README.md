# Zhengchen 1.54" TFT (征辰科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed.

Research records: `zhengchen-1.54tft` (fit good). Emulated as `--device zhengchen-1.54tft`
([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789, the I2S microphone and amplifier,
BOOT and volume keys, the battery pad and charge status, and the 4G build's ML307. Proven with
xiaozhi v2.2.6 (`zhengchen-1.54tft-wifi` to its Wi-Fi setup screen, `-ml307` through its modem to
the network). Pins from config.h, the same in v2.2.6 and v2.6.0.

Not run: v2.6.0 (and v2.5.2) restart in a loop on a race in the board's own code:
`SetupHighTempWarningPopup` creates an LVGL object from the main task without the LVGL lock while
the LVGL task refreshes on the other core, which finds the screen's child count raised and its
child array not yet allocated (`layout_update_core`, LoadProhibited at 0). The emulator hits it at
every start; on the board it depends on timing (status `firmware-bug`).

Known discrepancies: the battery divider is taken to halve the cell (it fits the ADC levels of
`power_manager.h`), the board to be on USB and charging (GPIO 9 high); the GPIO 2 latch is not
modelled; the looks are a guess (nothing published without a login).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty sdkconfig_append (xiaozhi defaults: 16 MB flash, octal PSRAM); sizes not confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Note: Both builds share pins.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- runnable images: [firmware.toml](firmware.toml)
- product: https://e.tb.cn/h.6Gl2LC7rsrswQZp
- firmware: xiaozhi boards [1.54tft-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-ml307), [1.54tft-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-wifi)
- sources: [item.taobao.com](https://item.taobao.com/item.htm?id=910415649347)

## Looks (from the research only)

- inputs: BOOT button (GPIO0); volume+ (GPIO10); volume- (GPIO39)
- battery: LiPo; battery ADC on ADC1_CH7 (GPIO8)

## Confidence

low - Board code only; the Taobao page needs login, no schematic or spec text found. Mic/amp parts, module, PSRAM/flash sizes, charger and battery unverified. Both builds share pins (4G adds ML307 on 11/12).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
