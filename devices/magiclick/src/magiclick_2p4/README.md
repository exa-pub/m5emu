# Magiclick 2.4 (神奇按钮)

ESP32-S3 key-shaped AI button with a 0.85" 128x128 TFT LCD (NV3023, SPI) in the keycap; audio:
ES8311 + NS4150B.

Emulated as `--device magiclick-2p4` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware in
[firmware.toml](firmware.toml): the NV3023, the ES8311 (the NS4150B unswitched on v2.4), the two
WS2812, the main and side keys, the charger's status on GPIO 48 and the double-reset RC on GPIO 3.

xiaozhi v2.6.0 panics at boot in the board's own `NV3023Display::SetupUI`
([L45](https://github.com/78/xiaozhi-esp32/blob/v2.6.0/main/boards/magiclick/2p4/magiclick_2p4_board.cc#L45)),
which styles `content_`: only the `CONFIG_USE_WECHAT_MESSAGE_STYLE` branch of
`main/display/lcd_display.cc` assigns it, and the board's `config.json` selects no style.

## Summary

- SoC: ESP32-S3R8 on board (no module) + Winbond W25Q128JVPIQ flash, 2 cores at 240 MHz; 16 MB
  flash, 8 MB octal PSRAM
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

Other parts: SK6805-EC15 x2 (addressable RGB LEDs, data GPIO 38, power switch GPIO 39, active
low)

## Links

- product: https://www.elecrow.com/ai-key-button-magiclick-deepseek.html
- wiki, CircuitPython and Arduino firmware and apps: https://github.com/MakerM0/MagiClick-esp32s3
- schematic: https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.4/2.4A/SCH.pdf
- datasheets and [BOM](https://github.com/MakerM0/MagiClick-esp32s3/blob/main/hardware/2.4/2.4A/BOM.xlsx): https://github.com/MakerM0/MagiClick-esp32s3/tree/main/hardware/2.4/2.4A
- xiaozhi: [board magiclick/2p4](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/magiclick/2p4),
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/magiclick/2p4/config.h),
  [README_zh.md](https://github.com/78/xiaozhi-esp32/blob/main/README_zh.md)
- [CircuitPython 9.2.8 UF2](https://github.com/MakerM0/MagiClick-esp32s3/raw/main/firmware/CircuitPython/hw_2.4/9.x/9.2.8.uf2)
  (sha256 ef7189542ca386b2f6cd2c0bde9268cfdc3725c86ff9847a0a5aed1e4e7431f1): converted to a
  binary, it is written over the TinyUF2 combined image at ota_0 (0x10000)

## Looks

- case: 3D-printed shell, random colour, 90 g ([Elecrow](https://www.elecrow.com/ai-key-button-magiclick-deepseek.html));
  shell models via MakerWorld and Makeronline and [mechanical/pannel](https://github.com/MakerM0/MagiClick-esp32s3/tree/main/mechanical/pannel)
- top: the screen under the central hot-swap mechanical key (main/talk, GPIO 21); side keys left
  (GPIO 0) and right (GPIO 47); reset at the bottom; dimensions not published
- USB-C (charge and flashing), RGB LEDs, speaker, mic, power switch, 4-pin I2C expansion
- battery: 1S Li-ion 602025 with protection board

## Known discrepancies

- The RC is held discharged (a reset never counts as a double reset).
- The board is taken to be on USB and charging (GPIO 48 high); the battery ADC is not modelled.
- The NV3023 is a stub; the glass's row direction and colour order are inferred from xiaozhi's
  settings.
- The shell's colour and size are estimated from a photo.
- The speaker's rating and the panel's size are not stated in the BOM; PCBs 2.4 and 2.4A differ
  in the amplifier's control.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 1 of 3 modelled parts, not es8311, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
