# Alientek ATK-DNESP32S3M

ESP32-S3 board with a 160x80 TFT LCD (ST7789 (per xiaozhi driver; offsets 1/26 are typical of ST7735S 160x80 panels, unverified), SPI) display; audio: ES8388.

Research records: `alientek-atk-dnesp32s3m` (fit good). Emulated as `--device atk-dnesp32s3m` ([mod.rs](mod.rs), [device.toml](device.toml)): the
DNESP32S3M on Alientek's ESP32 AI Chat Robot carrier, with the 0.96" glass, the ES8388 with the
amplifier enabled by GPIO 42 while the headphone detect reads high, BOOT and the volume keys.
xiaozhi v2.6.0 has the board's source (`alientek/atk-dnesp32s3m-wifi`, `-4g`) but no release
build of it (its `config.json` lists none) and Alientek's materials are behind Baidu pan links, so
it is proven with that tag's own build of the board (`scripts/xiaozhi/build.sh`, the `build` entry
in [firmware.toml](firmware.toml)): it boots to the Wi-Fi configuration screen and plays its
prompt; BOOT starts the audio test.

Known discrepancies: the glass is taken to be the usual ST7735S 80 × 160 module (xiaozhi drives
it with the ST7789 driver at the ST7735S's gap); the headphone jack's switch, the amplifier's
part and the LED's kind are guesses; the carrier's size and the places on it are estimates from
Alientek's photos; the 4G build's ML307 is not modelled.

## Summary

- SoC: ESP32-S3R8, in ATK-MWS3S N16R8 (Alientek module, ESP32-S3R8 + 16 MB flash; module photo), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 160x80 TFT LCD (ST7789 (per xiaozhi driver; offsets 1/26 are typical of ST7735S 160x80 panels, unverified), SPI)
- Audio: ES8388; mics: 1 x analog (ES8388 has only analog inputs; ECM vs analog MEMS unverified); duplex full, echo reference software-only
- Note: Same pins; 4G adds the modem.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| display (alt) | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ESP32S3M.html
- product: https://www.openedv.com/docs/boards/esp32/ATK-CHAT_ROBOT.html
- wiki: https://www.openedv.com/thread-349213-1-1.html
- wiki: https://www.openedv.com/thread-352045-1-1.html
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3m-4g (no release build in config.json)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3m-4g)
- firmware: [Alientek ESP32 AI CHAT ROBOT materials, Baidu pan](https://pan.baidu.com/s/105qYoXGZSzQHU8ykuSi25Q)
- firmware: [Alientek DNESP32S3M materials, Baidu pan A盘](https://pan.baidu.com/s/1U8Yf3EYqsFpm-hPGnAWKDw)
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3m-wifi (no release build in config.json)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3m-wifi)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/538), [cnblogs.com](https://www.cnblogs.com/zdyz/p/18715431)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: BOOT (GPIO0, push-to-talk in Wi-Fi build), VOL_UP (GPIO48), VOL_DN (GPIO47), RESET; other: headphone-plug detect GPIO3; LED GPIO1
- ports and extras: TF card slot on the back of DNESP32S3M

## Confidence

low - The DNESP32S3M itself is a mini system board (ATK-MWS3S N16R8, 160x80 LCD, TF, 2x USB-C) with no audio. The ES8388, speaker, mic, headphone jack and volume keys in the xiaozhi board must sit on a carrier; Alientek's 'ESP32 AI CHAT ROBOT' (DNESP32S3M on a base with speaker, MIC, jack, VOL_UP/VOL_DN and an LTE antenna on the 4G photo) matches, but no document ties the xiaozhi config to it. LCD controller/size, amp, mic part and modem part unverified. No xiaozhi release build. 4G part: Ml307Board class (ML307 AT modem) on UART TX GPIO45 / RX GPIO21.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
