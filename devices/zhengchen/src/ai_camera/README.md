# Zhengchen AI Camera (征辰科技)

ESP32-S3 board with a 320x240 TFT LCD (ST7789, SPI) display; audio: ES8311 + ES7210; camera: yes, sensor unnamed.

Research records: `zhengchen-cam` (fit ideal). Not emulated yet.

Related: Pin map closely follows the LCKFB SZPI ESP32-S3 design (group 4).

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (listing title 'ESP32S3N16R8'), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM. Taobao title quoted in the upstream README: '小智AI带摄像头支持识物双麦克风打断 ESP32S3N16R8开发板'. Module vs bare chip not confirmed.
- Display: 320x240 TFT LCD (ST7789, SPI)
- Audio: ES8311 + ES7210; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (unverified)
- Camera: yes, sensor unnamed
- Note: Both builds share pins.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| ioexp | [PCA9557](../../../../crates/chips/src/io_expander/pca9557) | I2C |

Other parts: WS2812-type addressable LED (status LED on GPIO48 (xiaozhi SingleLed = 1-LED led_strip))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://e.tb.cn/h.hBc8Gcx9cUluJJO
- firmware: xiaozhi boards [cam-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam-ml307), [cam](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam)
- firmware: [vendor 'modified' (魔改) firmware, maintained separately per README](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam-ml307/README.md)
- firmware: [vendor 'modified' (魔改) firmware, maintained separately per README](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam/README.md)
- sources: [item.taobao.com](https://item.taobao.com/item.htm?id=961460244824)

## Looks (from the research only)

- inputs: BOOT button (GPIO0); volume+ (GPIO3); volume- (GPIO46)
- battery: LiPo; battery ADC on ADC1_CH9 (GPIO10)

## Confidence

medium - Board code plus the vendor's listing title (ESP32S3N16R8, camera, dual mic). Census hint lists only ES8311; the code also uses an ES7210 and a PCA9557. The pin map (PCA9557 0x19, ES7210 0x82, DVP pins, LCD on 40/41/39) closely follows the LCSC/Lichuang ESP32-S3 'Shizhanpai' board design; unverified: display size, camera sensor, mic parts, amp, battery, charger.
