# M5Stack Core2 v1.3 — hardware notes for the emulator

Sources: the product page on docs.m5stack.com (Core2 v1.3 / K010-V13), the sources of M5Unified
and M5GFX (how real code drives the board), the v1.3 factory firmware, the ESP-IDF documentation.
What is marked "(code)" was confirmed in the M5Unified / M5GFX sources, not only in tables.

## Parts

| Part | Chip | Bus / address | Notes |
| --- | --- | --- | --- |
| SoC | ESP32-D0WDQ6-V3 (rev 3), 2 × Xtensa LX6 at 240 MHz | — | WiFi 2.4 GHz, BT / BLE |
| Flash | 16 MB SPI NOR | SPI0/1 | |
| PSRAM | 8 MB (4 MB mapped at 0x3F80_0000) | SPI0 (CS1 = G16, CLK = G17) | |
| Display | ILI9342C (ILI9342E from 08.2026), IPS 320 × 240 | SPI (VSPI) | RDDID (0x04) → low byte 0xE3 (code) |
| Touch | FT6336U, capacitive, 2 points | I2C 0x38, INT = G39 | panel is 320 × 280: the lower 40 rows are the three "buttons" |
| PMIC | AXP192 | I2C 0x34 | reg 0x03 = 0x03 (ID, code) |
| IMU | BMI270 (MPU6886 on v1.0 / v1.1) | I2C 0x68 | chip id 0x24 |
| RTC | BM8563 (PCF8563 compatible) | I2C 0x51 | INT goes to the AXP192 power key input |
| Amplifier | NS4168 (I2S, mono, 1 W) | I2S0 | enabled by AXP192 GPIO2 (code) |
| Microphone | SPM1423 (PDM) | I2S0 RX, PDM | CLK = G0, DATA = G34 |
| microSD | SPI, shared with the display | CS = G4 | supplied by AXP192 LDO2 |
| USB-UART | CH9102F | UART0 (TX = G1, RX = G3) | auto reset / boot through DTR / RTS |
| Vibration motor | 1027 DC | AXP192 LDO3 | (code: setLDO3(0) = stop) |
| LED | green | AXP192 GPIO1, PWM1, active low | reg 0x9A: 255 = off (code) |
| Battery | Li-Po 3.7 V 500 mAh (M5Unified charges at 390 mA) | AXP192 | |
| 5 V boost | SY7088 | AXP192 EXTEN | supplies M-Bus 5V / Port A |

## ESP32 pins

| GPIO | Use |
| --- | --- |
| 0 | I2S LRCK (NS4168) **and** PDM CLK (SPM1423); strapping pin |
| 1 / 3 | UART0 TX / RX (CH9102F) |
| 2 | I2S DOUT (NS4168) |
| 4 | microSD CS |
| 5 | LCD CS |
| 12 | I2S BCLK (NS4168) |
| 13 / 14 | M-Bus RXD2 / TXD2 |
| 15 | LCD D/C |
| 16 / 17 | PSRAM CS / CLK (not brought out) |
| 18 / 23 / 38 | SPI SCK / MOSI / MISO (LCD + SD) |
| 19, 27 | M-Bus GPIO |
| 21 / 22 | internal I2C SDA / SCL |
| 25, 26 | M-Bus DAC |
| 32 / 33 | Port A SDA / SCL (Grove) |
| 34 | PDM DATA (SPM1423), input only |
| 35, 36 | M-Bus ADC, input only |
| 39 | FT6336U INT, input only, active low |

## The AXP192 on a Core2

| AXP192 output | Load | How firmware drives it |
| --- | --- | --- |
| DCDC1 | 3.3 V for the ESP32 | left alone |
| DCDC3 | LCD backlight | reg 0x12 bit 1 enables; reg 0x27 is the voltage (brightness = (b >> 3) + 72) |
| LDO2 | LCD + SD supply | 3.3 V |
| LDO3 | vibration motor | reg 0x12 bit 3, low nibble of reg 0x28 |
| GPIO1 | green LED (PWM1) | reg 0x92 = 0x02 (PWM), reg 0x9A = 255 − brightness |
| GPIO2 | SPK_EN of the NS4168 | reg 0x93, reg 0x94 bit 2 |
| GPIO4 | reset of LCD + FT6336U | reg 0x96 bit 1 (0 = reset) |
| EXTEN | 5 V boost (SY7088) | reg 0x12 bit 6 |
| PWR (key) | power key | short press: reg 0x46 bit 1; long press (6 s): power off |

## Differences between revisions

| | Core2 (v1.0) | Core2 v1.1 | Core2 v1.3 |
| --- | --- | --- | --- |
| PMIC | AXP192 | AXP2101 + INA3221 (0x40) | AXP192 |
| IMU | MPU6886 | MPU6886 | BMI270 |
| LED | green | blue | green |
| USB-UART | CP2104 / CH9102 | CH9102 | CH9102F |

On v1.1 (AXP2101): LCD reset = ALDO2, backlight = BLDO1, LCD supply = ALDO4, SPK_EN = ALDO3,
vibration = DLDO1, 5 V boost = BLDO2.

## Behaviour

- Power: a short press of the left key switches on, a long one off; the key on the bottom is reset.
- The lower zone of the touch panel (y ≥ 240) is three virtual buttons A / B / C (roughly x 0–109,
  110–219, 220–319).
- M5GFX detects the board like this: the AXP192 answers at 0x34 → release reset through GPIO4 →
  read the panel ID over SPI (0x04) and expect 0xE3 → probe the touch controller at 0x38 (Core2)
  or 0x2E (Tough).
