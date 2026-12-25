# Spotpear "Ball" (1.28" round, v1/v2/v3)

ESP32-S3 board with a 1.28" 240x240 round TFT LCD (GC9A01). "Ball" is RealDeco's name for three
Spotpear hardware revisions: v1 is the original ESP32-S3-1.28inch-AI without legs, v2 the "legs"
version (Spotpear's AI driver board, emulated as `--device sp-esp32-s3-1.28-box` in
[esp32_s3_ai_driver_board](../esp32_s3_ai_driver_board)), v3 the ESP32-S3-1.28inch-AI-legs-Bat
with a camera.

Emulated as `--device spotpear-ball-v1` ([device.toml](device.toml), [Wiring](#wiring)): the
GC9A01, the I2S microphone and amplifier and
BOOT. v3 is emulated as `--device spotpear-ball-v3` (OV5640, ES8311 + ES7210) and
`spotpear-ball-v3-low` (GC0308, ES8311): the GC9A01, the codecs and NS4150B, the camera on the
codec's I2C bus, the microSD on a one-bit SD bus. Pins from Spotpear's xiaozhi 2.1.0 source and
the schematic. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz, 8 MB octal PSRAM; v1/v2: N16R8 (16 MB flash) per Spotpear's
  title; v3: ESP32-S3R8 + W25Q256 (32 MB flash) per the schematic
- Display: 1.28" 240x240 TFT LCD (GC9A01 / GC9A01A, SPI); touch v2: CST816 per the ESPHome YAML;
  v3: on the 15-pin touch FPC, IC not named
- Audio: ES8311 + ES7210 + v3: NS4150B; v1 I2S amp and v2 amp not named; mics: ? x v3: 2x
  AOS3729A-T42; duplex full, echo reference board-loopback (v3: the ES8311 output into the
  ES7210 MIC3 through R36/R74 on the schematic, wired in the model for `spotpear-ball-v3`; v1 has an I2S microphone and amplifier, no codec)
- Camera: v3 only: GC0308 (0.3 MP SKU) or OV5640 (5 MP SKU)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [AOS3729A-T42](../../../../crates/chips/src/audio/aos3729a_t42) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [MP2636](../../../../crates/chips/src/power/mp2636) | none |

Other parts: WS2812B (RGB LED, GPIO 48); TF slot (v2/v3; SPI on v3); XC6206 2.8 V / 1.5 V (v3
camera rails)

## Links

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html
- product: https://spotpear.com/index.php/shop/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek/ESP32-S3-1.28inch-AI-legs-Bat-5MP-CAM.html
- schematic (v3): https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32-S3-1.28-CAM/ESP32S3-1.28inch-AI-CAM.pdf
- [Spotpear wiki, v1](https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html)
  (menuconfig 'ESP32-S3-1.28-AI'; display pins DC 10, CS 13, SCLK 14, MOSI 17, RST 18, BL 3)
- [Spotpear wiki, v3](https://spotpear.com/index.php/wiki/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek.html)
  (menuconfig 'Spotpear ESP32-S3-1.28-CAM' / '-CAM-LOW') and its
  [xiaozhi 2.1.0 source](https://drive.google.com/file/d/1WIrLLpS7OxHll7KD5v6kePZM50hAtzlf/view)
  (`main/boards/sp-esp32-s3-1.28-cam{,-low}`)
- [xiaozhi sp-esp32-s3-1.28-box](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box)
  (v2; its [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/config.h)
  matches v2's pinout)
- RealDeco ESPHome: [Ball README](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls/README.md),
  [YAMLs](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls),
  hardware: [v1](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v1_hw.yaml), [v2](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v2_hw.yaml),
  [v3](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-sendspin_hw.yaml), [v3-low](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-low-sendspin_hw.yaml)

## Looks

- inputs: BOOT key (GPIO 0); power key; optional touch (v2/v3)
- battery: v1: none; v2/v3: optional LiPo (-Bat SKUs)

## Known discrepancies

- v1's microphone and amplifier are generic parts (the real ones are not known).
- That the 0.3 MP v3 SKU has no ES7210 is taken from its build (which uses the ES8311 alone) and
  RealDeco's v3-low YAML (no ES7210, no camera); its page says "no voice barge-in". Unverified.
- v3's amplifier is taken as always on (R75 fitted). The schematic also links its CTRL to GPIO 46
  (the camera's HREF) and GPIO 42 (low while the panel is lit), and Spotpear's config names no pin:
  which links are fitted is not known.
- v3's touch FPC, its MP2636 and the GPIO 3 latch are not modelled.

## Wiring

Generated by `scripts/catalog.py` from the `wiring` of [device.toml](device.toml);
`m5emu --wiring <device>` prints it as JSON.

| GPIO | wired to |
| --- | --- |
| 0 | key `boot` |
| 1 | battery / 2.0 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 2 | SPI `spi` MOSI (spotpear-ball-v3, spotpear-ball-v3-low) |
| 3 | lcd (gc9a01) backlight (spotpear-ball-v1); DVP `dvp` D0 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 4 | I2S `mic` WS (spotpear-ball-v1); SPI `spi` SCLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 5 | I2S `mic` BCLK (spotpear-ball-v1); lcd (gc9a01) CS (spotpear-ball-v3, spotpear-ball-v3-low) |
| 6 | I2S `mic` DIN; mic (i2s_mic) data out to the SoC (spotpear-ball-v1); DVP `dvp` D1 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 7 | I2S `amp` DOUT; amp (i2s_amp) data in from the SoC (spotpear-ball-v1); DVP `dvp` D2 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 8 | I2S `i2s` DOUT; codec (es8311) data in from the SoC (spotpear-ball-v3, spotpear-ball-v3-low) |
| 9 | I2S `i2s` BCLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 10 | lcd (gc9a01) D/C (spotpear-ball-v1); I2S `i2s` DIN; adc (es7210) data out to the SoC (spotpear-ball-v3); I2S `i2s` DIN; codec (es8311) data out to the SoC (spotpear-ball-v3-low) |
| 11 | DVP `dvp` D3 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 12 | DVP `dvp` XCLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 13 | lcd (gc9a01) CS (spotpear-ball-v1); SDMMC `sd` DAT3 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 14 | SPI `spi` SCLK (spotpear-ball-v1); I2C `i2c` SCL (spotpear-ball-v3, spotpear-ball-v3-low) |
| 15 | I2S `amp` BCLK (spotpear-ball-v1); I2C `i2c` SDA (spotpear-ball-v3, spotpear-ball-v3-low) |
| 16 | I2S `amp` WS (spotpear-ball-v1); I2S `i2s` MCLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 17 | SPI `spi` MOSI (spotpear-ball-v1); SDMMC `sd` CLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 18 | lcd (gc9a01) reset (spotpear-ball-v1); SDMMC `sd` CMD (spotpear-ball-v3, spotpear-ball-v3-low) |
| 21 | SDMMC `sd` DAT0 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 38 | DVP `dvp` D6 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 39 | DVP `dvp` D5 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 40 | DVP `dvp` D4 (spotpear-ball-v3, spotpear-ball-v3-low) |
| 41 | driven from high (spotpear-ball-v3, spotpear-ball-v3-low) |
| 42 | lcd (gc9a01) backlight (spotpear-ball-v3, spotpear-ball-v3-low) |
| 43 | DVP `dvp` VSYNC (spotpear-ball-v3, spotpear-ball-v3-low) |
| 44 | DVP `dvp` PCLK (spotpear-ball-v3, spotpear-ball-v3-low) |
| 45 | I2S `i2s` WS (spotpear-ball-v3, spotpear-ball-v3-low) |
| 46 | DVP `dvp` HREF (spotpear-ball-v3, spotpear-ball-v3-low) |
| 47 | lcd (gc9a01) D/C (spotpear-ball-v3, spotpear-ball-v3-low) |
| 48 | DVP `dvp` D7 (spotpear-ball-v3, spotpear-ball-v3-low) |

Pins with more than one use, by the class of `scripts/pinshare.py` that explains each (its `CLASSES` say why):

| GPIO | class | uses |
| --- | --- | --- |
| 0 | strap-key | key boot; strap |
| 3 (spotpear-ball-v1) | strap-jtag | `gpio3` (lcd.backlight); strap |
| 3 (spotpear-ball-v3, spotpear-ball-v3-low) | strap-jtag | dvp.d0 of `dvp`; strap |
| 9 (spotpear-ball-v3) | i2s-duplex | i2s.bclk of `i2s` |
| 16 (spotpear-ball-v3) | shared-mclk | i2s.mclk of `i2s` |
| 45 (spotpear-ball-v3) | strap-output, i2s-duplex | i2s.WS of `i2s`; strap |
| 45 (spotpear-ball-v3-low) | strap-output | i2s.WS of `i2s`; strap |
| 46 (spotpear-ball-v3, spotpear-ball-v3-low) | strap-camera | dvp.href of `dvp`; strap |

| Part | Chip | Bus | Address, select | Lines |
| --- | --- | --- | --- | --- |
| lcd (spotpear-ball-v1) | gc9a01 | spi | CS GPIO13 | reset gpio18, active low; backlight GPIO3 |
| lcd (spotpear-ball-v3, spotpear-ball-v3-low) | gc9a01 | spi | CS GPIO5 | backlight gpio42, active low, pulled up |
| mic (spotpear-ball-v1) | i2s_mic | mic |  |  |
| amp (spotpear-ball-v1) | i2s_amp | amp |  |  |
| amp (spotpear-ball-v3, spotpear-ball-v3-low) | ns4150b |  | after codec | enable high |
| codec (spotpear-ball-v3, spotpear-ball-v3-low) | es8311 | i2c | 0x18 |  |
| adc (spotpear-ball-v3) | es7210 | i2c | 0x40 | echo reference: inputs 3 hear codec |
| camera (spotpear-ball-v3) | ov5640 | i2c | 0x3c |  |
| camera (spotpear-ball-v3-low) | gc0308 | i2c | 0x21 |  |
| card (spotpear-ball-v3, spotpear-ball-v3-low) | sdcard | sd |  |  |

Guesses marked in the data:

- the amplifier is always on, through R75
- the microphone's and the amplifier's parts: generic I2S parts

The state the model shows the board in:

- on USB, so the USB sense divider reads high

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden (recorded here); they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: no unit tests.
- E1: 3 guesses marked in the code.
