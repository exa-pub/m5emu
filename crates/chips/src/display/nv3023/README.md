# NV3023

Novatek display controller, SPI.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- Arduino_GFX defaults to 128x128 ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_NV3023.h#L9)); xiaozhi uses the `78/esp_lcd_nv3023` component ([idf_component.yml](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/idf_component.yml#L26)).
- m5emu: [mod.rs](mod.rs), a stub on the DCS panel model (RAM size from drivers, RDDID unknown).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 firmware proofs reached it (3 with console checks, 4 with a golden picture) on 3 devices, of 4 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Arduino_GFX: Arduino_NV3023.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_NV3023.cpp)

## Devices using it (5 families, 5 variants)

[magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube), [assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic) (option), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch) (option), [magiclick/magiclick_c3](../../../../../devices/magiclick/src/magiclick_c3)
