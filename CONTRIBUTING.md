# Contributing

## Build, test, run

```sh
sh scripts/fetch-rom.sh rom                      # the ESP32 mask ROM, once
cargo test --release --workspace
cargo run --release -p m5emu -- firmware.bin     # the page on http://127.0.0.1:8080
docker build -t m5emu .                          # the image, compiled from this checkout
```

A model is finished when real firmware runs on it. Without the browser:

```sh
m5emu --device fire --no-web --fast --seconds 10 --screenshot out.png firmware.bin
m5emu --script input.txt …            # timed input: `5.0 touch 108 212 1`, `2.5 serial print(1)`
m5emu --debug wifi,i2c,spi3,net …     # what the models do; `mmio` prints every register access
m5emu --log-periph …                  # the first access to each register nothing models
m5emu --dump-regs --disasm 0x400d1234,20 …   # CPU registers and a disassembly when the run ends
```

Timing is the machine's approximate mode: the upstream CPU core prices control flow, and
`crates/soc/esp32/src/cache.rs` prices loads and stores to flash and PSRAM. Every run ends with a
line of cache statistics; `--timing ideal` turns the model off, which is the first thing to try
when firmware behaves differently than expected.

## Where things go

The layout and its rules are in [CLAUDE.md](CLAUDE.md). Adding a device is described in
[devices/README.md](devices/README.md). The protocol between the page and the emulator is
documented at the top of `third_party/esp-soc/src/machine/web.rs`; the HTTP API accepts the same
messages and is described in `api/openapi.yaml`. Keep that file in step with the code: a new
message, endpoint or member of the state belongs in it.

## The upstream emulator core

The CPU, the bus and the shared Espressif peripherals come from
[esp32sim](https://github.com/joakimeriksson/esp32sim-dev) as git dependencies pinned to one
commit in the top-level `Cargo.toml`. They are used unmodified: what the classic ESP32 needs
differently is wrapped around them in `crates/soc/esp32`.

One upstream crate, `esp-soc`, had to be changed and lives in `third_party/esp-soc` together with
`upstream.patch`, its complete diff from upstream. After editing it, regenerate the patch; to
move to a newer upstream commit, follow the steps in its README. Offering these changes upstream
would remove the copy.

## Releases

CI (`.github/workflows/ci.yml`) derives the version from the latest `vX.Y.Z` tag and the
[Conventional Commits](https://www.conventionalcommits.org) subjects since it: `feat:` bumps the
minor version, `type!:` the major one, anything else the patch. A pull request builds as
`<version>-g<sha>` and is never released. A push to `main` that passes the tests creates the tag
and a release with static binaries for Linux and macOS, and pushes the multi-architecture Docker
image to `ghcr.io`. The mask ROM is built into both (`--features embed-rom`), and the version is
compiled in (`m5emu --version`).
