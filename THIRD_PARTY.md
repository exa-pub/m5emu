# Third-party software

m5emu itself is under the MIT license (see `LICENSE`). It includes or builds on:

| what | where | license |
| --- | --- | --- |
| esp32sim — the crates in `crates/core` (`emu-core`, `xtensa-lx7`, `riscv-rv32`, `esp-periph`, `esp-soc`) and `crates/soc/esp32s3`, `esp32c3`, `esp32c6`, taken over at commit `2f9443a90a8cfbd81764af7fdabcbd8d33eaf283` and changed here since (`esp-soc` already carried this project's changes then) | https://github.com/joakimeriksson/esp32sim-dev | MIT, Copyright (c) 2026 Joakim Eriksson and Alice; the licence is in each of those crates (`LICENSE`) |
| ESP32, ESP32-S3, C3, C5, C6, P4 and S31 mask ROMs (`*_rom.elf`) — built into released binaries and images, fetched by `scripts/fetch-rom.sh` for local builds | https://github.com/espressif/esp-rom-elfs | Apache-2.0 |
| Recorded wake words `tests/audio/hilexin.wav`, `xiaoaitongxue.wav`, unchanged — used by the regression suite only | https://github.com/espressif/esp-skainet (`tools/generate_audio_file/`) | ESPRESSIF MIT License |

Register behaviour was also checked against the sources of Espressif's QEMU fork, ESP-IDF,
M5Unified and M5GFX; no code of theirs is part of this project.
