# XVF3800

XMOS voice DSP / co-processor, I2S + I2C.

## For the model

- XMOS voice processor (4-mic array, AEC): I2S audio, I2C control. m5emu: a stub ([mod.rs](mod.rs)).
- I2C address 0x2C ([host_control transport_config.yaml](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/blob/c410f94ba366ebb7eab0db27d8f309b072d8a203/host_control/rpi_64bit/transport_config.yaml#L1)).
- Control is by resource ID + command ID + length; a read sets bit 7 of the command ID. Example:
  VERSION = resid 48, cmd 0, 3 bytes ([respeaker_get_doa.py](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/blob/c410f94ba366ebb7eab0db27d8f309b072d8a203/python_control/respeaker_get_doa.py#L9-L70), full list in [xvf_host.py](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/blob/c410f94ba366ebb7eab0db27d8f309b072d8a203/python_control/xvf_host.py)). Over
  I2C the framing is assumed to match the XU316 one (see [XU316](../xu316/README.md)), (unverified).
- Seeed ships I2S master (48 kHz) and I2S slave (16 kHz) firmwares ([xmos_firmwares/i2s](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/blob/c410f94ba366ebb7eab0db27d8f309b072d8a203/xmos_firmwares/i2s)).

## Known discrepancies

- The I2C framing, the version answered (2.0.6) and the chip as an I2S slave are guesses.
- The voice processing is a fixed level, an assumed one: 94 dB SPL reaches full scale, with an
  analog microphone's noise. No echo cancelling, noise suppression or beam is modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 proofs reached it (2 with console checks, 0 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).
- The model is a stub: it answers enough for firmware to go on, nothing more.

## Datasheets

- [Product page (XMOS)](https://www.xmos.com/xvf3800)
- [xvf3800_user_guide_v3.2.1.pdf](https://www.xmos.com/documentation/XM-014888-PC/pdf/xvf3800_user_guide_v3.2.1.pdf) (official)

## Reference drivers

- [respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY: python_control](https://github.com/respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY/blob/c410f94ba366ebb7eab0db27d8f309b072d8a203/python_control/xvf_host.py)
