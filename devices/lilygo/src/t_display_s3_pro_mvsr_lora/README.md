# LILYGO T-Display-S3-Pro MVSR LoRa

ESP32-S3 board with a 2.33" 222x480 IPS LCD (ST7796U, SPI) display; audio: MAX98357A; camera: yes, sensor unnamed.

Research records: `lilygo-t-display-s3-pro-mvsrlora` (fit good). Emulated as `--device
t-display-s3-pro-mvsrlora` ([mod.rs](mod.rs), [device.toml](device.toml)): ST7796U, CST226SE,
SY6970, PCF85063A, LTR-553, MAX98357A, the PDM microphone, microSD, the vibration motor and the
three keys. Proven with LilyGO's factory `Original_Test` (its touch test reacts to touches) and its
xiaozhi V1.6.1 build, and with xiaozhi v2.6.0 (to the WiFi configuration screen).

Known discrepancies: the glass is taken to show the controller's sources mirrored (both the
factory test and xiaozhi draw upright only so); the LR1121 radio, the ICM-20948 and the RT9080
enable are not modelled; the looks are estimated. xiaozhi v2.6.0 never enables its I2S
channels, on the board as here: xiaozhi's PR #1748 moved `i2s_channel_enable` out of
`AudioCodec::Start` into each codec, and the board's own `Tdisplays3promvsrloraAudioCodec`
(`EnableInput`/`EnableOutput` only switch the amplifier and microphone pins) was not given it
([v2.6.0 source](https://github.com/78/xiaozhi-esp32/blob/v2.6.0/main/boards/lilygo/t-display-s3-pro-mvsrlora/tdisplays3promvsrlora_audio_codec.cc)).
LilyGO's own xiaozhi V1.6.1 build plays its prompt on the same model (proof `xiaozhi-lilygo-audio`).

## Summary

- SoC: ESP32-S3, in ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (T-Display-S3-Pro product table) PSRAM
- Display: 2.33" 222x480 IPS LCD (ST7796U, SPI); touch CST226SE (Hynitron)
- Audio: MAX98357A; mics: 1 x MP34DT05-A (MVSRLora V1.1; V1.0 used MSM261S4030H0R I2S); duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [MP34DT05-A](../../../../crates/chips/src/audio/mp34dt05_a) | PDM |
| mic (alt) | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [CST226SE](../../../../crates/chips/src/touch/cst226se) | I2C |
| power | [SY6970](../../../../crates/chips/src/power/sy6970) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [LTR-553ALS](../../../../crates/chips/src/sensor/ltr553) | I2C |

Other parts: microSD slot (SD card (shared SPI))

## Links

- product: https://lilygo.cc/products/t-display-s3-pro-lr1121
- product: https://lilygo.cc/products/t-display-s3-pro
- wiki: https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro-MVSRLora
- wiki: https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro
- schematic: https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro/tree/master/schematic
- firmware: [MVSRLora examples + Original_Test binary](https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro-MVSRLora)
- firmware: [xiaozhi board lilygo/t-display-s3-pro-mvsrlora (also a _NO_BATTERY build option)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-display-s3-pro-mvsrlora)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 3D: [shell STL (H751-01-STL.7z)](https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro-MVSRLora/tree/main/structure)
- inputs: BOOT (GPIO0), GPIO12, GPIO16 buttons; capacitive touch (CST226SE); vibration motor (PWM)
- battery: 2000 mAh (shop listing 'T-Display S3 Pro LR1121')
- ports and extras: LoRa LR1121 (Semtech) in HPD16E module, sub-GHz + 2.4 GHz

## Confidence

medium - Backplate parts from the MVSRLora README; mainboard parts from the T-Display-S3-Pro README. The retail product name ('T-Display S3 Pro LR1121') matching MVSRLora is inferred from its description (LoRa + speaker + mic + RTC + motor). PSRAM octal vs README Arduino setting 'QSPI PSRAM' conflict. Camera presence and speaker rating unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 6 of 7 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
