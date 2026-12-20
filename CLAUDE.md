# m5emu

## Layers

- A SoC crate models the chip's hardware and knows no board.
- A chip model never knows which board it is on.
- A device is parts on pins, its wiring and its description, with no protocol or interface code.
- The board kit and the page are device-neutral: never add per-device code to either.

## Modelling

- Model what the hardware does; never special-case a firmware.
- A model is done when real firmware runs on it (a proof in the device's firmware.toml passes),
  not when its unit tests pass. Firmware comes from `sh scripts/fetch-firmware.sh <device>`.
- Mark a guess in a comment and in its module's Known discrepancies.
- Take chip facts from real sources (datasheets, vendor drivers) with pinned links, not from
  memory.

## Changes

- Everything in English.
- Commit subjects follow Conventional Commits: CI derives the release version from them.
- A change to the HTTP API or the state it reports goes into `api/openapi.yaml`.
- Docs describe the current state; history is in git, plans in issues.

## Documentation size

Recommended, checked by `scripts/doclint.py`: each file has a size class by its path, counted in
characters of text (no URLs or markup). S is usually up to 1000, rarely 2000; M 2000, rarely
3000; L 3000, rarely 5000. Lines are usually up to 100 characters, rarely 200. To shrink a doc,
restructure it and remove what no reader needs; never compress wording or join lines.
