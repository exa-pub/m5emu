# Seeed Studio SenseCAP Watcher

ESP32-S3 AI watcher with a round 1.45" 412x412 touch IPS LCD (SPD2010, QSPI), a scroll wheel and
an OV5647 camera on a Himax HX6538 vision processor; audio: ES8311 + ES7243E.

Emulated as `--device sensecap-watcher` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SPD2010 (its vendor pages kept apart from the DCS commands) and its touch, the scroll wheel, the
codecs, the 32 MB flash with 32-bit addresses, and the HX6538 at its SSCMA protocol
([hx6538](../../../../crates/chips/src/dsp/hx6538)). Firmware: [firmware.toml](firmware.toml);
the factory release is a zip of six images, merged at their offsets.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (schematic), 2 cores at 240 MHz; 32 MB external quad flash with
  32-bit addressing (xiaozhi sdkconfig), 8 MB octal PSRAM
- Display: 1.45" 412x412 IPS LCD (SPD2010, QSPI); touch SPD2010 (integrated touch, I2C)
- Audio: ES8311 + ES7243E; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Camera: OV5647

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7243E](../../../../crates/chips/src/audio/es7243e) | I2C + I2S |
| display | [SPD2010](../../../../crates/chips/src/display/spd2010) | QSPI |
| touch | [SPD2010 (integrated touch)](../../../../crates/chips/src/display/spd2010) |  |
| camera | [OV5647](../../../../crates/chips/src/camera/ov5647) | MIPI-CSI |
| dsp | [HX6538](../../../../crates/chips/src/dsp/hx6538) | SPI |
| ioexp | [TCA9555](../../../../crates/chips/src/io_expander/tca9555) | I2C |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |

Other parts: WS2813-Mini (RGB LED); microSD slot (shares SPI with the HX6538); an amp with the
NS4150 pinout. The BSP also defines an ES7243 (0x13) as an alternative ADC.

## Links

- product: https://www.seeedstudio.com/SenseCAP-Watcher-W1-A-p-5979.html
- wiki: https://wiki.seeedstudio.com/watcher_hardware_overview/
- schematic: https://github.com/Seeed-Studio/OSHW-SenseCAP-Watcher/blob/main/Hardware/SenseCAP_Watcher_v1.0_SCH.pdf
- datasheet: https://github.com/Seeed-Studio/OSHW-SenseCAP-Watcher/blob/main/Hardware/HX6538_datasheet.pdf
- sources: [SenseCAP Watcher firmware (ESP-IDF)](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware),
  [its sensecap-watcher.h](https://github.com/Seeed-Studio/SenseCAP-Watcher-Firmware/blob/main/components/sensecap-watcher/include/sensecap-watcher.h),
  [xiaozhi board sensecap-watcher](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/sensecap-watcher),
  [OSHW-SenseCAP-Watcher](https://github.com/Seeed-Studio/OSHW-SenseCAP-Watcher)

## Looks

- round touch screen, OV5647 camera (120 degree), scroll wheel that is also a button (encoder
  GPIO 41/42, button on the expander), one RGB LED, 1 W speaker, one mic
  ([hardware overview](https://wiki.seeedstudio.com/watcher_hardware_overview/))
- ports: USB-C on the back (power only), USB-C on the bottom (power and programming), reset in a
  hole on the bottom, Grove I2C, 2x4 female header, microSD; 360 degree bracket on the back
- battery: 3.7 V 400 mAh Li-ion (backup)

## Known discrepancies

- The schematic (SenseCAP_Watcher_v1.0_SCH, "Nor Flash", 16MB/32MB) does not name the flash; the
  model answers with a Winbond 32 MB part's JEDEC ID (EF4019), which one board's esptool read-out
  reported ([device.toml](device.toml)): other batches may carry another part.
- The SSCMA client's two-byte reads of how much waits are full-duplex transactions with no data
  to send, the controller set to take its MOSI data from GDMA and no out-link started: GP-SPI
  runs them with the data phase underflowing (zeros on MOSI, a guess).
- Not modelled: the OV5647 (on the HX6538's own port), the HX6538's networks.
- Unknown: the amp, mic and charger parts and the panel maker.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden (recorded here); they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
