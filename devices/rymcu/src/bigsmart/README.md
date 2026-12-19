# RYMCU BigSmart

Open-hardware ESP32-S3 AI desktop box with a 2.8" 320x240 touch TFT LCD (ST7789, SPI) and a
GC0308 camera; audio: ES8311 + ES7210 + NS4150B. Its pinout follows the
[LCKFB SZPI ESP32-S3](../../../lckfb/src/szpi_esp32_s3) (立创实战派).

Emulated as `--device rymcu-bigsmart` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(selected through the PCA9557's P0), the GT911, the ES8311 with the NS4150B on the expander's P1,
the ES7210, the GC0308 (powered through P2), the QMI8658, BOOT, the user key and the microSD card
on the SD host (one data line, CLK 47, CMD 48, DAT0 21 from the schematic). Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.8" 320x240 TFT LCD (ST7789, SPI); touch GT911 (I2C 0x5D)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog; duplex full, echo reference board-loopback
  (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Camera: GC0308

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| power | [TP4057](../../../../crates/chips/src/power/tp4057) | none |
| ioexp | [PCA9557](../../../../crates/chips/src/io_expander/pca9557) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: WS2812B (RGB LED on GPIO 43, shared with UART0 TX)

## Links

- product: https://github.com/rymcu/BigSmart-Open
- schematic: https://github.com/rymcu/BigSmart-Open/blob/main/hardware/mainboard/rymcu-bigsmart-mainboard-v4.0.pdf
- schematic: https://github.com/rymcu/BigSmart-Open/blob/main/hardware/mics-keys/rymcu-bigsmart-mics-keys-v4.0.pdf
- pinout: https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/hardware.md
- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/rymcu/bigsmart),
  [BigSmart-Open firmware](https://github.com/rymcu/BigSmart-Open/tree/main/firmware),
  [product brief](https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/product-brief.md)

## Looks

- case: open parametric enclosure, body 106.0 x 86.0 x 33.2 mm, optional 15 degree desktop cradle
  ([v6_parametric](https://github.com/rymcu/BigSmart-Open/tree/main/enclosure/v6_parametric),
  [renders](https://github.com/rymcu/BigSmart-Open/blob/main/enclosure/v6_parametric/out/renders/01_front_rear_left_views.png));
  STEP of case parts, assembly and boards in [enclosure/](https://github.com/rymcu/BigSmart-Open/tree/main/enclosure)
- front: the touch LCD, bezel 6.92 mm on the right and 2.43 mm on the left (upright); keys, dual
  mics and the RGB LED (behind a 0.6 mm light wall)
- left side: USB-C, microSD slot, charge LED D1 ([user manual](https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/user-manual.md));
  back: the camera (7.6 mm hole), 3525 speaker window 18.0 x 26.8 mm; inside: 104050 battery
- inputs: BOOT (GPIO 0); user key (GPIO 10); power key through an STC8G1K08A MCU (hold ~3 s)
- battery: 3.7 V Li-ion (PH2.0); ADC GPIO 11 through a 10k/10k divider; charging state GPIO 3
  (low = charging)

## Known discrepancies

- Not modelled: the WS2812B on GPIO 43 (shared with U0TXD), the charger status, the battery ADC
  and the power key's STC8G1K08A.
- The QMI8658's address (0x6A) is taken from the SZPI board.
- The glass's mounting is what xiaozhi's swap and mirror imply.
- Places along the enclosure's edges are estimates.
- Unknown: the mic part (on the mics-keys board) and the speaker's rating.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 4 with a golden (recorded here); they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
