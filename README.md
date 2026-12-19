# m5emu

An emulator of ESP32 boards — M5Stack Core2, CoreS3, Basic, Gray, M5GO, Fire, M5StickC. It runs
**unmodified firmware** on the real mask ROM of the ESP32 or ESP32-S3 and shows the device in a web page: screen,
touch, keys, power, sensors, WiFi with internet access, sound, microphone, storage.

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
to pages on localhost or HTTPS.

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

| `--device` | Device | On the board | Runs |
| --- | --- | --- | --- |
| `core2-v1.3` (default) | Core2 v1.3 | AXP192, BMI270, FT6336U, BM8563, ILI9342C, microSD, I2S speaker, PDM microphone | factory test, UIFlow2, MicroPython with WiFi and HTTPS |
| `core2-v1.1` | Core2 v1.1 | AXP2101 + INA3221, MPU6886 | UIFlow2 |
| `core2-v1.0` | Core2 v1.0 | AXP192, MPU6886 | not tried |
| `core-basic` | Basic | IP5306, ILI9342C, microSD, three keys, speaker on the DAC | UIFlow2, factory test |
| `core-gray` | Gray | Basic + MPU6886 | not tried |
| `m5go` | M5GO | Gray + 10 SK6812 LEDs | UIFlow1 |
| `fire` | Fire | M5GO + 8 MB PSRAM | UIFlow2 |
| `stickc-plus` | M5StickC Plus | ESP32-PICO-D4, AXP192, MPU6886, BM8563, ST7789V2, PDM microphone, buzzer | UIFlow2, MicroPython |
| `stickc` | M5StickC | the same with an ST7735S, no buzzer | UIFlow2 |
| `cores3` | CoreS3 | ESP32-S3, AXP2101, AW9523B, BMI270, FT6336U, BM8563, ILI9342C, microSD, ES7210 microphones, AW88298 speaker, GC0308 camera, BMM150, LTR-553 | UIFlow2 with its REPL on USB, UserDemo, xiaozhi |
| `cores3-se` | CoreS3 SE | the CoreS3 without camera, IMU, magnetometer and light sensor | UserDemo |
| `atoms3-echo-base` | AtomS3 on the Atomic Echo Base | ESP32-S3FN8, GC9107 128 × 128 pressed as a key, MPU6886, ES8311 + NS4150B, PI4IOE5V6408 | UserDemo, xiaozhi |
| `atom-echos3r` | Atom EchoS3R (VoiceS3R) | ESP32-S3-PICO-1-N8R8, ES8311 + NS4150B, key, IR LED | xiaozhi |
| `cardputer` | Cardputer | M5Stamp-S3, ST7789V2 240 × 135, 56-key keyboard on a 74HC138, NS4168, PDM microphone, microSD | UIFlow2, xiaozhi |
| `sticks3` | StickS3 | ESP32-S3-PICO-1-N8R8, ST7789P3 135 × 240, ES8311 + AW8737A, BMI270, M5PM1 (stub) | UIFlow2, xiaozhi |
| `atom-echo` | ATOM Echo (Atom Voice) | ESP32-PICO-D4, NS4168, SPM1423 PDM microphone, SK6812, key, IR LED | ESPHome voice assistant |
| `atoms3r-echo-base` | AtomS3R on the Atomic Echo Base | ESP32-S3-PICO-1-N8R8, ST7735S (or GC9107) 128 × 128, BMI270, LP5562 backlight, ES8311 + NS4150B | UserDemo, xiaozhi |
| `esp32-p4-function-ev-board` | Espressif ESP32-P4-Function-EV-Board | ESP32-P4 (before v3), 32 MB PSRAM; panel, touch, codec and the C6 not yet | xiaozhi through its start, then it stops at the C6 link |
| `esp32-p4x-function-ev-board` | the same with v3 silicon | ESP32-P4 v3 | the ROM; the bootloader resets in a loop |
| `esp32-s3-box-3` | Espressif ESP32-S3-BOX-3 | ESP32-S3 with 16 MB octal PSRAM, ILI9342C, GT911 touch with the home key, ES8311 + NS4150 speaker, ES7210 microphones behind the mute flip-flop, ICM-42607-P | factory demo, xiaozhi |
| `esp32-s3-box-3-tt21100` | the same with the TT21100 of the first batches | TT21100 touch with the home key | factory demo |
| `esp32-s3-box` | Espressif ESP32-S3-BOX | the BOX-3's parts with 8 MB PSRAM and a TT21100 | factory demo |
| `esp32-s3-box-lite` | Espressif ESP32-S3-BOX-Lite | ESP32-S3, ST7789V turned landscape, ES8156 + NS4150 speaker, ES7243E microphones, three keys on an ADC ladder | factory demo |
| `esp32-s3-eye` | ESP32-S3-EYE | ESP32-S3, ST7789 240 × 240, OV2640 camera, I2S microphone, four keys on an ADC ladder (QMA7981 and SDMMC card not yet) | ESP-WHO default firmware: the camera picture on the LCD |
| `esp32-s3-korvo-2` | ESP32-S3-Korvo-2 V3 with its LCD board | ESP32-S3, ES8311 + NS4150, ES7210, TCA9554 holding the LCD's select, reset and backlight, TT21100, six keys on an ADC ladder | esp-brookesia chatbot |
| `esp32-s3-lcd-ev-board`, `-v1.4` | ESP32-S3-LCD-EV-Board with sub board 2 (main board v1.5, v1.4) | ESP32-S3, GC9503CV 480 × 480 RGB panel configured through a TCA9554, FT5x06, ES8311 + NS4150, ES7210 | LVGL demos, xiaozhi |
| `esp32-c5-touch-lcd-1.69` | Waveshare ESP32-C5-Touch-LCD-1.69 | ESP32-C5 with 8 MB PSRAM, ST7789V2 240 × 280, CST816S, TCA9554, BQ27220, PCF85063A, QMI8658, ES8311 | xiaozhi to its UI (WiFi configuration mode, soft-AP on the air) |
| `t-cameraplus-s3`, `-v1.2` | LILYGO T-CameraPlus-S3 V1.0-V1.1, V1.2 | ESP32-S3, ST7789V 240 × 240, CST816, SY6970, OV2640, MAX98357A, I2S or PDM microphone, microSD | factory LVGL UI, xiaozhi |
| `atk-dnesp32s3-box` | Alientek ATK-DNESP32S3-BOX V1.1 | ESP32-S3, ST7789V 320 × 240 on an 8-bit i80 bus, ES8311, XL9555 with the backlight, amplifier and two keys | xiaozhi |
| `t-display-s3`, `t-display-s3-touch` | LILYGO T-Display-S3 (no touch, touch) | ESP32-S3, ST7789V 170 × 320 on an 8-bit i80 bus, two keys, CST816 on the touch version | factory test, LVGL widgets demo |
| `t-display-s3-pro-mvsrlora` | LILYGO T-Display-S3-Pro MVSR LoRa | ESP32-S3, ST7796U 222 × 480, CST226SE, SY6970, PCF85063A, LTR-553, MAX98357A, PDM microphone, microSD | factory test, xiaozhi |
| `unihiker-k10` | DFRobot UNIHIKER K10 | ESP32-S3, ILI9341 240 × 320, XL9535, ES7243E, NS4168, GC2145, SC7A20H, LTR-303ALS, AHT20, 3 WS2812, microSD | xiaozhi |
| `jc4827w543`, `jc4827w543n` | Guition JC4827W543 (capacitive, no touch) | ESP32-S3, NV3041A 480 × 272 on QSPI, GT911, NS4168, microSD | stock LVGL demo, xiaozhi |
| `spotpear-tv` | Spotpear ESP32-S3 3.5" LCD TV | ESP32-S3, ST7796S 480 × 320 (landscape), GT911, ES8311, ES7210, OV5640 | factory xiaozhi build |
| `sp-esp32-s3-1.28-box`, `sp-esp32-s3-1.54-muma` | Spotpear 1.28" round Box, 1.54" MUMA | ESP32-S3, GC9A01 or ST7789 240 × 240, CST816D, ES8311, WS2812 | xiaozhi, vendor clocks |
| `muse-luxe` | RaspiAudio Muse Luxe | ESP32-WROVER, ES8388, IP5306, WS2812, three keys, no display | ESPHome |
| `muse-proto` | RaspiAudio Muse Proto | ESP32-WROVER, MAX98357A, I2S microphone, WS2812, button, no display | ESPHome (its button crashes it, see the family README) |
| `freenove-media-kit-1.14` | Freenove Media Kit for ESP32-S3, 1.14" board | ESP32-S3, ST7789 135 × 240, I2S microphone and amplifier, five-way switch, WS2812, camera | LVGL demo |

