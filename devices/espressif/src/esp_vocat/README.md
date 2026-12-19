# Espressif ESP-VoCat

ESP32-S3 board with a 1.85" 360x360 IPS LCD (ST77916, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `espressif-esp-vocat` (fit ideal). Emulated as `--device esp-vocat` (V1.2) and `--device esp-vocat-v1.0`
([mod.rs](mod.rs), [device.toml](device.toml)): the ST77916, the CST816T, the ES8311 with the
NS4150B, the ES7210, the BMI270, the BQ27220, the BOOT key and the green LED; on V1.2 the codecs
answer only while GPIO 48 supplies them, which is how xiaozhi tells the revisions apart. Proven
with Espressif's Brookesia chatbot for each board (its provisioning QR code) and with xiaozhi
v2.6.0 (it detects the revision, boots to Wi-Fi setup, and BOOT starts the audio test).

Known discrepancies: the ES7210 is taken to share the ES8311's switched supply on V1.2; the
BMI270's address is the driver's default; the head touch pads, the microSD slot and the SAM8108
power switch are not modelled; the shell's size and the places are estimates.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16VA (user guide; V1.2 schematic symbol reads N32R16V), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 1.85" 360x360 IPS LCD (ST77916, QSPI); touch CST816T
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x LMA3729T381-OY3S; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [LMA3729T381-OY3S](../../../../crates/chips/src/audio/lma3729t381_oy3s) | analog |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [TP4057](../../../../crates/chips/src/power/tp4057) | none |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: SAM8108 (power on/off); microSD slot (storage (SPI))

## Links

- product: https://oshwhub.com/esp-college/echoear
- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp-vocat/user_guide_v1.2.html
- schematic: https://dl.espressif.com/AE/esp-dev-kits/ESP-VoCat_SCH_V1_2.pdf
- datasheet: https://dl.espressif.com/AE/esp-dev-kits/UE018HV-RB39-A002A%20%20V1.0%20SPEC.pdf
- firmware: [esp-brookesia speaker product (factory firmware)](https://github.com/espressif/esp-brookesia/tree/release/v0.6/products/speaker)
- firmware: [xiaozhi board espressif/esp-vocat](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-vocat)
- firmware: [esp-brookesia boards esp_vocat_board_v1_0 / v1_2](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif)
- firmware: [ESP Board Manager esp_vocat_1_0 / 1_2](https://github.com/espressif/esp-board-manager/tree/main/esp_boards)
- sources: [esp-dev-kits: esp-vocat/user_guide_v1.2.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp-vocat/user_guide_v1.2.rst), [lcsc.com](https://lcsc.com/product-detail/MEMS-Microphones_LinkMems-LMA3729T381-OY3S_C7587897.html)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: touch: CST816T (Hynitron) - screen touch, INT GPIO10; touch: ESP32-S3 touch pads (Espressif) - copper-foil head touch: 1 pad on v1.0, 2 pads (slide) on v1.2; button: BOOT, RST, POWER; imu: BMI270 (Bosch Sensortec)
- battery: 3.7 V Li-ion (capacity not stated)

## Confidence

high - All key parts from official v1.2 guide and schematic (ES8311+ES7210+NS4150B, 2x LinkMems mics, ST77916/CST816T, BQ27220, TP4057). Module discrepancy: guide N16R16VA (16 MB flash) vs schematic symbol N32R16V. v1.0 -> v1.2: UART1, I2S_DI, PA_CTRL and LCD_RST pins moved, touch pads 1 -> 2. Battery capacity and speaker impedance unknown. ESP-VoCat = EchoEar.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 4 with console checks, 4 with a golden recorded from the emulator; they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
