# Zectrix S3 ePaper 4.2

ESP32-S3 board with a 4.2" 400x300 e-paper (SSD2683, SPI) display; audio: ES8311.

Research records: `zectrix-s3-epaper-4.2` (fit ideal). Emulated as `--device zectrix-note4`
([mod.rs](mod.rs), [device.toml](device.toml)): the SSD2683 e-paper (a variant of the
[UC81xx model](../../../../crates/chips/src/display/ssd2683)), ES8311, PCF8563, the three keys,
the power LED and the battery pad. Proven with Zectrix's reference demo (its menu, DOWN moving
the selection by a partial refresh) and xiaozhi v2.6.0 (its Wi-Fi setup screen). Pins from the
demo's `zectrix_board_config.h` and xiaozhi's config.h, which agree.

Known discrepancies: the SSD2683 has no public datasheet; it is modelled from the two drivers
(UC81xx-style commands, 2-bit pixels, an 83h partial window; xiaozhi's 44h/45h/4Eh/4Fh windows
are ignored), its busy times and the demo's 16-grey mode (shown black and white) are guesses.
The GT23SC6699 NFC tag (0x55), the latch and the charger are not modelled; the board is taken to
be on USB and charging. Key positions on the body are estimates.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (firmware-implied) PSRAM
- Display: 4.2" 400x300 e-paper (SSD2683, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [SSD2683](../../../../crates/chips/src/display/ssd2683) | SPI |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |

Other parts: GT23SC6699 (NFC tag, I2C 0x55, power GPIO21, field-detect GPIO7)

## Links

- runnable images: [firmware.toml](firmware.toml)
- product: https://wiki.zectrix.com/en/hardware/note/spec
- pinout: https://github.com/itopinion/zectrix-note4-epd-demo/blob/main/docs/HARDWARE.md
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zectrix/zectrix-s3-epaper-4.2)
- firmware: [Zectrix EPD/hardware reference demo (ESP-IDF, MIT)](https://github.com/itopinion/zectrix-note4-epd-demo)
- firmware: [xiaozhi-zectrix (dual boot)](https://github.com/cattei/xiaozhi-zectrix/tree/zectrix)
- sources: [cnx-software.com](https://www.cnx-software.com/2026/08/05/zectrix-note-4-a-4-2-inch-esp32-s3-wireless-e-paper-display-for-voice-tasks/), [tindie.com](https://www.tindie.com/products/zectrix/zectrix-note-4/), [github.com](https://github.com/78/xiaozhi-esp32/pull/2154)

## Looks

- case: ABS, 97 x 97 x 8.75 mm including the magnetic back ([spec](https://wiki.zectrix.com/en/hardware/note/spec), [CNX review](https://www.cnx-software.com/2026/08/05/zectrix-note-4-a-4-2-inch-esp32-s3-wireless-e-paper-display-for-voice-tasks/))
- front: 4.2" 400x300 mono e-paper (Note 4C: four-colour BWRY) and the voice/confirm button; side: function and power buttons (count and exact positions not published)
- USB-C (charge/data), one status LED, speaker, mic, NFC; expansion pads 3.3V/GND/TX/RX/2x GPIO; battery 2000+ mAh; no mechanical drawing published
- inputs: OK/voice button GPIO0; UP GPIO39; DOWN/power GPIO18 (3 s hold = shutdown)
- battery: 2000+ mAh Li-ion (vendor spec); latch GPIO17; ADC voltage

## Confidence

medium - Product is the ZecTrix NOTE4 (97x97x8.75 mm). Memory, battery, display from the vendor wiki; controller SSD2683 and GPIO map from the vendor-licensed demo; RTC/NFC parts from code. Amp, mic, charger parts and module name not stated.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
