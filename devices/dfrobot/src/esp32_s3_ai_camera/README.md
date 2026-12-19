# DFRobot ESP32-S3 AI Camera Module

ESP32-S3 board without a display; audio: MAX98357; camera: OV3660 (xiaozhi, wiki pin table, Mouser) / GC2145 (wiki spec table, DFRobot product page).

Research records: `dfrobot-df-s3-ai-cam` (fit partial). Emulated as `--device dfrobot-esp32-s3-ai-camera` ([mod.rs](mod.rs),
[device.toml](device.toml)): the OV3660 on the DVP port with its SCCB, the MAX98357, the PDM
microphone, the LED and BOOT. Proven with xiaozhi v2.6.0 (no display: the console shows the Wi-Fi
setup, and BOOT starting the audio test).

Known discrepancies: the sensor is taken to be the OV3660 the image is built for (DFRobot also
names a GC2145, which the image would not detect); the LTR-308 light sensor and the IR LEDs are
not modelled.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (wiki pin table), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: MAX98357; mics: 1 x PDM; duplex half, echo reference none
- Camera: OV3660 (xiaozhi, wiki pin table, Mouser) / GC2145 (wiki spec table, DFRobot product page)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| camera | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP |
| camera (alt) | [GC2145](../../../../crates/chips/src/camera/gc2145) | DVP |
| power | [HM6245](../../../../crates/chips/src/power/hm6245) | none |
| sensor | [LTR-308ALS](../../../../crates/chips/src/sensor/ltr_308als) | I2C |

Other parts: LTR-308 (ambient light sensor); IR LEDs (GPIO47) (night-vision illumination); SD card slot (SD card)

## Links

- product: https://www.dfrobot.com/product-2899.html
- wiki: https://wiki.dfrobot.com/SKU_DFR1154_ESP32_S3_AI_CAM
- wiki: https://wiki.dfrobot.com.cn/SKU_DFR1154_ESP32_S3_AI_CAM
- schematic: https://dfimg.dfrobot.com/wiki/21147/DFR1154_esp32-s3-ai-camera-module_schematics_v1.zip
- firmware: [DFRobot wiki examples (Arduino)](https://wiki.dfrobot.com/SKU_DFR1154_ESP32_S3_AI_CAM)
- firmware: [xiaozhi board dfrobot/df-s3-ai-cam](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/dfrobot/df-s3-ai-cam)
- sources: [mouser.in](https://www.mouser.in/en/new/dfrobot/dfrobot-dfr1154-camera-module/)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT button (GPIO0); RST button

## Confidence

medium - Camera sensor conflicts between DFRobot's own spec table (GC2145) and pin table/xiaozhi (OV3660). Mic part, PSRAM type beyond 'S3R8', HM6245 function unverified. Price from a search summary, not the page itself.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