"Runs" lists the unmodified firmware that boots to its user interface. The official firmware of
each device is listed in [docs/catalog.md](docs/catalog.md); `sh scripts/fetch-firmware.sh core2`
downloads a device's into `firmware/`.
[docs/firmware.md](docs/firmware.md) lists every image, where to get it and what it was proven to do here.

## What is emulated

| Part | Model |
| --- | --- |
| CPU and memory | ESP32: 2 × Xtensa LX6; ESP32-S3: 2 × Xtensa LX7; mask ROM, SRAM, cache MMU, flash and PSRAM of the device's size |
| System | DPORT, interrupt matrix, TIMG and FRC timers, RTC, eFuse, reset causes |
| Timing | the CPU clock the firmware selects (the crystal at boot, then 80, 160 or 240 MHz), followed by CCOUNT, the CPU timers and the log timestamps; control flow (branches, calls, returns) costs extra cycles; loads and stores to flash and PSRAM go through a model of the 32 KiB cache and stall on a miss, internal SRAM does not |
| Buses | UART0-2, SPI with DMA (on the S3 also segmented transfers), I2C0/1 (also bit-banged), I2S0/1 with PDM, GPIO matrix |
| USB | ESP32-S3: USB Serial/JTAG, and the USB OTG controller as a device; a computer on the cable enumerates it and opens its CDC-ACM serial port, which is the console's `usb` stream (UIFlow2's REPL), or its USB video class camera, whose MJPEG frames it checks and counts on the console. As a host (ESP-IDF's USB host stack): a device the board has on the USB pins, the RNDIS 4G dongle of the Korvo-2 |
| PWM and analogue | LEDC, MCPWM, DAC, RMT transmit |
| Crypto | SHA, AES, RSA accelerators |
| WiFi | the MAC; a virtual WPA2 access point `M5EMU` / `m5emu-wifi` with DHCP, DNS and NAT to the host's network |
| Bluetooth | the ESP32's BLE and BR/EDR controller on the world's air: BLE peers and a central; a phone (`bt inquire`, `bt connect`, `bt spp`, `bt send TEXT`, `bt play tone HZ`) that pairs with a PIN, opens a serial port and streams SBC audio over A2DP |
| Displays | ILI9342C / E, ST7789V2, ST7735S, including the ID read-back drivers detect them by |
| Chips | AXP192, AXP2101, IP5306, INA3221, AW9523B, FT6336U, GT911, BMI270, MPU6886, ICM-42607-P, BM8563, ES8311, ES7210, SD card, SK6812 |
| Sound | I2S, PWM and DAC output to the browser; the browser's microphone as the device's |

Not emulated: Bluetooth Classic with the ESP32 as the master (inquiry, page, SSP, sniff, SCO), BLE encryption (pairing) on the chips' own controllers, RMT receive, PCNT, ULP, cards on the SD/MMC host (its slot is empty), flash encryption and secure boot, the analogue
microphone of M5GO and Fire, MPU9250 and SH200Q, inbound connections to the device; on the
CoreS3 its camera, light sensor, magnetometer, amplifier and microphones (they do not answer on
the bus). The ESP32-C3 and C6 can be built but no device uses them yet. The ESP32-C5 has WiFi and BLE (its own
controller as the C6's) but no 802.15.4 or timing model.

Known discrepancies:

- A co-processor's flash gets ESP-Hosted's `partitions_eh_cp_ota_4m.csv` table in front of an
  application image and starts it without a bootloader; its MAC is the main chip's with the top
  bit of the last byte flipped; it runs 100 µs at a time in turns with the main chip, so its
  answers on SDIO come up to that late. All guesses.
- ESP32-C6 and C5 BLE: the chips' own controllers run on a reverse-engineered baseband model;
  active scanning, the central role, encryption, LE Coded and per-packet interrupts are not
  modelled, and several of its write-backs are guesses (listed in
  [crates/soc/esp32c6/README.md](crates/soc/esp32c6/README.md)). The world's central answers an
  extended advertiser without checking its AUX_CONNECT_RSP.
- ESP32-C5 BLE: the controller's microsecond clock and the modem LP timer it sleeps by are read
  off the controller's polling loops; their units (1 µs, 100 kHz) and how the LP timer reports
  an edge or a target are guesses. The C6's LP timer is taken to be the same block with its arm
  register one word further, as its controller writes it. On the WTP4C5MP07S the touch panel is taken to report both
  axes reversed against the glass, which the vendor image corrects.
- ESP32 analog bus (ANA, the ROM's `rom_i2c_*`): registers keep what is written; unwritten ones
  read 0, on host 1 FFh (what the block answered before); the APLL ends its calibration at once
  and its frequency follows the coefficients with a 40 MHz crystal, whether or not it is powered.
- ESP32 I2S: the transmit DMA takes a FIFO's worth (256 bytes) when the transmitter starts, so a
  descriptor's OUT_EOF leads its last frame on the line by that much; when the DMA fetches is not
  documented.
- ESP32 I2S receive from a TDM source (an ES7210 in TDM): the slots fill 32-bit words two at a
  time, the earlier in the upper half, right channel first in memory — derived from the
  ESP32-Korvo's firmware, not from the TRM. Echo references (`Board::with_audio_reference`): the
  wired codec input hears the first output of the codec on the speaker line (before any amplifier
  after it), frame for frame, through the input's gain; the boards' dividers, filters and any delay
  are not modelled, and where a board sums both channels into the reference (the
  ESP32-S3-Touch-LCD-7C) the left one stands for the sum. A chip that both plays and records (an
  ES8311) hears its own playback through its internal loopback the same way. Boards without a
  published schematic are wired as their xiaozhi configuration reads the reference (unverified,
  said in their READMEs).
- ESP32-S3 LCD_CAM: an always-out i80 data phase on a GDMA descriptor ring (the HUB75 drivers)
  streams at the pixel clock in steps of at least 512 words, so its descriptor interrupts come
  up to a step late, and with the channel stopped the lines are taken to hold. A HUB75 panel is
  shown as one refresh's light per LED against its row's time, in sRGB; the FM6126A's registers
  do not change it. The octal flash of `flash = "octal"` devices answers MXIC's OPI commands;
  the Waveshare ESP32-S3-RGB-Matrix's part (C2 80 39) is a guess.
- The EK79007 shows the picture once out of sleep without DISPON, because its driver never
  sends one; whether the controller needs it is not documented.
- HI8561 touch half: LILYGO's drivers check only the ready word, the section counts' bounds and
  the coordinate report's address (0x20011120); where the other sections lie, their lengths, the
  channel counts, the scan rate (10 ms), the pressure byte and the ATTN pulse are guesses, and
  gestures are not reported. On the T-Display-P4 the C6's enable reads high while the XL9535's
  IO14 is an input (the schematic's R26/C59 taken as a pull-up).
- P4 LEDC: a gamma fade loads its start duty at the first timer overflow after DUTY_START and
  steps from there; when the hardware loads it is not documented.
- ESP32-S31: counted at 320 MHz; its ADC reads 0 (no pad voltage), the APLL as the LCD clock is
  taken at 160 MHz; the Korvo-1's GT1151 answers at 0x14 from power-on (its address strap is a
  guess: no reset or interrupt line reaches it); its Wi-Fi MAC is the C5's with the register offsets of the S31's
  library, where one shift (from +0xCA0) is a guess, and inserts the HT Control field of a +HTC
  frame as the C5's does (not checked on the S31); BLE and 802.15.4 are not modelled.
- The PHY calibrations of the C6 and C5 that wait on the modem block (`+0x418`, `+0x808..0x814`)
  are answered as done at once and their results read zero; what they measure is not documented.
- Cellular modems (the ML307R, the NT26K, the RNDIS 4G dongle): answers and registration are
  immediate, the signal and operator fixed, the identities made up; the dongle's VID:PID is from
  Espressif's example log, its data connection's MTU (1400 bytes, to which it clamps the MSS of
  TCP SYNs) and link speed are guesses, and where its VBUS comes from on the Korvo-2 is not
  documented; the ML307R's own TLS is not modelled, so an HTTPS
  request or TLS socket through it fails its handshake (the NT26K carries the SoC's own TLS); a
  modem network's NAT to the host is not recorded by `--record`.
- `--record` keeps what the page and the API send in, but not the Ethernet relay's frames; a
  replay needs the page server on (the default), as the recording had, and ignores input from it.
- WiFi: the link to the access point is fixed (`--wifi ...,rssi=-40,rate=54`); the rate the
  station transmits at is not decoded from its registers and is taken to be the link's for
  unicast data and 1 Mbit/s for the rest. The contention window does not grow on retries, and
  the receiver's noise figure (7 dB, a -94 dBm noise floor) is a guess.
- WiFi: when the ESP32's receive ring has room for only part of an A-MPDU, the station
  acknowledges the part it took (a partial BlockAck); whether the MAC does that, and whether it
  has a FIFO that absorbs a frame or two, is not known. The access point declines block-ack
  agreements the station asks for, so the station never sends A-MPDUs; it queues without limit.
- WiFi access point profiles:
  - `openwrt-ath9k` runs Minstrel-HT, ath9k's retries and its block-ack window as Linux v6.12
    has them, but leaves out the short-preamble CCK rates, draws Minstrel's sample table from the
    seed, and takes the station to answer every RTS (the ESP32 does, even with a full ring).
  - The vendor ones (`openwrt-mt7915`, `consumer-broadcom`, `enterprise`) are guesses
    throughout: rate stepping, retries, queue size, packet lifetime.
  - `keenetic-kn1011` (also `bench`) takes the tries and the rate table from what mt76 shows of
    the MT7915. Its firmware's rate stepping, queue and lifetime are guesses, and its rate table
    is not what MicroStation's capture of the real router shows: in a stalled receive ring the
    router fell through MCS 0 to single frames at 6 and 1 Mbit/s and sent a frame at most about
    15 times, the profile stays at 39-52 Mbit/s and sends a subframe up to 24 times (see
    docs/world.md, "The stall experiment").
- WiFi 802.11ax and 5 GHz: HE SU only, 20 MHz, one stream, no packet extension; no OFDMA, TWT
  or BSS coloring (no firmware here sets them up). An HE access point (`openwrt-mt7915`)
  sends to an HE station at the 0.8 µs guard interval, and its HE Capabilities are mt76's for
  an MT7915 without PPE thresholds; the HT Control field the C5's MAC inserts is sent empty. In
  5 GHz the 6 µs signal extension of 2.4 GHz is still counted.
- WiFi radio medium (`world` commands): the receiver's noise figure, the wall materials, the
  adjacent-channel rejection, the shape of the error curve around each rate's sensitivity and
  the station's 7 transmit tries are guesses; both ends send at 20 dBm. Out of range, the ESP32
  learns that its frames go unacknowledged and drops the connection after its beacon timeout
  (reason 200).
- WiFi with several access points: the channel the station listens on is taken from its last
  probe request or from the access point it addresses, because the radio's tuning registers are
  not decoded (the ESP32-C5's are: its PHY's carrier frequency in the baseband). 802.11r is FT-PSK over the air only (no FT over the DS, no FT-EAP or SAE), with
  each access point deriving the keys from the passphrase itself.
- ESP32 Bluetooth core (0x3FF71000), read off the mask ROM's link layers and ESP-IDF's controller
  library, with these guesses: a register clock sample (SLOTCLK bit 31) and the resets complete at
  once; the BLE half counts the same clock as the BR/EDR half; the gross timer counts 16-slot
  units; in deep sleep the native clock keeps counting and the software's correction on waking
  is not applied; the low-power clock ignores the divider's fractional part; an event table
  entry runs at the start of its slot (a connection event FCNTOFFSET µs into it) and is marked
  done (status 2) after it; advertising PDUs follow each other ADVTIM µs apart and the event ends
  150 µs after the last one's receive window; a scan hops 37, 38, 39 from window to window; the RX
  interrupt comes every CS+4[15:12] PDUs and CS+0x54 counts the event's PDUs; a receive
  descriptor's RSSI is in dBm. In a connection the core takes a PDU's time 40 µs after its first
  bit, opens a slave's window 33 µs after the event's start, sets MD when the transmit descriptor
  links to another one not yet done, and as an initiator moves WINOFFSET on by the 1.25 ms units
  from the event's start to the CONNECT_IND's end, rounded up; an initiator under filter policy 1
  (the accept list) answers nobody. The world sends the device no SCAN_REQ, so it does not answer
  scans. BR/EDR: the clock interrupt comes once a slot; a frame ends (its interrupt) on the slot
  boundary after its last packet; a slave listens BITOFF µs into its native slot, the receive
  window centred there; the core fills the native clock into the inquiry response's FHS; an event
  table entry is taken when its frame starts and marked skipped (SKET) when the radio is busy; the
  RX interrupt follows TXRXCNTL's RXTHR as on RivieraWaves' 10.x core; the link's ARQ state is
  kept by the model. The world's phone does not hop, applies no E0 encryption, and loses packets
  by the BLE 1M error curve.
- GPIO: a pin's level-triggered interrupt shows in GPIO_STATUS and PCPU_INT for as long as its
  level holds, and clearing it there has no effect meanwhile (a guess).
- I2C on the ESP32-S3, C3, C5, C6, P4 and S31: a command list completes after its time on the
  wire, 9 SCL periods a byte and one for each start and stop, the period read from the SCL
  low, high and wait-high registers at the 40 MHz XTAL and CLK_CONF's divider. Clock
  stretching, the setup and hold times and the glitch filter are not counted, and on the C6, C5
  and P4, whose divider sits in the clock controller, it is taken to be 1 (what IDF sets for
  buses from 40 kHz up). The classic ESP32's controller still completes at once.
- Every device boots the revision 3 ROM, although the ESP32-PICO-D4 of the M5StickC is revision 1.
- A CPU core leaves reset with its FPU enabled (CPENABLE = 1), on the ESP32 and the ESP32-S3. This
  is inferred from firmware built on esp-hal, which uses the FPU registers in every interrupt
  without enabling it, and from Arduino firmware that uses the FPU in global constructors before
  FreeRTOS runs (LilyGO's T-CameraPlus-S3 factory image); both run on the chip. The register's
  reset value was not read off hardware.
- Timing is an estimate, not a measurement: the cost of a cache miss is derived from the SPI clock
  and read mode the firmware programs, and both CPUs share one cache model and wait for each
  other's misses. On the ESP32 instruction fetch from flash is treated as always cached; on the
  ESP32-S3 the ICache is modelled, the DCache is taken to have 8 ways, cache maintenance
  (invalidate, write-back) leaves the models' contents alone, and misses do not queue behind each
  other or behind DMA. `--timing ideal` switches all of it off (one cycle per instruction, all
  memory equally fast).
- The CPU runs at the clock the firmware selects (crystal, PLL at 80/160/240 MHz, RC_FAST, with
  the divider), but the APB clock is taken to be 80 MHz whatever the CPU runs from: on the real
  chip it follows the crystal while the CPU does, so timers and UARTs clocked by APB run fast
  during the ROM's short phase on the crystal. An ESP32 CPU on the APLL is taken to run at 80 MHz.
- ESP32-S3: LEDC fades are not modelled: a pin whose duty is faded carries no PWM signal for the
  board.
- Microphones and speakers: the page's microphone is the sound the board's microphones hear; on
  the CoreS3 it comes through the ES7210 at the gain firmware programs, taken to be unchanged at
  30 dB (the level the reference driver sets). Codecs follow the SoC's I2S clocks whatever their
  own dividers say, and the AW88298 plays the left channel. The reset values of both chips are
  guesses. A codec put on a data line through its `AudioChip` path hears the same sound on both
  microphone inputs, and its echo reference (the chip's own playback fed back) carries silence.
- GP-SPI with DMA_TX_ENA and no GDMA out-link to read (IDF's full-duplex reads without a
  transmit buffer): the transaction completes with zeros on MOSI and OUTFIFO_EMPTY_ERR raised;
  the TRM's note on that bit says a master stops instead (guess from firmware that works on the
  SenseCAP Watcher).
- The S3's GP-SPI idle clock level reaches the pads only when CMD.UPDATE applies it (as
  LovyanGFX uses it to clock a read's dummy bit); that the level waits for UPDATE is a guess.
- ESP32-S3 USB OTG: device mode in slave and buffer-DMA mode, host mode in scatter/gather DMA
  mode (as ESP-IDF's host stack uses it; no isochronous, split or low-speed transactions; a
  NAKed transaction waits for the next frame, HFNUM.FrRem reads 0); the computer on the cable binds CDC-ACM and the video class (MJPEG only) and
  nothing else yet (no HID, no mass storage). The incomplete-isochronous interrupts are never
  raised. The eFuse that selects the transceiver is taken as not burnt. While the connector
  belongs to the OTG controller, what firmware writes to USB Serial/JTAG is dropped rather than
  left to fill its FIFO. Guesses, the registers being undocumented: a SETUP makes EP0 NAK in both
  directions until software re-arms it, a core soft reset keeps only GUSBCFG, the FIFO size
  registers leave reset at the full 256 words, and an isochronous IN endpoint with nothing to
  send in a frame answers with a zero-length packet.
- ESP32-P4: core 1 runs the ROM from reset instead of being held; the strapping value and the
  eFuse PSRAM capacity codes, the LP ADC's voltage-to-code curve (the C6's) and that the ISP takes
  a gamma or camera update at once are guesses; only its UARTs (of all chips) take their time on
  the line; see [crates/soc/esp32p4/README.md](crates/soc/esp32p4/README.md). The OV02C10's
  power-on window and orientation are guesses
  ([crates/chips/src/camera/ov02c10](crates/chips/src/camera/ov02c10/README.md)).
- ESP32-C5: the strapping value (0x18, SPI boot), the SPLL and FOSC frequencies PCR reports,
  that an edge-triggered CLIC interrupt stays pending until software clears it, and that the
  PHY's channel switch reports done at once are guesses; see
  [crates/soc/esp32c5/README.md](crates/soc/esp32c5/README.md).
- ESP32-S3: reserved addresses of the peripheral bus (between the last register block and RTC
  FAST memory, and up to 0x6100_0000) read 0 and drop writes instead of raising an exception:
  the mask ROM polls a UART there when firmware set its console to none, and that firmware runs
  on the chip (a guess at what the bus does).
- ESP32-S3 PIE: the FFT instructions (`ee.fft.r2bf.s16[.st.incp]`, `ee.fft.ams.s16.*`,
  `ee.fft.vst.r32.decp`, `ee.bitrev`, `ee.ldxq.32` / `ee.stxq.32`) follow the TRM's pseudocode;
  their shifts are taken as arithmetic and their intermediate sums and products at full width
  before the result is cut to 16 bits, which the TRM leaves open.
- ESP32-S3-Korvo-2: its LCD board's panel is modelled as an ILI9342C (the guide says ILI9341;
  the drivers use it 320 columns wide); xiaozhi's release image is built for the ST7789 LCD board.
- A display's D/C line that firmware has not configured yet reads low (a command): xiaozhi reads
  the AtomS3 and AtomS3R panels' IDs that way and tells them apart on the devices (guess).
- Keys on a resistor ladder (ESP32-S3-BOX-Lite, EYE, Korvo-2) put the middle of the firmware's voltage window on
  the pad; the ladder's resting voltage with no key held (3.3 V) is a guess.
- ESP32-S3-BOX and BOX-3: the mute flip-flop is taken to start unmuted; the GT911's touch keys are
  read where esp-bsp reads them (0x8093), their value 1 while held; a held TT21100 button reads a
  signal of 0x0190.
- CoreS3: that the AW9523B's outputs leave reset low, and that the backlight follows DLDO1's
  voltage as on the Core2, are guesses; the display is taken to be powered whenever the board is.
- SD cards on the SD/MMC host (ESP32-S3, ESP32-P4): commands, responses and data complete at
  once, CRCs on the lines are not modelled (a width mismatch is reported as a data CRC error);
  a command no card answers reports its timeout at once and CMD_DONE after the response timeout
  at an assumed 400 kHz card clock.
  ESP32-P4 boards: the microSD's supply switches (GPIO 45 on Waveshare's, an expander line on
  LILYGO's and M5Stack's) are taken as on.
  Spotpear's AI driver board (1.28 Box, 1.54 MUMA): the microSD socket's pins (CLK 17, CMD 18,
  DAT0 21, one data line) are taken from Spotpear's SD video demo, as no pinout is published.
- Waveshare ESP32-S3 boards with an AXP2101: which outputs its factory programming starts is a
  guess made from the official firmware (ALDO1, the audio supply, on the ESP32-S3-Touch-LCD-1.83 and
  AMOLED-1.75; ALDO1, ALDO2, the AMOLED's power enable, and ALDO3, the vibration motor's supply, on the
  AMOLED-2.06);
  an amplifier's enable is taken to be pulled low while its GPIO floats.
- ESP32-S3 LCD_CAM in i80 (8080) mode: the cycles of a transaction's dummy phase are taken to
  strobe nothing a panel latches; a board's i80 bus has 8 data lines (16-bit panels are not
  modelled). The transaction's words reach the panel when it starts; TRANS_DONE follows after
  its cycles at the pixel clock.
- Alientek ATK-DNESP32S3-BOX: the XL9555's P0.5 is taken to read high at reset on the ES8311
  version (xiaozhi tells the versions apart by it) and to enable the amplifier while high.
- ESP32-S3 PSRAM: the die answers only its own line mode's ID probe (quad read-ID 9Fh, octal
  mode-register read) when the part number in the device's description says which it is (R2:
  quad; R8, R8V, R16V: octal) or its `chip.psram` does; the other probe reads all ones (a guess
  at floating lines). A description that names neither answers both.
