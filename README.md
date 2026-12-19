# m5emu

An emulator of ESP32-family boards — M5Stack Core2, CoreS3, StickC, Tab5, the ESP32-S3-BOX,
Waveshare's and LILYGO's displays and some 250 others. It runs **unmodified firmware** on the
real mask ROM of the ESP32, ESP32-S3, C3, C5, C6, P4 or S31 and shows the device in a web page:
screen, touch, keys, power, sensors, WiFi with internet access, Bluetooth, sound, microphone,
camera, storage.

![The emulator's page: an M5Stack Core2 running its factory firmware, with the sensors panel open](docs/screenshot.png)

## Run

A Core2 with UIFlow2, from nothing:

```sh
mkdir m5emu && cd m5emu
curl -fL -o uiflow2-core2.bin https://github.com/m5stack/uiflow-micropython/releases/download/2.5.5/uiflow-a61a294-esp32-spiram-16mb-core2-v2.5.5-20261118.bin
docker run --rm -p 127.0.0.1:8080:8080 -v "$PWD":/fw ghcr.io/exa-pub/m5emu /fw/uiflow2-core2.bin
```

Open <http://127.0.0.1:8080>. `-v "$PWD":/fw` makes the current directory visible to the emulator
as `/fw`; Ctrl-C stops it.

An M5StickC Plus — another device needs `--device`, and `--flash` keeps what the firmware writes
(settings, files) in `flash.img` between runs:

```sh
mkdir m5emu-stick && cd m5emu-stick
curl -fL -o uiflow2-stickcplus.bin https://github.com/m5stack/uiflow-micropython/releases/download/2.5.5/uiflow-a61a294-esp32-4mb-stickcplus-v2.5.5-20261118.bin
docker run --rm -p 127.0.0.1:8080:8080 -v "$PWD":/fw ghcr.io/exa-pub/m5emu --device stickc-plus --flash /fw/flash.img /fw/uiflow2-stickcplus.bin
```

Without a firmware argument the emulator starts with an empty flash: drop a firmware file on the
page. `docker run --rm ghcr.io/exa-pub/m5emu --help` prints every option, `--list-devices` the devices.

A board with a Wi-Fi co-processor (an ESP32-P4 with an ESP32-C6 on SDIO, running ESP-Hosted)
needs the co-processor's firmware too: `--coprocessor /fw/esp_hosted.bin` (an application image,
which gets ESP-Hosted's partition table in front of it, or a merged image). The two chips run in
turns; the co-processor's console lines carry a `[uart0]` prefix.

The firmware runs as native code on x86-64 hosts, and ESP32 and S3 firmware also on AArch64.
`--no-jit` interprets it instead: slower, with exactly the same results.

A run repeats exactly for the same `--seed` (the chip's random numbers) and `--epoch` (the time
the RTC and NTP start from) when the network is closed (`--no-internet`). With the host's network,
`--record FILE` keeps what it handed in, and `--replay FILE` runs the same session again without
it; both print the seed and the epoch at start, and the recording also keeps the page's and
the API's input. Tests that should not depend on the host's network can use the world's own
servers on the emulated network: 10.0.2.100 sends without end (TCP; UDP at 10 Mbit/s once it
hears from the device), 10.0.2.101 takes everything, 10.0.2.102 echoes, and 10.0.2.103 answers
`GET /N` over HTTP with N bytes.

The page has no authentication: publish the port on 127.0.0.1 as above, and reach it from another
machine through a tunnel (`ssh -L 8080:127.0.0.1:8080 host`). Browsers give the microphone only
to pages on localhost or HTTPS. The emulator answers requests addressed to `localhost` or an IP
address; to reach it by another name, start it with `--allow-host NAME`. Files the page or the
API name (a card image, a camera picture) come only from the directory given with `--files DIR`.

## Firmware

Pass a merged flash image (what M5Burner downloads and `esptool merge_bin` produces), an
application image (`firmware.bin` of PlatformIO or Arduino), or `OFFSET:FILE` pairs such as
`0x1000:bootloader.bin 0x8000:partitions.bin 0x10000:app.bin`.

| What | Where |
| --- | --- |
| UIFlow2 | <https://github.com/m5stack/uiflow-micropython/releases> — one merged `.bin` per board |
| Factory tests, UIFlow1, demos | [M5Burner](https://docs.m5stack.com/en/uiflow/m5burner/intro) downloads plain `.bin` images |
| MicroPython | <https://micropython.org/download/ESP32_GENERIC/> — pass it as `0x1000:ESP32_GENERIC-….bin` |
| Your own project | PlatformIO `.pio/build/<env>/`, ESP-IDF `build/`, Arduino IDE *Export Compiled Binary* |

## Devices

| SoC | For example (`--device`) |
| --- | --- |
| ESP32 | `core2-v1.3` (the default), `core-basic`, `fire`, `stickc-plus`, `atom-echo`, `muse-luxe` |
| ESP32-S3 | `cores3`, `cardputer`, `esp32-s3-box-3`, `t-display-s3`, `esp32-s3-touch-amoled-1.8`, `sensecap-watcher` |
| ESP32-C3 | `xmini-c3`, `esp-hi`, `magiclick-c3` |
| ESP32-C5 | `esp32-c5-touch-lcd-1.69`, `esp-spot` |
| ESP32-C6 | `esp32-c6-touch-amoled-1.8`, `esp32-c6-lcd-1.69` |
| ESP32-P4 | `tab5`, `esp32-p4-function-ev-board`, `esp32-p4-wifi6-touch-lcd-4b` (with its ESP32-C6 co-processor) |
| ESP32-S31 | `esp32-s31-function-coreboard-1`, `esp32-s31-korvo-1` |

`--list-devices` prints every device. [docs/catalog.md](docs/catalog.md) lists each with its
chips and official firmware; `sh scripts/fetch-firmware.sh core2` downloads a device's into
`firmware/`. [docs/firmware.md](docs/firmware.md) lists every image, where to get it and what it
was proven to do here.

## What is emulated

| Part | Model |
| --- | --- |
| CPU and memory | ESP32: 2 × Xtensa LX6; ESP32-S3: 2 × Xtensa LX7; C3, C5, C6: RISC-V; P4 and S31: 2 × RISC-V; mask ROM, SRAM, cache MMU, flash and PSRAM of the device's size |
| System | DPORT, interrupt matrix, TIMG and FRC timers, RTC, eFuse, reset causes |
| Timing | the CPU clock the firmware selects (the crystal at boot, then 80, 160 or 240 MHz), followed by CCOUNT, the CPU timers and the log timestamps; control flow (branches, calls, returns) costs extra cycles; loads and stores to flash and PSRAM go through a model of the 32 KiB cache and stall on a miss, internal SRAM does not |
| Buses | UART0-2, SPI with DMA (on the S3 also segmented transfers), I2C0/1 (also bit-banged), I2S0/1 with PDM, GPIO matrix |
| USB | ESP32-S3: USB Serial/JTAG, and the USB OTG controller as a device; a computer on the cable enumerates it and opens its CDC-ACM serial port, which is the console's `usb` stream (UIFlow2's REPL), or its USB video class camera, whose MJPEG frames it checks and counts on the console. As a host (ESP-IDF's USB host stack): a device the board has on the USB pins, the RNDIS 4G dongle of the Korvo-2 |
| PWM and analogue | LEDC, MCPWM, DAC, RMT transmit |
| Crypto | SHA, AES, RSA accelerators |
| WiFi | the MAC; a virtual WPA2 access point `M5EMU` / `m5emu-wifi` with DHCP, DNS and NAT to the host's network |
| Bluetooth | the ESP32's BLE and BR/EDR controller on the world's air: BLE peers and a central; a phone (`bt inquire`, `bt connect`, `bt spp`, `bt send TEXT`, `bt play tone HZ`) that pairs with a PIN, opens a serial port and streams SBC audio over A2DP |
| Chips | displays (SPI, i80, RGB, QSPI, MIPI-DSI, e-paper), touch, power, motion, clocks, codecs, cameras, IO expanders, sensors, SD cards, LEDs, modems: the list is in [docs/catalog.md](docs/catalog.md#chips) |
| Sound | I2S, PWM and DAC output to the browser; the browser's microphone as the device's |

Not emulated: Bluetooth Classic with the ESP32 as the master (inquiry, page, SSP, sniff, SCO), BLE encryption (pairing) on the chips' own controllers, RMT receive, PCNT, ULP, flash encryption and secure boot, the analogue
microphone of M5GO and Fire, MPU9250 and SH200Q, inbound connections to the device. The ESP32-C5
has WiFi and BLE (its own controller as the C6's) but no 802.15.4 or timing model.

Known discrepancies are listed in the README of the module they concern.

## Scripting

Everything the page does is also available over HTTP. The API is described in
[api/openapi.yaml](api/openapi.yaml), which a running emulator also serves at `/api/openapi.yaml`.

```sh
curl http://127.0.0.1:8080/api/state
curl http://127.0.0.1:8080/api/device
curl -o screen.bmp http://127.0.0.1:8080/api/screenshot.bmp
curl -d '{"t":"touch","x":160,"y":120,"down":1}' http://127.0.0.1:8080/api/command
curl -d '{"t":"board","cmd":{"t":"key","name":"power","down":true}}' http://127.0.0.1:8080/api/command
curl --data-binary @firmware.bin http://127.0.0.1:8080/api/firmware
```

A command the emulator cannot apply is answered with an error and the reason.

Development and releases: [CONTRIBUTING.md](CONTRIBUTING.md). Licences: [THIRD_PARTY.md](THIRD_PARTY.md).
