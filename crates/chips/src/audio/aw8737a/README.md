# AW8737A

Awinic amplifier, analog (GPIO enable).

Modelled in m5emu: [mod.rs](mod.rs) (the enable pin, as the NS4150B's; the pulse-selected gain modes
are not modelled).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is
  needed beyond the enable pin.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 12 proofs on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([ns4150b](../ns4150b)); none for this variant.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No datasheet from the maker is linked.