- Battery voltage on an ADC pad (`with_battery_divider`): the pad follows the cell of the board's
  power model when the page or a script changes it and at start, not as the cell drains.
- FocalTech touch controllers (FT6336U, FT3168, FT5x06 …): after a lift-up the INT line rises
  once the host has read the report or found TD_STATUS empty (a guess).
- A panel's tearing-effect (TE) output, once TEON switches it on, pulses high for 1 ms at the
  start of every 60 Hz frame; the frame rate and pulse width are guesses.
- Interference (`world bss`, `world microwave`): another BSS is busy time with exponential
  bursts and gaps; a microwave oven leaks 0 dBm evenly over 2440-2475 MHz for half of each
  mains cycle; both are guesses for their shape.
- BLE/WiFi coexistence: the device's own arbiter decides who has the radio. The radio is taken to
  be WiFi's while the station is associated and awake (ESP-IDF's WiFi slice) and BLE's otherwise,
  except for the access point's beacons, which WiFi always receives; grants by priority within
  a slice are not modelled (guesses). `world coex ble=P` gives BLE a fixed share of each scan
  window instead. On the ESP32-S3 the MAC's TBTT interrupt comes its early time before the TBTT
  (a guess), and its TSF timers compare with the low 32 bits of the one TSF the model keeps.
