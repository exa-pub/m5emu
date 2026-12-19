# Magiclick 2.4 (神奇按钮)

ESP32-S3 board with a 0.85" 128x128 TFT LCD (NV3023, SPI) display; audio: ES8311 + NS4150B.

Research records: `magiclick-2p4` (fit ideal). Emulated as `--device magiclick-2p4` ([mod.rs](mod.rs), [device.toml](device.toml)): the NV3023
in the keycap, the ES8311 (the NS4150B unswitched on v2.4), the two WS2812, the main and side
keys, the charger's status on GPIO 48 and the double-reset RC on GPIO 3. Proven with the vendor's
TinyUF2 image (`circuitpython-hw2.4-combined.bin`): it boots its factory loader, finds no app in
ota_0, draws its UF2 screen on the NV3023, lights the LEDs and enumerates as "MakerM0 MagiClick
S3" (CDC and mass storage) on the USB host; with CircuitPython 9.2.8 written to ota_0 and
otadata pointing at it, the bootloader starts CircuitPython. xiaozhi v2.6.0 (`magiclick-2p4`)
panics at boot in the board's own `NV3023Display::SetupUI`, which styles `content_`, an object
the default (non-WeChat) layout of v2.6.0 never creates: a firmware bug, not a model gap
([magiclick_2p4_board.cc L45](https://github.com/78/xiaozhi-esp32/blob/v2.6.0/main/boards/magiclick/2p4/magiclick_2p4_board.cc#L45);
`content_` is assigned only in the `CONFIG_USE_WECHAT_MESSAGE_STYLE` branch of
`main/display/lcd_display.cc`, and the board's `config.json` selects no style, so Kconfig's
default `USE_DEFAULT_MESSAGE_STYLE` applies). The emulator's panic agrees: LoadProhibited with
the object pointer (a2) 0 and EXCVADDR 0x28.

Known discrepancies: the RC is held discharged (a reset never counts as a double reset); the
board is taken to be on USB and charging (GPIO 48 high); the NV3023 is a stub and the glass's
row direction and colour order are inferred from xiaozhi's settings; the battery ADC is not
modelled; the shell's colour and size are estimated from a photo.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 chip on board (no module) + Winbond W25Q128JVPIQ flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 0.85" 128x128 TFT LCD (NV3023, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog |
| display | [NV3023](../../../../crates/chips/src/display/nv3023) | SPI |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none |
| imu | [LIS2DH12](../../../../crates/chips/src/motion/lis2dh12) | I2C |

Other parts: SK6805-EC15 x2 (addressable RGB LEDs, data GPIO38, power switch GPIO39 (active low)); W25Q128JVPIQ (16 MB SPI flash)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.elecrow.com/ai-key-button-magiclick-deepseek.html
- wiki: https://github.com/MakerM0/MagiClick-esp32s3
- schematic: https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.4/2.4A/SCH.pdf
- datasheet: https://github.com/MakerM0/MagiClick-esp32s3/tree/main/hardware/2.4/2.4A
- firmware: [xiaozhi board magiclick/2p4](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/2p4)
- firmware: [MagiClick S3 CircuitPython/Arduino firmware and apps](https://github.com/MakerM0/MagiClick-esp32s3)
- sources: [MagiClick-esp32s3: 2.4A/BOM.xlsx](https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.4/2.4A/BOM.xlsx), [xiaozhi-esp32: 2p4/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p4/config.h), [xiaozhi-esp32: README_zh.md](https://github.com/78/xiaozhi-esp32/blob/main/README_zh.md)
- firmware: [MagiClick CircuitPython 9.2.8 hw 2.4](https://github.com/MakerM0/MagiClick-esp32s3/raw/main/firmware/CircuitPython/hw_2.4/9.x/9.2.8.uf2) (factory; converted from the UF2 (UF2 sha256 ef7189542ca386b2f6cd2c0bde9268cfdc3725c86ff9847a0a5aed1e4e7431f1); write over the TinyUF2 combined image at ota_0 0x10000)

## Looks

- case: 3D-printed shell, random colour, 90 g ([Elecrow](https://www.elecrow.com/ai-key-button-magiclick-deepseek.html)); shell models via MakerWorld/Makeronline links and [mechanical/pannel](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/mechanical/pannel)
- top: 0.85" 128x128 screen under the central hot-swap mechanical key (main/talk); auxiliary buttons on the left and right sides; reset button at the bottom
- USB-C (charge and flashing), RGB LEDs, speaker, mic, power switch, 4-pin I2C expansion; dimensions not published
- inputs: main mechanical key switch GPIO21 (push-to-talk); left side button GPIO0; right side button GPIO47; LIS2DH12 accelerometer (I2C, addr 0x19)
- battery: 1S Li-ion 602025 with protection board

## Confidence

high - Vendor BOM (2.4A) confirms ESP32-S3R8, W25Q128, ES8311, NS4150B, ZTS6216, TP4054, LIS2DH12; vendor README gives 0.85in 128x128 NV3023, 16 MB/8 MB. Speaker spec and panel size per BOM not stated; PCB 2.4 vs 2.4A differ in PA control.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 1 of 3 modelled parts, not es8311, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
