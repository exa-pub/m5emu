# Magiclick 2.5 (神奇按钮)

ESP32-S3 board with a 128x128 TFT LCD (GC9107 (PCB 2.5A) or ST7735 (PCB 2.5A1), SPI) display; audio: ES8311 + NS4150B.

Research records: `magiclick-2p5` (fit good). Emulated as `--device magiclick-2p5` (PCB 2.5A, GC9107) and `--device magiclick-2p5a1`
(PCB 2.5A1, ST7735) ([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the ES8311 with
the NS4150B, the two WS2812, the main and side keys, the strap on GPIO 3 the firmware reads to
tell the PCBs apart, and the battery's divider on GPIO 7. Proven with xiaozhi v2.6.0
(`magiclick-2p5`): on both PCBs it picks the right panel and boots to the Wi-Fi configuration
screen; the right key raises the volume.

Known discrepancies: the 2.5A's GC9107 glass is taken to start at the first row of its RAM (as
xiaozhi's zero offsets imply); the battery divider is inferred from xiaozhi's level table and the
cell stays at 4.1 V; the board is taken to be on USB and charging; the ML307 and the LIS2DH12
are not modelled; the looks are the 2.4's.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 chip on board (no module) + Winbond W25Q128JVPIQ flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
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

Other parts: 2x addressable RGB LED (data GPIO38, power switch GPIO39); W25Q128JVPIQ (16 MB SPI flash); resistor strap on GPIO3 (PCB revision detect by ADC: <0.1 V = 2.5A (GC9107), >3.2 V = 2.5A1 (ST7735))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.elecrow.com/ai-key-button-magiclick-deepseek.html
- wiki: https://github.com/MakerM0/MagiClick-esp32s3
- schematic: https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.5/SCH_2.5A.png
- firmware: [xiaozhi board magiclick/2p5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/2p5)
- firmware: [MagiClick CircuitPython 9.2.8 for hw 2.5](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/firmware/CircuitPython/hw_2.5)
- sources: [xiaozhi-esp32: 2p5/magiclick_2p5_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p5/magiclick_2p5_board.cc), [xiaozhi-esp32: 2p5/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p5/config.h)
- firmware: [MagiClick CircuitPython 9.2.8 hw 2.5](https://github.com/MakerM0/MagiClick-esp32s3/raw/main/firmware/CircuitPython/hw_2.5/9.x/9.2.8.uf2) (factory; converted from the UF2 (UF2 sha256 cbd3a75b51174defe07d9f28a03bef1d4c6cbb2bace9b0bfa439c908828b1a12); write over the TinyUF2 combined image at ota_0 0x10000)

## Looks

- case: 3D-printed shell, random colour, 90 g ([Elecrow](https://www.elecrow.com/ai-key-button-magiclick-deepseek.html)); shell models via MakerWorld/Makeronline links and [mechanical/pannel](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/mechanical/pannel)
- top: 0.85" 128x128 screen under the central hot-swap mechanical key (main/talk); auxiliary buttons on the left and right sides; reset button at the bottom (layout as hw 2.4, estimate)
- USB-C (charge and flashing), RGB LEDs, speaker, mic, power switch; dimensions not published
- inputs: main mechanical key GPIO21 (push-to-talk); left button GPIO0; right button GPIO47; LIS2DH12 accelerometer (I2C)
- battery: 1S Li-ion via connector (capacity not stated)

## Confidence

medium - 2.5A schematic (2025-02-12) confirms ESP32-S3R8, W25Q128JVPIQ, ES8311 (0x30 8-bit), NS4150B, TP4054, LIS2DH12, FPC for 4G; display controllers from code only; mic part, screen size, speaker and 2.5A1 schematic not seen. Census display hints GC9A01/ST7789 are the driver names: the real panels are GC9107 (via the gc9a01 driver with custom init) and ST7735 (via the st7789 driver).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 5 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
