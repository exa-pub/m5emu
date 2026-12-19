# AW8737A

Awinic amplifier, analog (GPIO enable).

Modelled in m5emu: [mod.rs](mod.rs) (the enable pin, as the NS4150B's; the pulse-selected gain modes are not modelled).

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is needed beyond the enable pin.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 11 proofs on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test of the shared model ([ns4150b](../ns4150b)); none for this variant.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (4 families, 4 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch)
