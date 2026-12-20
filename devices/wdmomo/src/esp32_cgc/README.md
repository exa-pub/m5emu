# WDMomo ESP32-CGC

Classic ESP32 carrier boards for xiaozhi with a 128x128 TFT LCD; two variants below. The CGC
takes a plug-in ESP32 dev board, so the module, flash and PSRAM depend on the builder.

Emulated as `--device esp32-cgc` and `--device esp32-cgc-144` ([mod.rs](mod.rs),
[device.toml](device.toml)), firmware in [firmware.toml](firmware.toml): the panel, the INMP441
and MAX98357 modules on I2S, BOOT and ASR keys, on the CGC-144 the inverted backlight and the
charger's status on GPIO 36.

## Variants

### ESP32-CGC

- SoC: ESP32, in plug-in classic ESP32 dev board (30- or 38-pin), 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: 128x128 TFT LCD (ST7735, SPI)
- Audio: MAX98357 module; mics: 1 x INMP441 module; duplex full, echo reference software-only
- keys: BOOT (GPIO 0), ASR (GPIO 13, the ASR-PRO offline wake-word module's socket); MCP demo
  lamp on GPIO 12; an 18650 holder

### ESP32-CGC-144 (1.44" plug-in)

- SoC: ESP32, 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: 1.44" 128x128 TFT LCD
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- keys and lamp as the CGC; two builds in one xiaozhi folder: the battery version ('电池款') with
  a battery ADC on GPIO 36, the plug-in 'lite' (`ESP32_CGC_144_lite`) without

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S | ESP32-CGC |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S | ESP32-CGC |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI | ESP32-CGC |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) | ESP32-CGC |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S | ESP32-CGC-144 |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S | ESP32-CGC-144 |

Other parts: ASR-PRO (optional offline wake-word module)

## Links

- product: https://oshwhub.com/wdmomo/esp32-xiaozhi-kidpcb (V1, BOM empty)
- product: https://oshwhub.com/wdmomo/esp32-xiaozhi-kidpcb_copy
- product: https://www.wdmomo.fun:81/doc/index.html?file=001_%E8%AE%BE%E8%AE%A1%E9%A1%B9%E7%9B%AE/0001_%E5%B0%8F%E6%99%BAAI/003_ESP32-CGC-144%E6%8F%92%E7%BA%BF%E7%89%88%E5%B0%8F%E6%99%BAAI
  (renders with JavaScript; not read)
- xiaozhi [esp32-cgc](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wdmomo/esp32-cgc)
  ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc/config.h),
  [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc/README.md)),
  [esp32-cgc-144](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wdmomo/esp32-cgc-144)
  ([config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/config.h),
  [board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/esp32_cgc_144_board.cc),
  [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/wdmomo/esp32-cgc-144/README.md))

## Known discrepancies

- The panel is taken to be an ST7735S with 132 x 132 of RAM, its glass at (2, 1) turned half
  round, from xiaozhi's offsets and mirrors.
- The lamp on GPIO 12, the ASR-PRO module and the battery ADC are not modelled; the CGC-144 is
  taken to be on USB and charging.
- The plug-in dev board's module (and so the package) depends on the builder.
- The looks are guesses.
- The CGC's pins are from code, its parts from the oshwhub page; the ASR-PRO's maker is not
  verified. The CGC-144 is known from code only: its mic, amplifier, module, flash and PSRAM are
  unknown (4 MB and no PSRAM only implied by the firmware).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 2 of 3 modelled parts, not max98357a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
