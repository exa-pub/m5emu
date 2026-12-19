# SK6812

Opsco (Worldsemi WS2812 compatible), single-wire (RMT).

## For the model

- Addressable RGB LED, one-wire NRZ: 24 bits per LED, MSB first, in GRB order, latched by a long low. Modelled in m5emu (M5GO / Fire LED bars).
- ESP-IDF led_strip timings for SK6812: T0H 300 ns, T0L 900 ns, T1H 700 ns, T1L 600 ns, reset 280 us (WS2812: T1H 900 ns, same otherwise) ([led_strip_rmt_dev.c](https://github.com/espressif/idf-extra-components/blob/6e8245736dc39758e738a8ec21d4ea8b94f50d99/led_strip/src/led_strip_rmt_dev.c#L210-L227)); GRB format and MSB-first encoding ([led_strip_types.h](https://github.com/espressif/idf-extra-components/blob/6e8245736dc39758e738a8ec21d4ea8b94f50d99/led_strip/include/led_strip_types.h#L63), [led_strip_rmt_encoder.c](https://github.com/espressif/idf-extra-components/blob/6e8245736dc39758e738a8ec21d4ea8b94f50d99/led_strip/src/led_strip_rmt_encoder.c#L135)).
- An RGBW SK6812 variant takes 32 bits (GRBW) per LED ([led_strip_types.h](https://github.com/espressif/idf-extra-components/blob/6e8245736dc39758e738a8ec21d4ea8b94f50d99/led_strip/include/led_strip_types.h#L65)); the M5GO bar is RGB (unverified).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 91 firmware proofs reached it (79 with console checks, 66 with a golden picture) on 70 devices, of 105 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets / specifications

- [Datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/product-files/1138/SK6812+LED+datasheet+.pdf)

## Reference drivers

- [idf-extra-components: led_strip](https://github.com/espressif/idf-extra-components/blob/6e8245736dc39758e738a8ec21d4ea8b94f50d99/led_strip/src/led_strip_rmt_dev.c)

## Devices using it

[m5stack/basic](../../../../../devices/m5stack/src/basic)
