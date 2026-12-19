# M5Stack ATOM Echo

`atom-echo`, an ESP32 device without a display; audio: NS4168 and a PDM microphone.

- Product page: <https://docs.m5stack.com/en/atom/atomecho>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from ESPHome's configuration and the product page)

Emulated: the ESPHome voice assistant boots, runs its wake-word engine on the PDM microphone,
drives the LED and takes the key. Guess: the NS4168 plays whenever it is clocked (its CTRL is not
on a pin).

## Summary

- SoC: ESP32, in ESP32-PICO-D4, 2 cores at 240 MHz; 4 MB flash, no PSRAM
- Display: none
- Audio: NS4168; mics: 1 x SPM1423HM4H-B; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423) | PDM |

Other parts: SK6812 (1 RGB status LED (G27))

## Links

- product: https://docs.m5stack.com/en/atom/atomecho
- schematic: https://static-cdn.m5stack.com/resource/docs/products/atom/atomecho/atomecho_sch_01.webp
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/SPM1423HM4H-B_datasheet_en.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/NS4168_CN_datasheet.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/669/esp32-pico_series_datasheet_en.pdf
- firmware: [ESPHome / Home Assistant voice (wake-word-voice-assistants)](https://github.com/esphome/wake-word-voice-assistants/blob/main/m5stack-atom-echo/m5stack-atom-echo.yaml)
- firmware: [HA web installer manifest](https://firmware.esphome.io/wake-word-voice-assistant/m5stack-atom-echo/manifest.json)
- firmware: [M5Stack factory Bluetooth speaker firmware (ESP-IDF)](https://github.com/m5stack/M5-ProductExampleCodes/tree/master/Core/Atom/AtomEcho/Factory_BT_SPEAKER_Firmware)
- firmware: [M5Atom Arduino Echo examples](https://github.com/m5stack/M5Atom/tree/master/examples/Echo)
- firmware: [M5Unified (board_M5AtomVoice)](https://github.com/m5stack/M5Unified)
- sources: [home-assistant.io](https://www.home-assistant.io/voice_control/thirteen-usd-voice-remote/), [M5Unified: src/M5Unified.inl](https://github.com/m5stack/M5Unified/blob/master/src/M5Unified.inl), [shop.m5stack.com](https://shop.m5stack.com/products/atom-echo-smart-speaker-dev-kit)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 24.0 x 24.0 x 16.8 mm, 9.0 g ([docs](https://docs.m5stack.com/en/atom/atomecho)); 3D model: [Atom Echo STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C008-C_Atom_Voice/Structures)
- one programmable button (the top face) and a reset button; IR LED; speaker and PDM mic inside; USB-C
- inputs: button: 1 programmable button (G39, under the top) + reset button; ir: IR transmitter (IR-TX)

## Confidence

high - SoC, flash, SPM1423 PDM mic, NS4168 amp and pin sharing from the official product page and its block schematic (no full schematic published). Speaker impedance unknown. Half duplex is derived from the shared LRCK/PDM-clock wiring plus ESPHome behaviour, not from an explicit vendor statement. Product renamed 'Atom Voice' (C008-C); same hardware.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4168 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
