# RNDIS 4G dongle

A generic LTE module or dongle in RNDIS mode (EC800E, ML307R, Air720 and the like, switched
to RNDIS by an AT command), USB 2.0 full speed.

## For the model

- m5emu models it as a USB device ([mod.rs](mod.rs), `esp_periph::UsbPort`) on the SoC's USB
  pins (`Board::with_usb`), which the S3's OTG controller drives in host mode. Its Ethernet
  frames go to a network of its own, the operator's (DHCP, DNS; closed in the suite, a NAT to
  the host otherwise). `--debug modem` prints its RNDIS messages.
- Descriptors as Espressif documents an RNDIS module for its host driver: an IAD (E0h/01h/03h)
  over a control interface with interrupt IN 0x85 (16 bytes, every 16 ms) and a data interface
  with bulk IN 0x87 and OUT 0x06 (64 bytes) ([usb_rndis.html](https://docs.espressif.com/projects/esp-iot-solution/en/latest/usb/usb_host/usb_rndis.html));
  composite device class EFh/02h/01h, as iot_usbh_cdc requires; VID:PID 2C7C:0903 from
  [Espressif's example log](https://components-file.espressif.com/components/espressif/iot_usbh_rndis/0.3.1/examples/usb_rndis_4g_module/readme.md).
- RNDIS as the Linux gadget implements the device side
  ([rndis.c](https://github.com/torvalds/linux/blob/v6.12/drivers/usb/gadget/function/rndis.c),
  [f_rndis.c](https://github.com/torvalds/linux/blob/v6.12/drivers/usb/gadget/function/f_rndis.c)):
  INITIALIZE, QUERY of its OID list, SET of the packet filter (non-zero starts the data path),
  KEEPALIVE, RESET, HALT, each completion announced by RESPONSE_AVAILABLE; PACKET_MSGs with a
  44-byte header, one per bulk transfer.
- Guesses: registered and connected from power-on; 10 Mbit/s link speed; the LTE data
  connection's MTU is 1400 bytes and the module clamps the MSS of TCP SYNs to it (without a
  smaller path MSS, iot_usbh_rndis 0.3.1's 1536-byte OUT buffer cannot take lwIP's default
  1440-byte segments); made-up MAC (02:2C:7C:09:03:01), strings and power draw.

## Reference drivers

- [espressif/iot_usbh_rndis 0.3.1](https://components.espressif.com/components/espressif/iot_usbh_rndis/versions/0.3.1) (xiaozhi's RNDIS boards)
- [Linux rndis_host.c](https://github.com/torvalds/linux/blob/v6.12/drivers/net/usb/rndis_host.c)

## Known discrepancies

- Answers and registration are immediate, the signal and operator fixed, the identities made up. The
  VID:PID is from Espressif's example log; the data connection's MTU (1400 bytes, to which it clamps
  the MSS of TCP SYNs) and link speed are guesses.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 5 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Devices using it (1 family, 1 variant)

[espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2) (on the USB pins)
