# Waveshare ESP32-P4 86 Panel (4", Ethernet)

ESP32-P4 board with a 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-p4-86-panel-eth` (fit good). Emulated as `--device esp32-p4-86-panel` ([mod.rs](mod.rs), [device.toml](device.toml)): the 4B's main board (the same parts on the same pins), its C6 running the 4B's `esp_hosted-3.0.10.bin`. The 4B's factory image reaches its home screen, with the 86 Panel's Relay Control, RS485 and Ethernet apps; the relays, RS485 and the Ethernet PHY are not modelled.

## Summary

- SoC: ESP32-P4NRW32, in ESP32-P4-Core (Waveshare core: ESP32-P4NRW32 + GD25Q256EYIGR), 2 cores at 360 MHz; 32 MB flash, 32 MB in-package (stacked) PSRAM PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor). Waveshare names the chip ESP32-P4NRW32 (4B/86 Panel docs) or ESP32-P4NRW32X (newer docs); xiaozhi ships separate esp32-p4 (CONFIG_ESP32P4_REV_MIN_100, rev < v3) and esp32-p4x builds, so both silicon revisions are in circulation. 32 MB PSRAM is stacked in the package. Cores: 2 HP RISC-V at 360 MHz plus 1 LP RISC-V core at 40 MHz. A GD25Q128ESIG (16 MB, SOP-8) footprint also appears on the main-board schematic under a duplicate designator U8; the 32 MB GD25Q256EYIGR (U10) matches the documented 32 MB flash.
- Display: 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI); touch GT911
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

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

Other parts: GD25Q256EYIGR (32 MB QSPI NOR flash); IP101 (IP101GRI pinout) (10/100 Ethernet PHY, RMII); CH343P (USB-UART bridge (flashing/console)); THVD1406DR / SP3485EEN (RS485 transceiver (bottom board, either part)); pi121M31 (digital isolator for RS485 (bottom board)); PC817X3CSP9F (relay drive optocouplers (bottom board)); HLS8L-DC5V-S-C (2x 5 V relays (bottom board))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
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

- 86-type wall panel 86.5 x 86.5 x 36.5 mm (14 mm proud of the wall), white, visible 71.93 x 71.93 mm; right edge: 2 buttons, 2 USB-C, 2 small holes; back box 67.8 mm tall with RJ45, relay 0/1, RS485 and 6-30 V screw terminals, mounting holes 60 mm apart; [dimensions](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B#dimensions)
- inputs: BOOT button (GPIO35, shared with IP101 TXD1 via download circuit); RESET button; capacitive touch GT911; 2 relay outputs (bottom board); RS485 (bottom board)
- battery: none (only a rechargeable RTC backup battery header on the P4 VBAT)
- ports and extras: Co-processor module ESP32-C6-MINI-1U-H8 (8 MB flash, U.FL antenna), 4-pin pads for flashing the C6; RS485 (THVD1406DR or SP3485EEN, isolated: B0505LS-1W DC-DC + pi121M31 digital isolator); 2 relays HLS8L-DC5V-S-C via PC817 optocouplers (RELAY1 GPIO32, RELAY2 GPIO46); USB 2.0 HS OTG Type-C; TF card (SDIO 3.0)

## Confidence

high - Real product is ESP32-P4-86-Panel-ETH-2RO (ESPHome model comment links its wiki; the wiki redirects from the 4B page). Main-board + bottom-board schematics read as text (no page render): parts confirmed; the exact ES7210 channel used for the DAC loopback (MIC3 vs MIC4) not pinned down. Display controller ST7703 from ESPHome/xiaozhi, not from the schematic. Mic part unlabelled. Waveshare says the 86 Panel uses a different main-PCB assembly than the 4B (no CSI connector); the shared schematic is the 4B one.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
