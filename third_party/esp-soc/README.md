# esp-soc (vendored, modified)

This directory is the `esp-soc` crate of [esp32sim](https://github.com/joakimeriksson/esp32sim-dev)
(MIT, see `LICENSE`) at commit `2f9443a90a8cfbd81764af7fdabcbd8d33eaf283`, with our changes on top.
It is the only part of esp32sim kept in this repository: `emu-core`, `xtensa-lx7` and `esp-periph`
are used unmodified, as git dependencies pinned to the same commit (see the top-level `Cargo.toml`).

`upstream.patch` is the complete difference from upstream (`diff -ruN` of the crate directory),
so the changes can be reviewed, rebased onto a newer upstream, or offered there:

| file | what changed |
| --- | --- |
| `src/board.rs` | `BoardModel` gained what a web-controlled board needs: `spi_exchange` (a transaction with its phases), `host_command` / `host_blob` / `host_blob_get` / `host_state` / `host_info`, `powered`, `pwm_changed`, `speaker_pin` |
| `src/soc.rs` | `SocBus` gained `take_audio`, `mic_input`, `flash_image`, `wifi_state` |
| `src/machine.rs` | `Host` (pause, power, flashing requests from the page; the emulator's log and version) |
| `src/machine/web.rs` | rewritten: the WebSocket protocol of this project's page (see the comment at its top) |
| `src/web.rs` | HTTP API (`/api/state`, `/api/command`, `/api/firmware`, `/api/sd`, `/api/screenshot.bmp`), embedded assets, binding to an address |
| `tests/parsers.rs` | one test skips when upstream's fixture file is not there |

To move to a newer upstream commit: check that commit out, copy its `esp-soc/` here, apply
`upstream.patch` (`patch -p1 < upstream.patch` from the directory above the copy), bump the `rev`
of the three git dependencies to the same commit, and regenerate the patch:

```sh
diff -ruN -x README.md -x LICENSE -x upstream.patch <upstream>/esp-soc third_party/esp-soc > upstream.patch
```
