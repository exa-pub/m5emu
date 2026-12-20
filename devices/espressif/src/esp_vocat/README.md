# Espressif ESP-VoCat

ESP32-S3 desktop companion (also called EchoEar) with a 1.85" 360x360 IPS LCD (ST77916, QSPI),
CST816T touch and copper-foil head touch pads; audio: ES8311 + ES7210 + NS4150B. V1.2 moved
some pins of V1.0 (see [mod.rs](mod.rs)).

Emulated as `--device esp-vocat` (V1.2) and `--device esp-vocat-v1.0` ([mod.rs](mod.rs),
[device.toml](device.toml)): the ST77916, the CST816T, the ES8311 with the NS4150B, the ES7210,
the BMI270, the BQ27220, the BOOT key and the green LED. On V1.2 the codecs answer only while
GPIO 48 supplies them, which is how xiaozhi tells the revisions apart. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16VA (user guide; the V1.2 schematic symbol reads
  N32R16V), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 1.85" 360x360 IPS LCD (ST77916, QSPI); touch CST816T
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x LMA3729T381-OY3S; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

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

Other parts: SAM8108 power switch, microSD slot (SPI)

## Links

- product: https://oshwhub.com/esp-college/echoear
- user guide: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp-vocat/user_guide_v1.2.html
- schematic: https://dl.espressif.com/AE/esp-dev-kits/ESP-VoCat_SCH_V1_2.pdf
- display: https://dl.espressif.com/AE/esp-dev-kits/UE018HV-RB39-A002A%20%20V1.0%20SPEC.pdf
- microphone: https://lcsc.com/product-detail/MEMS-Microphones_LinkMems-LMA3729T381-OY3S_C7587897.html
- source: [esp-brookesia speaker product (factory firmware)](https://github.com/espressif/esp-brookesia/tree/release/v0.6/products/speaker),
  [esp-brookesia boards](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif),
  [ESP Board Manager](https://github.com/espressif/esp-board-manager/tree/main/esp_boards),
  [xiaozhi board espressif/esp-vocat](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-vocat)

## Looks

- inputs: touch screen (CST816T, INT GPIO 10); head touch on the ESP32-S3's touch pads (one pad
  on V1.0, two as a slider on V1.2); keys BOOT, RST, POWER
- battery: 3.7 V Li-ion (capacity not stated)

## Known discrepancies

- The ES7210 is taken to share the ES8311's switched supply on V1.2.
- The BMI270's address is the driver's default.
- The head touch pads, the microSD slot and the SAM8108 power switch are not modelled.
- The shell's size and the places are estimates.
- The battery's capacity and the speaker's impedance are unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 4 with console checks, 4 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
