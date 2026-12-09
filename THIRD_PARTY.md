# Third-party software

m5emu itself is under the MIT license (see `LICENSE`). It includes or builds on:

| what | where | license |
| --- | --- | --- |
| esp32sim — `emu-core`, `xtensa-lx7`, `esp-periph` (git dependencies) and `esp-soc` (modified copy in `third_party/esp-soc`) | https://github.com/joakimeriksson/esp32sim-dev | MIT (`third_party/esp-soc/LICENSE`) |
| ESP32 mask ROM, `esp32_rev300_rom.elf` — built into released binaries and images, fetched by `scripts/fetch-rom.sh` for local builds | https://github.com/espressif/esp-rom-elfs | Apache-2.0 |

Register behaviour was also checked against the sources of Espressif's QEMU fork, ESP-IDF,
M5Unified and M5GFX; no code of theirs is part of this project.
