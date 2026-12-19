# NV3041A

Novatek display controller, QSPI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)) on QSPI: 480x272, its own COLMOD values, IPS glass mounted half a turn. Runs the xiaozhi v2.6.0 firmware of the Guition JC4827W543.

## For the model

- 480x272 ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_NV3041A.hpp#L162), [Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_NV3041A.h#L7)); LovyanGFX has a dedicated QSPI start path ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_NV3041A.hpp#L196)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- COLMOD 01h = 16 bits, 00h = 18 bits follows Arduino_GFX and xiaozhi; LovyanGFX's comment says the opposite.
- LovyanGFX's trailing `32 00 00 00` inside a pixel selection lands as two pixels.
- RDDID reads 00h.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (2 with console checks, 5 with a golden picture) on 3 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [LovyanGFX: Panel_NV3041A.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_NV3041A.inl)
- [Arduino_GFX: Arduino_NV3041A.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_NV3041A.cpp)

## Devices using it (1 families, 1 variants)

[guition/jc4827w543](../../../../../devices/guition/src/jc4827w543)
