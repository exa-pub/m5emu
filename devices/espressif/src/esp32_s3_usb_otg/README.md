# Espressif ESP32-S3-USB-OTG

ESP32-S3 USB stick with a 1.3" 240x240 TFT LCD (ST7789, SPI), a USB-A device plug and a USB-A
host socket.

Emulated as `--device esp32-s3-usb-otg` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the microSD slot in SD mode, OK / UP+ / DW- / MENU, the two LEDs and the battery pad.
Proven with the factory demo ESP Launchpad offers (its splash, then the application menu stepped
through with DW-). Pins from the esp-bsp BSP.

Known discrepancies: the USB host socket, its switch (GPIO 18) and power (GPIO 17, 12, 13, VBUS
on GPIO 1), the USB-UART bridge and the charger are not modelled; nothing can be plugged into the
host socket, so the demo's USB host applications find no device. Looks scaled from Espressif's
photos.

## Summary

- SoC: ESP32-S3, in ESP32-S3-MINI-1-N8 (8 MB flash, no PSRAM)
- Display: 1.3" 240x240 TFT LCD (ST7789, SPI)
- Storage: microSD (SD or SPI mode)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| storage | [microSD](../../../../crates/chips/src/storage/sdcard) | SDMMC |

Other parts: FSUSB42 (USB switch), CP2102N (USB-UART), charger

## Links

- user guide: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-usb-otg/user_guide.html
- BSP: https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_usb_otg
- factory firmware: [ESP Launchpad config](https://dl.espressif.com/AE/esp-dev-kits/config.toml), source in [esp-dev-kits](https://github.com/espressif/esp-dev-kits/tree/master/esp32-s3-usb-otg)
- runnable images: [firmware.toml](firmware.toml)

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
