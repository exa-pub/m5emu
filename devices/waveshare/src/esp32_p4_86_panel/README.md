# Waveshare ESP32-P4 86 Panel (4", Ethernet)

Emulated as `esp32-p4-86-panel`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

The real product is the ESP32-P4-86-Panel-ETH-2RO: the 4B's main board (its schematic and demos
are shared; Waveshare says the 86 Panel's main-PCB assembly differs, without the CSI connector)
in an 86-type wall box whose bottom board adds two relays, RS485 and Ethernet. Its C6 runs the
4B's `esp_hosted-3.0.10.bin`.

## Summary

- SoC: ESP32-P4NRW32, in ESP32-P4-Core, 2 cores at 360 MHz (plus 1 LP RISC-V core at 40 MHz);
  32 MB flash (GD25Q256EYIGR, U10), 32 MB stacked PSRAM; Wi-Fi co-processor ESP32-C6. A
  GD25Q128ESIG (16 MB) footprint also appears on the main-board schematic under a duplicate
  designator U8.
- Display: 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI; the controller from ESPHome and xiaozhi, not
  the schematic); touch GT911
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabelled); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7703](../../../../crates/chips/src/display/st7703) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: IP101 (IP101GRI pinout; 10/100 Ethernet PHY, RMII); CH343P (USB-UART bridge);
on the bottom board: THVD1406DR or SP3485EEN (RS485 transceiver), pi121M31 (digital isolator for
RS485), PC817X3CSP9F (relay drive optocouplers), HLS8L-DC5V-S-C (2 x 5 V relays)

## Links

- product: https://www.waveshare.com/esp32-p4-wifi6-touch-lcd-4b.htm
- wiki: https://www.waveshare.com/wiki/ESP32-P4-86-Panel-ETH-2RO
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B
- schematic: https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-4B/ESP32-P4-WIFI6-Touch-LCD-4B.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-4B/86_Panel_Bottom_Board.pdf
- firmware: [Waveshare ESP32-P4-WIFI6-Touch-LCD-4B demos (ESP-IDF/Arduino, shared with the 86 Panel)](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4B)
- firmware: [Waveshare ESP-IDF BSP esp32_p4_wifi6_touch_lcd_4b](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp/esp32_p4_wifi6_touch_lcd_4b)
- firmware: [ESPHome mipi_dsi model WAVESHARE-P4-86-PANEL](https://github.com/esphome/esphome/blob/dev/esphome/components/mipi_dsi/models/waveshare.py)
- firmware: [Community ESPHome hardware pack (RealDeco xiaozhi-esphome)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/waveshare-40-p4-86-eth_hw.yaml)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B/Resources-And-Documents)

## Looks

- 86-type wall panel 86.5 x 86.5 x 36.5 mm (14 mm proud of the wall), white, visible 71.93 x
  71.93 mm; right edge: 2 buttons, 2 USB-C, 2 small holes; back box 67.8 mm tall with RJ45, relay
  0/1, RS485 and 6-30 V screw terminals, mounting holes 60 mm apart;
  [dimensions](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B#dimensions)
- inputs: BOOT button (GPIO35, shared with IP101 TXD1 via the download circuit); RESET button;
  capacitive touch GT911
- battery: none (only a rechargeable RTC backup battery header on the P4 VBAT)
- extras: ESP32-C6-MINI-1U-H8 (8 MB flash, U.FL antenna) with 4-pin pads for flashing it; RS485
  isolated by a B0505LS-1W DC-DC and the pi121M31; relays on GPIO32 and GPIO46; USB 2.0 HS OTG
  Type-C; TF card (SDIO 3.0)

## Known discrepancies

- The relays, RS485 and the Ethernet PHY are not modelled.
- Which ES7210 input carries the loopback (MIC3 or MIC4) is not pinned down.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
