# Driver oracle

Vendor and reference drivers, compiled natively, drive the chip models of
[crates/chips](../../crates/chips/README.md). A driver's idea of the register map is not ours, so
what it reports in its own units is an independent truth: a rail set in millivolts, one g on Z, a
date over a leap day, a finger in a corner, a picture in every rotation.

```sh
sh scripts/driver-oracle.sh                  # fetch, build and run every program
sh scripts/driver-oracle.sh lgfx bosch       # some of them
ORACLE_TRACE=1 sh scripts/driver-oracle.sh bosch   # with every I2C transaction
```

The drivers are fetched at the commits of [sources.txt](sources.txt) into `target/driver-src` (or
`$DRIVER_SRC`) and are not in this repository. The nightly workflow runs all of it.

| Program | Drivers | Models |
| --- | --- | --- |
| [power_xpowers](cpp/power_xpowers.cpp) | XPowersLib | AXP2101, AXP192, SY6970 |
| [m5unified](cpp/m5unified.cpp) | M5Unified | IMUs, clocks, power parts, expanders of M5Stack's boards |
| [sensorlib](cpp/sensorlib.cpp) | SensorLib | QMI8658, PCF85063A, BM8563, LTR-553, XL9555, AW9523B, BQ27220 |
| [sensorlib_touch](cpp/sensorlib_touch.cpp) | SensorLib | 13 touch controllers |
| [bosch](cpp/bosch.cpp) | Bosch SensorAPI | BMI270, BMM150, alone and behind the BMI270 |
| [codecs](cpp/codecs.cpp) | esp_codec_dev | the Everest codecs, AW88298, TAS5805M |
| [lgfx](cpp/lgfx.cpp) | LovyanGFX with M5GFX's board data | ten panels in eight rotations, an OLED, three e-papers, six touch controllers |
| [esp_lcd](cpp/esp_lcd.cpp) | esp_lcd, esp_lcd_touch | nine panels in eight orientations, seven touch controllers |

## How it works

[src/lib.rs](src/lib.rs) puts the models behind a C interface: the I2C or display lines, and the
world around the chip by name. [cpp/oracle.hpp](cpp/oracle.hpp) is the bus with an emulated clock
(a byte takes its time at 400 kHz, a driver's delay passes it) and the checks;
[cpp/shim](cpp/shim) holds the few ESP-IDF declarations drivers include. A program's first lines
name the driver sources, include directories and flags it needs.

When a check fails, find out who is right before touching either side: the datasheet decides, and
some drivers have errors of their own. A program that works around one says so where it does.
Regression tests in `crates/chips` then take their values from the driver or the datasheet.