- ESP32-P4 boards: the board's parts catch up with device time when one is due, at least every
  100 µs and at every read of GPIO_IN, so what an expander drives after an I2C write follows
  within 100 µs. A Goodix touch controller latches its address from the board's pull on INT when
  the firmware releases its reset without driving the line (the Tab5's pull-up is a guess).
- WiFi transmit rate: the ESP32, S3, C3, C6, C5 and S31 send each frame at the rate their library
  wrote into its PLCP1 word, once, and the library retries; an HE MCS 8 or 9 goes as HT MCS 7 (the
  world's access point is HT). The transmit result word carries the ACK's SNR as the station
  heard it, from the same path as the frame (not measured: the hardware's SNR estimate is not
  documented).
- Power save: the access point buffers for a dozing station (64 frames) and sets the TIM; the
  station's receiver is taken to be on all the time, whatever the firmware does to the radio.
- Sensors from the world (`world ambient`, `pose`, `battery`): values are sampled every 50 ms
  while they change; a microphone's sensitivity is taken as -26 dBFS at 94 dB SPL.
- BLE (`world ble` commands): peers are heard with a 1 MHz receiver's thermal noise and -97 dBm
  sensitivity; the slope of the error curve, a beacon's 0 dBm and the gap between an
  advertiser's three channels are guesses. On the S3's (and C3's) own controller, that the core
  hops 37, 38, 39 from one scan window to the next and the active-scan flag are inferred, not
  read from the ROM; in a connection, that the core listens for twice the window field is
  inferred from what the ROM does not do (its sequence numbers in TXRXCNTL, TXDESCPTR moving on
  acknowledgement, the done bit, the CSA #2 select bit and SN_ERR for a repeated PDU are the BLE
  5.0 core's registers as RivieraWaves' headers describe them); as a central, that the core
  answers only its target's connectable PDU and moves the CONNECT_IND's WinOffset on by the time
  since the event's start (rounded as software rounds) are inferred too. A PDU that acknowledges
  nothing is not flagged NESN_ERR on the S3 and C3. The world's central asks for a 30 ms interval; its clock and a
  world peripheral's run a draw of up to ±20 ppm off the device's. With `--ble` an
  extended advertising set goes on the air as the legacy PDU of its kind. With `--ble`, the
  central's link is lost only by distance (its supervision timeout, 5 s); its data are not.
- ESP32-S3: a store to the mask ROM changes nothing and raises no exception (inferred from esp-dsp,
  which rewrites the ROM's FFT table in place on every S3; the TRM does not say).
- ESP32 RMT: TX_START and MEM_RD_RST act when written and read back 0 (inferred from ESP-IDF's
  driver, which sets TX_START and never clears it).
- ESP32-S3 GP-SPI DMA: a transaction that ends inside a GDMA descriptor leaves the rest of it to
  the next; the GDMA's FIFO prefetch is not modelled, so OUT_EOF for such a descriptor rises only
  when the next transaction reads its last byte.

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

Development and releases: [CONTRIBUTING.md](CONTRIBUTING.md). Licences: [THIRD_PARTY.md](THIRD_PARTY.md).
