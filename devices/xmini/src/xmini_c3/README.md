# Xmini C3

ESP32-C3 board (open hardware by tenclass01) with a 0.96" 128x64 OLED (SSD1306, I2C) and an
ES8311 codec, in three revisions: the original C3, the C3 V3 and the C3 4G with a modem.

Emulated as `--device xmini-c3`, `xmini-c3-v3` and `xmini-c3-4g` ([mod.rs](mod.rs),
[device.toml](device.toml)): the SSD1306 on the codec's bus, the ES8311 with the NS4150B on its
enable pin, the WS2812, BOOT, on V3 and 4G a charged cell on the battery ADC. Pins from
xiaozhi's board code. Firmware: [firmware.toml](firmware.toml).

## Variants

- C3 4G (ML307): ESP32-C3, 1 core at 160 MHz, 8 MB flash (xiaozhi's config.json overrides to 8
  MB), no PSRAM; modem ML307, EC801E or NT26 (per the oshwhub page)
- C3 V3: ESP32-C3, 1 core at 160 MHz, 16 MB flash, no PSRAM (oshwhub: Wi-Fi V3.0/V3.2)
- C3: ESP32-C3, 1 core at 160 MHz, 16 MB flash (xiaozhi's C3 default), no PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216; duplex full, echo reference codec-internal (C3:
  ES8311, 1 x analog microphone)
- Display: 0.96" 128x64 OLED (SSD1306, I2C)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | C3 4G, C3 V3 |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog | C3 4G, C3 V3 |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) | C3 4G |
| modem (alt) | [EC801E](../../../../crates/chips/src/radio/ec801e) | UART (AT) | C3 4G |
| modem (alt) | [NT26](../../../../crates/chips/src/radio/nt26) | UART (AT) | C3 4G |

## Links

- product: https://oshwhub.com/tenclass01/xmini_c3_4g
- product: https://oshwhub.com/tenclass01/xmini_c3
- pinout: https://docs.xiaozhi.me/en/hardware/boards/xmini-c3.html
- xiaozhi boards: [c3-4g](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-4g) ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-4g/config.h),
  [config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-4g/config.json)), [c3-v3](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-v3) ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-v3/config.h),
  [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-v3/README.md)), [c3](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3) ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3/config.h))

## Looks

- inputs: BOOT (GPIO 9); LED on GPIO 3 (4G) or GPIO 2 (C3, V3; an RGB LED per oshwhub on V3)
- battery (4G, V3): Li-ion, 300 mAh recommended, 1.25 mm connector; the 4G one requires it (no
  power path); V3.0 has reverse-polarity protection
- the 4G's Wi-Fi antenna is not brought out

## Known discrepancies

- On V3 and 4G BOOT runs in iot_button's power-save mode, woken from light sleep by a GPIO, which
  the C3 model does not do yet (the key does not react).
- The ML307R has no model.
- The charge status line is not modelled; the battery stays at 4.1 V.
- The charger, the LDO and the exact C3 package are not named.
- The original C3: the oshwhub page now describes V3.x, so its microphone and amplifier, flash
  size and battery circuit are not confirmed; its board code has no battery monitor.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden (recorded here); they reached 2 of 4 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
