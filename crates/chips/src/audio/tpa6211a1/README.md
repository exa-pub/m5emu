# TPA6211A1

Texas Instruments amplifier, analog.

## For the model

- Analog amplifier with a GPIO enable at most: nothing for firmware to talk to. m5emu: [mod.rs](mod.rs), the SHUTDOWN pin on the speaker path (gain 0 dB, a guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 1 firmware proof (1 with console checks, 0 with a golden picture) on 1 device that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tpa6211a1.pdf)

## Devices using it (1 families, 1 variants)

[nabucasa/home_assistant_voice_pe](../../../../../devices/nabucasa/src/home_assistant_voice_pe)
