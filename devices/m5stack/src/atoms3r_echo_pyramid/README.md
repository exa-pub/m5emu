# M5Stack AtomS3R + Echo Pyramid

Emulated as `atoms3r-echo-pyramid`: the AtomS3R (ST7735S panel, LP5562, BMI270, screen key) and
the Pyramid's ES8311 into the AW87559, the ES7210, the Si5351 and the STM32 co-processor (its
register protocol: four touch pads as keys, the 28 RGB LEDs shown on the page). Parts on pins and
wiring: [mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 0.85" 128x128 IPS LCD (ST7735S (current V1B) or GC9107 (earlier units), SPI)
- Audio: ES8311 + ES7210 + AW87559 (wattage unknown; speaker 5 W at 3 ohm); mics: 1 x
  LMA3729T381-OY3S; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's
  output, per the schematic; wired in the model). The schematic has AMIC1 and AMIC2 nets; the
  mic count of 1 comes from M5Stack's ESPHome YAML, which says only MIC1 (acoustic) and MIC3
  (reference) are populated.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [AW87559](../../../../crates/chips/src/audio/aw87559) | I2C + analog |
| mic | [LMA3729T381-OY3S](../../../../crates/chips/src/audio/lma3729t381_oy3s) | analog |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| display (alt) | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| ioexp | [STM32G030 (co-processor)](../../../../crates/chips/src/io_expander/stm32g030) | I2C |
| touch | [PT2042AD4](../../../../crates/chips/src/touch/pt2042ad4) (maker unknown) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: Si5351A-B-GTR (clock generator at 0x60, audio MCLK); WS2812C-2020 RGB LED bars (28
LEDs, 2 channels); CH213K (power-path part U7, function not verified); LP5562 (AtomS3R RGB and
backlight driver). M5Stack's ESPHome YAML also declares a PI4IOE5V6408 at 0x43 ("Echo Base GPIO
expander"), which is not on the Pyramid's schematic, likely copied over.

## Links

- product: https://docs.m5stack.com/en/atom/Echo_Pyramid
- product: https://docs.m5stack.com/en/core/AtomS3R
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/sche_ECHOPyramid.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/680/Sch_M5_AtomS3R_V1B_v0.4.1.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/DS_AW87559_EN_V1.4.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1214/Si5351-B.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/ES7210.PDF
- firmware: [xiaozhi m5stack/atoms3r-echo-pyramid](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atoms3r-echo-pyramid)
- firmware: [M5Stack ESPHome voice satellite (official)](https://github.com/m5stack/esphome-yaml/blob/main/examples/voice-assistant/atoms3r-voice-pyramid-satellite.factory.yaml)
- firmware: [M5Stack ESPHome base package](https://github.com/m5stack/esphome-yaml/blob/main/common/atoms3r-voice-pyramid-satellite.yaml)
- firmware: [M5Echo-Pyramid Arduino library](https://github.com/m5stack/M5Echo-Pyramid)
- sources: [shop.m5stack.com](https://shop.m5stack.com/products/echo-pyramid-smart-speaker-base-without-m5atom),
  [lcsc.com](https://lcsc.com/product-detail/MEMS-Microphones_LinkMems-LMA3729T381-OY3S_C7587897.html)

## Looks

- Echo Pyramid 83.6 x 83.6 x 56.7 mm, 100.7 g, one HY2.0-4P port; the AtomS3R (24.0 x 24.0 x
  12.9 mm) sits on top ([docs](https://docs.m5stack.com/en/atom/Echo_Pyramid))
- 3D model: [AtomS3R STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126_AtomS3R/Structures)
  (none published for the pyramid)
- inputs: two PT2042AD4 behind the STM32G030F6P6 at 0x1A: 4 capacitive touch points, a slider zone
  on each side; the AtomS3R's screen button (G41), BMI270 and IR transmitter

## Known discrepancies

- Where the LED strings and touch pads sit on the pyramid is an estimate (no drawing is
  published), and the LEDs are shown in register order.
- The Si5351's clock does not drive the codecs.
- The PT2042AD4 touch chips are behind the STM32 and not modelled themselves.
- The BT Audio demo is for an ESP32 Atom and is not run here; on an ESP32 Atom it would need the
  classic Bluetooth controller, which is not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden (recorded here); they reached 8 of 9 modelled parts, not gc9107 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
