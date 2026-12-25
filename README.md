# m5emu

An emulator of ESP32-family boards: M5Stack Core2, CoreS3, StickC, Tab5, the ESP32-S3-BOX,
Waveshare's and LILYGO's displays and some 250 others. It runs **unmodified firmware** on the
real mask ROM of the ESP32, ESP32-S3, C3, C5, C6, P4 or S31 and shows the device in a web page:
screen, touch, keys, power, sensors, WiFi with internet access, Bluetooth, sound, microphone,
camera, storage.

![The emulator's page: an M5Stack Core2 running its factory firmware, with the sensors panel open](docs/screenshot.png)

## Run

A Core2 with UIFlow2:

```sh
curl -fLO https://github.com/m5stack/uiflow-micropython/releases/download/2.5.5/uiflow-a61a294-esp32-spiram-16mb-core2-v2.5.5-20261118.bin
docker run --rm -p 127.0.0.1:8080:8080 -v "$PWD":/fw ghcr.io/exa-pub/m5emu /fw/uiflow-a61a294-esp32-spiram-16mb-core2-v2.5.5-20261118.bin
```

Open <http://127.0.0.1:8080>; Ctrl-C stops it. Without a firmware argument, drop a firmware file
on the page. The page has no authentication: keep the port on 127.0.0.1 and reach it from
elsewhere through a tunnel (`ssh -L 8080:127.0.0.1:8080 host`), since browsers give the
microphone only to pages on localhost or HTTPS.

## Options

The most useful ones; `m5emu --help` lists every option, script command and variable.

| Option | |
| --- | --- |
| `--device ID` | another device (default `core2-v1.3`); `--list-devices` lists them |
| `--flash FILE` | keep what the firmware writes (settings, files) between runs |
| `--serial-port N` | the board's USB serial port at `rfc2217://127.0.0.1:N`, for `esptool` and `pyserial` |
| `--coprocessor FILE` | the Wi-Fi co-processor's firmware of a P4 board |
| `--no-web --seconds N --screenshot F.png` | a headless run that ends with a picture |
| `--script FILE` | timed input: touch, keys, serial lines, sound, Bluetooth |
| `--seed N --epoch S --no-internet` | a run that repeats exactly |
| `--files DIR` | where card images and camera pictures named by the page may come from |
| `--no-jit` | interpret instead of compiling to native code (x86-64; ESP32 and S3 also AArch64): slower, same results |

Firmware is a merged flash image (what M5Burner and `esptool merge_bin` write), an application
image (PlatformIO's `.pio/build/<env>/firmware.bin`, Arduino's *Export Compiled Binary*), or
`OFFSET:FILE` pairs such as `0x1000:bootloader.bin 0x8000:partitions.bin 0x10000:app.bin`.

## Devices and firmware

[docs/catalog.md](docs/catalog.md) lists every device with its chips;
[docs/firmware.md](docs/firmware.md) every firmware image, where to get it and what it was proven
to do here. `sh scripts/fetch-firmware.sh core2` downloads a device's official firmware.

Everything the page does is also an HTTP API, described in [api/openapi.yaml](api/openapi.yaml).

## Limitations

Each module lists its own under *Known discrepancies*. The ones most likely to matter:

- Caches are not storage: firmware that forgets cache maintenance around DMA works here and fails
  on silicon ([emu-core](crates/core/emu-core/README.md#known-discrepancies)).
- Timing is an estimate from cache and clock models, not a measurement
  ([ESP32-S3](crates/soc/esp32s3/README.md#known-discrepancies)).
- Registers no model handles answer from Espressif's register descriptions, and nothing behind
  them acts; PCNT, ULP, RMT receive and flash encryption are not modelled
  ([esp-periph](crates/core/esp-periph/README.md#known-discrepancies)).
- The radio link, the access points and the NAT to the host are models with guessed parameters
  ([world](crates/world/README.md#known-discrepancies)).

[How it works](docs/architecture.md) · [Contributing](CONTRIBUTING.md) ·
[Licences](THIRD_PARTY.md)
