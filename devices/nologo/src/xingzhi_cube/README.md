# Nologo Xingzhi Cube (无名科技星智)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: MAX98357A (MAX98357AEWL+T, WLP-9). 3 variants below.

Research records: `nologo-xingzhi-cube--1-54-tft-wi-fi-4g-builds`, `nologo-xingzhi-cube--0-85-tft-wi-fi-4g-builds`, `nologo-xingzhi-cube--0-96-oled-wi-fi-4g-builds` (fit good). Emulated as `--device xingzhi-cube-1.54tft`, `xingzhi-cube-0.85tft` and `xingzhi-cube-0.96oled`
([mod.rs](mod.rs), [device.toml](device.toml)): the display (ST7789, NV3023 or SSD1306), the
INMP441 microphone and MAX98357A amplifier on I2S, the WS2812, BOOT and volume keys, the
charger's status on GPIO 38. Proven with the xiaozhi v2.6.0 Wi-Fi builds of all three: each
boots to the Wi-Fi configuration screen and plays its prompt; on the 1.54" volume + raises the
volume. The ML307R on GPIO 11/12 runs the 4G builds of all three: each finds the module,
registers, and makes its OTA check through the module's HTTP client.

Known discrepancies: the ML307R's guesses ([its README](../../../../crates/chips/src/radio/ml307/README.md)); the board is taken to
be on USB and charging (GPIO 38 high; the power latch on GPIO 21 does not switch it off); the
battery ADC is not modelled; the NV3023 is a stub (RAM size from drivers) and the 0.85" glass's
row direction and colour order are inferred from xiaozhi's MADCTL settings; the cube's size and
the keys' places are estimated (no dimensions published).

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM. Vendor schematic of the Xingzhi AI base board (title block 2025-02-08) shows a bare ESP32-S3R8 (QFN56) plus external 16 MB W25Q128JVSIQ NOR flash; the shop lists the product as 'ESP32S3N16R8'. config.json has empty sdkconfig_append (xiaozhi defaults: 16 MB flash, octal PSRAM).
- Audio: MAX98357A (MAX98357AEWL+T, WLP-9); mics: 1 x INMP441; duplex full, echo reference software-only

## Variants

### 1.54" TFT (Wi-Fi / 4G builds)

- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Note: Same base board with or without the ML307 module.

### 0.85" TFT (Wi-Fi / 4G builds)

- Display: 0.85" 128x128 TFT LCD (NV3023, SPI)
- Note: Same board with or without the ML307 module.

### 0.96" OLED (Wi-Fi / 4G builds)

- Display: 0.96" 128x64 OLED (SSD1306, I2C)
- Note: Same base board with or without the ML307 module.

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |  |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | 1.54" TFT |
| power | [ME4055](../../../../crates/chips/src/power/me4055) | none |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |  |
| sensor (alt) | [AHT30](../../../../crates/chips/src/sensor/aht30) | I2C |  |
| display | [NV3023](../../../../crates/chips/src/display/nv3023) | SPI | 0.85" TFT |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | 0.96" OLED |


## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.nologo.tech/product/esp32/esp32s3/esp32s3ai/esp32s3ai.html
- product: https://www.nologo.tech/product/esp32/esp32s3/esp32s3xiazohi_0.85/
- schematic: https://www.nologo.tech/assets/img/esp32/esp32s3ai/9.png
- schematic: https://ziliao.nologo.tech/%E6%97%A0%E5%90%8D%E7%A7%91%E6%8A%80Nologo%E8%B5%84%E6%96%99/ESP32%E5%BC%80%E5%8F%91%E6%9D%BF/ESP32S3%E6%98%9F%E6%99%BAAI/%E5%8E%9F%E7%90%86%E5%9B%BE
- pinout: https://www.nologo.tech/assets/img/esp32/esp32s3ai/12.png
- firmware: xiaozhi boards [xingzhi-cube-1.54tft-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-1.54tft-ml307), [xingzhi-cube-1.54tft-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-1.54tft-wifi), [xingzhi-cube-0.85tft-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-0.85tft-ml307), [xingzhi-cube-0.85tft-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-0.85tft-wifi), [xingzhi-cube-0.96oled-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-0.96oled-ml307), [xingzhi-cube-0.96oled-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-cube-0.96oled-wifi)
- firmware: [Nologo xingzhi-ai firmware and 3D case files](https://github.com/NologoTech/xingzhi-ai)
- firmware: [RealDeco ESPHome YAML xingzhi-cube-1.54](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Xingzhi)
- firmware: [Nologo xingzhi-ai v1.6.2 cube 1.54 Wi-Fi](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_1.54_wifi-v1.6.2.rar) (factory; Variant 1.54tft-wifi. RAR5 archive, not zip (no unrar here, contents unchecked); other skins (aniya, jumao, labixiaoxin) in the same release)
- firmware: [Nologo xingzhi-ai v1.6.2 cube 1.54 4G](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_1.54_4g-v1.6.2.rar) (factory; Variant 1.54tft-ml307. RAR5 archive, not zip (contents unchecked))
- firmware: [Nologo xingzhi-ai v1.6.2 cube 0.85 Wi-Fi](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_0.85_wifi-v1.6.2.rar) (factory; Variant 0.85tft-wifi. RAR5 archive, not zip (contents unchecked))
- firmware: [Nologo xingzhi-ai v1.6.2 cube 0.85 4G](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_0.85_4g-v1.6.2.rar) (factory; Variant 0.85tft-ml307. RAR5 archive, not zip (contents unchecked))
- firmware: [Nologo xingzhi-ai v1.6.2 cube 0.96 Wi-Fi](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_0.96_wifi-v1.6.2.rar) (factory; Variant 0.96oled-wifi. RAR5 archive, not zip (contents unchecked))
- firmware: [Nologo xingzhi-ai v1.6.2 cube 0.96 4G](https://github.com/NologoTech/xingzhi-ai/releases/download/v1.6.2/firmware-xingzhi_cube_0.96_4g-v1.6.2.rar) (factory; Variant 0.96oled-ml307. RAR5 archive, not zip (contents unchecked))

## Looks

- case: printable STL parts per variant (front panel, mid frame, back cover, three top keys) for 0.85/0.96/1.54, Wi-Fi and 4G, plus key-chain backs and robot/charging bases ([3DModel](https://github.com/NologoTech/xingzhi-ai/tree/main/3DModel))
- front: the screen; top: three keys (STL "顶面三个按键"; likely BOOT and volume+/-, estimate); dimensions not published (size drawing image only on the [product page](https://www.nologo.tech/product/esp32/esp32s3/esp32s3ai/esp32s3ai.html))
- inputs: BOOT (GPIO0), power key (latch circuit); 1.54" and 0.96": also volume+ (GPIO40), volume- (GPIO39)
- battery: single-cell LiPo, voltage on ADC2_CH6 (GPIO17) divider

## Confidence

1.54" TFT (Wi-Fi / 4G builds): high - Vendor schematic (Xingzhi AI base board, 2025-02-08) and pinout table match the cube config.h pin for pin (mic 4/5/6, amp 7/15/16, TFT 8/9/10/13/14/18, OLED I2C 41/42, vol 39/40, 4G UART 11/12, BAT ADC 17, RGB 48); they confirm ESP32-S3R8, 16 MB flash, INMP441, MAX98357A, ME4055. Unverified: speaker rating, battery capacity, LCD/OLED panel makers, the exact power-switch IC. RealDeco ESPHome YAML names the panel ST7789V (240x240, inverted colours). DualNetworkBoard (Wi-Fi or ML307).; 0.85" TFT (Wi-Fi / 4G builds): ...

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 7 with a golden recorded from the emulator; they reached 6 of 6 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
