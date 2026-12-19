# CyberAI Vocat (赛博喵伴)

ESP32-S3 board with a 360x360 TFT LCD (ST77916, QSPI) display; audio: ES8311 + ES7210. 2 variants below.

Research records: `cyberai-cyber-vocat--v2-0`, `cyberai-cyber-vocat--v2-1` (fit good). Emulated as `--device cyber-vocat-v2.0` and `--device cyber-vocat-v2.1`
([mod.rs](mod.rs), [device.toml](device.toml)): the ST77916, the CST816S, the ES8311 and ES7210,
the BQ27220, the accelerometer (QMI8658 on v2.0; on v2.1 the QMA6100P, a new stub), the head
touch, the power key and latch, the speaking LED. Proven with xiaozhi v2.6.0's two builds: Wi-Fi
setup screen, and BOOT (v2.0) or a tap (v2.1) starts the audio test.

Known discrepancies: the QMI8658's address is the second the driver tries (0x6B); the amplifier
is unnamed and taken as switched by the PA line; the power latch is shown but does not cut the
supply; the microSD slot and the ML307 footprint are not modelled; the shell's size and the
places are estimates.

## Common to all variants

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown. README: ESP32-S3, 16 MB flash (partitions/v2/16m.csv), 'supports PSRAM' (size not stated); config.json keeps xiaozhi's octal PSRAM default.
- Display: 360x360 TFT LCD (ST77916, QSPI); touch CST816S (Hynitron), I2C 0x15, INT GPIO11, reset shared with LCD
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)

## Variants

### V2.0

- no difference recorded in the research

### V2.1

- no difference recorded in the research

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |  |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |  |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C | V2.0 |
| imu | [QMA6100P](../../../../crates/chips/src/motion/qma6100p) | I2C | V2.1 |

Other parts: fuel gauge (BQ27220-compatible register map) (battery SoC/voltage/current at I2C 0x55); microSD slot (SDMMC 1-bit pins defined (CLK48, CMD45, D0 see config.h); not used by the board code); head touch sensor (digital touch output (active high) read as a GPIO); speaking LED (indicator, active low); USB UVC camera (optional) (external camera over native USB host via esp_video, CONFIG_ESP_VIDEO_ENABLE_USB_UVC_VIDEO_DEVICE); CH340 (USB-UART bridge with auto-download on GPIO0)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/blob/main/main/boards/cyberai/cyber-vocat-v2.0/README.md
- product: https://github.com/78/xiaozhi-esp32/blob/main/main/boards/cyberai/cyber-vocat-v2.1/README.md
- firmware: xiaozhi boards [cyber-vocat-v2.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/cyberai/cyber-vocat-v2.0), [cyber-vocat-v2.1](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/cyberai/cyber-vocat-v2.1)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2348)

## Looks (from the research only)

- V2.0: inputs: BOOT button (GPIO0, SW1 on the power board) toggles chat; power key PG1 GPIO16 (active low); touch screen; head touch (GPIO8)
- V2.0: battery: LiPo; charge and discharge status from the fuel gauge
- V2.1: inputs: power key PG1 GPIO40 (active high); touch screen toggles chat (no BOOT button); head touch (GPIO20)
- V2.1: battery: LiPo; charge and discharge status from the fuel gauge

## Confidence

V2.0: low - Board code plus the contributor's README/PR (ES8311 + ES7210, ST77916 360x360 QSPI, CST816S, IMU, 16 MB flash). No product page, listing or schematic. PSRAM size, display size, mic count/part, amp, speaker, charger and fuel-gauge part unverified. v2.0 vs v2.1: v2.0 has QMI8658A IMU, a BOOT button, power key GPIO16 active-low / hold GPIO7, I2S on MCLK42/WS39/BCLK40/DIN38/DOUT41, LCD CLK14/D0 13/D2 12/RST21/TE17, SD D0 GPIO47, ML307 on 5/6 (EN15), head touch GPIO8, LED GPIO18, and optional USB UVC camera support (EspVideo, off by default).; V2.1: low - Board code plus the contributor's README/PR (ES8311 + ES7210, ST77916 360x360 QSPI, CST816S, IMU, 16 MB flash). No product page, listing or schematic. PSRAM size, display size, mic count/part, amp, speaker, charger and fuel-gauge part unverified. v2.1 vs v2.0: QMA6100P accelerometer replaces QMI8658A; no BOOT button (GPIO0 goes to the CH340 auto-download circuit); power key GPIO40 active-high, hold GPIO38 with a 200 ms power-off pulse; I2S moved to MCLK5/WS7/BCLK15/DIN16/DOUT6; LCD CLK21/D0 14/D2 13/RST47/TE12; SD D0 GPIO39; ML307 on 18/8 (EN17); head touch GPIO20; LED GPIO19; no UVC camera code.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 7 of 7 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
