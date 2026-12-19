# Magiclick 2.5 (神奇按钮)

ESP32-S3 key-shaped AI button with a 128x128 TFT LCD: GC9107 on PCB 2.5A, ST7735 on PCB 2.5A1;
audio: ES8311 + NS4150B.

Emulated as `--device magiclick-2p5` (PCB 2.5A) and `--device magiclick-2p5a1` (PCB 2.5A1)
([mod.rs](mod.rs), [device.toml](device.toml)), firmware in [firmware.toml](firmware.toml): the
panel, the ES8311 with the NS4150B, the two WS2812, the main and side keys, the strap on GPIO 3
the firmware reads to tell the PCBs apart, and the battery's divider on GPIO 7.

## Summary

- SoC: ESP32-S3R8 on board (no module) + Winbond W25Q128JVPIQ flash, 2 cores at 240 MHz; 16 MB
  flash, 8 MB octal PSRAM
- Display: 128x128 TFT LCD (GC9107 (PCB 2.5A) or ST7735 (PCB 2.5A1), SPI)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| display (alt) | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| imu | [LIS2DH12](../../../../crates/chips/src/motion/lis2dh12) | I2C |

Other parts: 2x addressable RGB LED (data GPIO 38, power switch GPIO 39); resistor strap on GPIO 3
(read by ADC: <0.1 V = 2.5A (GC9107), >3.2 V = 2.5A1 (ST7735)). The xiaozhi drivers named for
the panels are gc9a01 (with a custom init, for the GC9107) and st7789 (for the ST7735).

## Links

- product: https://www.elecrow.com/ai-key-button-magiclick-deepseek.html
- wiki: https://github.com/MakerM0/MagiClick-esp32s3
- schematic: https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.5/SCH_2.5A.png
- xiaozhi: [board magiclick/2p5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/2p5),
  [magiclick_2p5_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p5/magiclick_2p5_board.cc),
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p5/config.h)
- [CircuitPython 9.2.8 for hw 2.5](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/firmware/CircuitPython/hw_2.5):
  its [UF2](https://github.com/MakerM0/MagiClick-esp32s3/raw/main/firmware/CircuitPython/hw_2.5/9.x/9.2.8.uf2)
  (sha256 cbd3a75b51174defe07d9f28a03bef1d4c6cbb2bace9b0bfa439c908828b1a12), converted to a
  binary, is written over the TinyUF2 combined image at ota_0 (0x10000)

## Looks

- case: 3D-printed shell, random colour, 90 g ([Elecrow](https://www.elecrow.com/ai-key-button-magiclick-deepseek.html));
  shell models via MakerWorld and Makeronline and [mechanical/pannel](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/mechanical/pannel)
- as the 2.4 (an estimate): the screen under the central mechanical key (main/talk, GPIO 21);
  side keys left (GPIO 0) and right (GPIO 47); reset at the bottom; dimensions not published
- USB-C (charge and flashing), RGB LEDs, speaker, mic, power switch
- battery: 1S Li-ion via connector (capacity not stated)

## Known discrepancies

- The 2.5A's GC9107 glass is taken to start at the first row of its RAM (as xiaozhi's zero
  offsets imply).
- The battery divider is inferred from xiaozhi's level table and the cell stays at 4.1 V; the
  board is taken to be on USB and charging.
- The ML307 and the LIS2DH12 are not modelled; the looks are the 2.4's.
- The display controllers are known from code only; the mic part, the screen's size, the speaker
  and the 2.5A1 schematic are not seen.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden (recorded here); they reached 3 of 5 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
