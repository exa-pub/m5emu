# RYMCU BigSmart

ESP32-S3 board with a 2.8" 320x240 TFT LCD (ST7789, SPI) display; audio: ES8311 + ES7210 + NS4150B; camera: GC0308.

Research records: `rymcu-bigsmart` (fit ideal). Emulated as `--device rymcu-bigsmart` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789 (selected through the PCA9557's P0), the GT911, the ES8311 with the NS4150B on the
expander's P1, the ES7210, the GC0308 (powered through P2), the QMI8658, BOOT and the user key.
Proven with xiaozhi v2.6.0 (`rymcu-bigsmart`): it boots to the Wi-Fi configuration screen and
plays its prompt, the camera answers and streams frames, BOOT starts the audio test. RYMCU's own
build V2.3.28 mounts the microSD card through the SD host (one data line, CLK 47, CMD 48, DAT0 21
from the schematic), makes its folders there and opens its network settings.

Known discrepancies: the WS2812B on GPIO 43 (shared with U0TXD), the charger
status, the battery ADC and the power key's STC8G1K08A are not modelled; the QMI8658's address
(0x6A) is taken from the SZPI board; the glass's mounting is what xiaozhi's swap and mirror
imply; places along the enclosure's edges are estimates.

Related: Pinout follows the LCKFB SZPI ESP32-S3 layout (group 5).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (N16R8) PSRAM
- Display: 2.8" 320x240 TFT LCD (ST7789, SPI); touch GT911 (I2C 0x5D)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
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

Other parts: WS2812B (RGB LED GPIO43 (shared with UART0 TX))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/rymcu/BigSmart-Open
- schematic: https://github.com/rymcu/BigSmart-Open/blob/main/hardware/mainboard/rymcu-bigsmart-mainboard-v4.0.pdf
- schematic: https://github.com/rymcu/BigSmart-Open/blob/main/hardware/mics-keys/rymcu-bigsmart-mics-keys-v4.0.pdf
- pinout: https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/hardware.md
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/rymcu/bigsmart)
- firmware: [BigSmart-Open firmware](https://github.com/rymcu/BigSmart-Open/tree/main/firmware)
- sources: [BigSmart-Open: en/product-brief.md](https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/product-brief.md)

## Looks

- case: open parametric enclosure, body 106.0 x 86.0 x 33.2 mm, optional 15 degree desktop cradle ([v6_parametric](https://github.com/rymcu/BigSmart-Open/tree/main/enclosure/v6_parametric), [renders](https://github.com/rymcu/BigSmart-Open/blob/main/enclosure/v6_parametric/out/renders/01_front_rear_left_views.png))
- mechanical: STEP of case parts, assembly, mainboard V6.0 and mic/key board ([enclosure/](https://github.com/rymcu/BigSmart-Open/tree/main/enclosure), [refs](https://github.com/rymcu/BigSmart-Open/tree/main/enclosure/v6_parametric/refs)); Fusion 360 box.f3d/top.f3d
- front: 2.8" 320x240 touch LCD, bezel 6.92 mm on the right and 2.43 mm on the left (upright); keys, dual mics and RGB LED (behind a 0.6 mm light wall) on the front
- left side: USB-C, microSD slot, charge LED D1 ([user manual](https://github.com/rymcu/BigSmart-Open/blob/main/docs/en/user-manual.md)); back: GC0308 camera (7.6 mm hole), 3525 speaker window 18.0 x 26.8 mm; inside: 104050 battery
- inputs: BOOT GPIO0; custom button GPIO10; power key via STC8G1K08A MCU (hold ~3 s); GT911 touch; QMI8658 6-axis IMU
- battery: 3.7 V Li-ion (PH2.0); ADC GPIO11 via 10k/10k divider; charging state GPIO3 (low = charging)

## Confidence

high - Open schematic (mainboard V4.0) and vendor hardware doc match the code. Mic part (on the mics-keys board, not read), speaker rating and price unknown. Pinout is the same as the LCKFB SZPI (立创实战派) ESP32-S3 layout.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 4 with a golden recorded from the emulator; they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
