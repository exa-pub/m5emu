# Xmini C3

ESP32-C3 board with a 0.96" 128x64 OLED (SSD1306, I2C) display; audio: ES8311 + NS4150B. 3 variants below.

Research records: `xmini-c3--c3-4g-ml307`, `xmini-c3--c3-v3`, `xmini-c3--c3` (fit poor). Not emulated yet.

## Common to all variants

- Display: 0.96" 128x64 OLED (SSD1306, I2C)

## Variants

### C3 4G (ML307)

- SoC: ESP32-C3, 1 cores at 160 MHz; 8 MB flash, no PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216; duplex full, echo reference codec-internal

### C3 V3

- SoC: ESP32-C3, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216; duplex full, echo reference codec-internal

### C3

- SoC: ESP32-C3, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/chips/src/soc/esp32_c3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | C3 4G, C3 V3 |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog | C3 4G, C3 V3 |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) | C3 4G |
| modem (alt) | [EC801E](../../../../crates/chips/src/radio/ec801e) | UART (AT) | C3 4G |
| modem (alt) | [NT26](../../../../crates/chips/src/radio/nt26) | UART (AT) | C3 4G |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/tenclass01/xmini_c3_4g
- product: https://oshwhub.com/tenclass01/xmini_c3
- pinout: https://docs.xiaozhi.me/en/hardware/boards/xmini-c3.html
- firmware: xiaozhi boards [xmini-c3-4g](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/xmini/c3-4g), [xmini-c3-v3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/xmini/c3-v3), [xmini-c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/xmini/c3)
- sources: [xiaozhi-esp32: c3-4g/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-4g/config.h), [xiaozhi-esp32: c3-4g/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-4g/config.json), [xiaozhi-esp32: c3-v3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-v3/config.h), [xiaozhi-esp32: c3-v3/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3-v3/README.md), [xiaozhi-esp32: c3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/xmini/c3/config.h) (+1 more in the research)

## Looks (from the research only)

- C3 4G (ML307): inputs: BOOT button GPIO9; LED GPIO3
- C3 4G (ML307): battery: Li-ion, 300 mAh recommended, 1.25 mm connector (required: no power path)
- C3 V3: inputs: BOOT button GPIO9; LED GPIO2 (RGB LED per oshwhub)
- C3 V3: battery: Li-ion, 300 mAh recommended, 1.25 mm connector; reverse-polarity protection (V3.0)
- C3: inputs: BOOT button GPIO9; LED GPIO2

## Confidence

C3 4G (ML307): high - Pins from code; ES8311, NS4150B, ZTS6216, 8 MB flash (matches the config.json 8 MB override), modem options from the oshwhub page. Charger IC and exact C3 package not named. Wi-Fi antenna is not brought out.; C3 V3: high - Pins from code; ES8311, NS4150B, ZTS6216 MEMS, 16 MB NOR flash, battery from the oshwhub page (Wi-Fi V3.0/V3.2). Charger and LDO parts not named.; C3: medium - Original (pre-V3) Xmini-C3: ES8311 at 0x18 and OLED verified from code. The oshwhub page now describes V3.x, so mic/amp parts, flash size and battery circuit of this revision are not confirmed (16 MB is only the C3 firmware default). No battery monitor in this board code.
