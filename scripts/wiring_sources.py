#!/usr/bin/env python3
"""Is the wiring true? Compare every device's `wiring` with board definitions others published.

    python3 scripts/wiring_sources.py --check             # offline: exit 1 on an unexplained difference
    python3 scripts/wiring_sources.py --report [device..] # every fact: agrees, differs, not wired
    python3 scripts/wiring_sources.py --fetch DIR         # clone the sources at their pinned commits
    python3 scripts/wiring_sources.py --extract DIR       # read them again into the extract
                                                          # (--only SOURCE: that source alone)

The sources are the board support files of independent projects: xiaozhi-esp32, arduino-esp32,
CircuitPython, Zephyr, NuttX, Meshtastic, ESPHome, Tactility, Bruce, ESP32_Display_Panel, and
the vendors' own board packages (scripts/wiring-sources.toml pins each by commit, says which of
its files describes which of our devices, and explains each accepted difference). The extract,
tests/wiring/sources.json, holds what they say in one vocabulary: a role (`i2c.sda`, `lcd.dc`,
`amp.enable`, `addr`), a value and the name the source gives it. The check needs neither the
network nor the sources: it reads the extract and the device.toml files.

A fact is compared only where our wiring has the role at all; a pin the source names and we do
not wire is listed by --report as `not wired`. A role may have several pins (two I2C buses): a
source's value must be one of ours. An `accept` entry names a difference by device, source, role
and value, with its reason; an entry that no longer matches a difference is an error too.

A touch panel's axes are the fact `touch.map`: the size and the swap and mirror flags firmware
gives esp_lcd_touch. The page's corners go through our `size` and `mount` and back through it,
and must come out where they were. Where a source's picture lies turned on the glass, its map
entry says by how many quarter turns clockwise (`turned`).

A codec's supply is the fact `rail`: the switchable regulator of an AXP2101 that the net list of a
schematic leads its supply pin to, both by pin number (the text of a page is no evidence: a net's
label lies between the rows of two pins). It must be the part's `analog_supply` or `supply`.
"""
import argparse
import ast
import collections
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import tomllib
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pinshare  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
MAP = ROOT / "scripts/wiring-sources.toml"
EXTRACT = ROOT / "tests/wiring/sources.json"

# --- the vocabulary: the role a pin's name gives it ------------------------------------------

# (pattern, role), the first that matches the name in upper case with `-` and `.` as `_`.
# `{n}` takes the pattern's group. A name no pattern matches is kept as `?` for --report.
N = r"(?:_?(?:PIN|GPIO|IO|NUM|GPIO_NUM|IO_NUM|PIN_NUM))*"
ROLES = [(re.compile(p), r) for p, r in [
    # not a pin of the board's wiring
    (r"WIDTH|HEIGHT|OFFSET|FREQ|_HZ|RATE|LEVEL$|_MV$|_MS$|_FP$|_BP$|_PW$|BITS|_[HV]_RES$|COUNT|_LEN|SIZE|USB|VERSION|ENABLED|ACTIVE|"
     r"INVERT|TOTAL|SPEED|_HOST$|CHANNEL|CAPS_|_MHZ$|WHO_AM|_PULLUP$|^__|LORA_|THRESH|TIME|_ID$|GAP_|MIRROR|SWAP|_KEY_LCK|_USE_|_IDLE_|^HAS_|INTERVAL|_REG_|^REG_|STEP$|_ON$|COLUMNS|ROWS|LEVELS|"
     r"(?:LED|BUTTON|KEY)S?_NUM$|MAX|MIN|^KEY_[A-Z]+$|IDF_COMP|TCA8418_|_OTHER_|_REG_|_EXIO_|HOSTED|SDIO_?2|C6_SDIO|EXPIRE", ""),
    # the camera
    (r"(?:CAM|^OV|SIOD|SIOC|SCCB).*(?:SIOD|SDA|SIOD)", "i2c.sda"),
    (r"(?:CAM|^OV|SIOD|SIOC|SCCB).*(?:SIOC|SCL|SIOC)", "i2c.scl"),
    (r"^SIOD", "i2c.sda"), (r"^SIOC", "i2c.scl"),
    (r"CAM.*(?:XCLK|MCLK)|^XCLK", "cam.xclk"),
    (r"CAM.*PCLK|^PCLK_GPIO", "cam.pclk"),
    (r"CAM.*VSYNC|^VSYNC_GPIO", "cam.vsync"),
    (r"CAM.*(?:HREF|HSYNC|LREF)|^HREF_GPIO", "cam.href"),
    (r"CAM.*(?:PWDN|PWR_?DN)|^PWDN_GPIO|OV_PWDN", "cam.pwdn"),
    (r"CAM.*(?:RESET|RST)|OV_RESET", "cam.reset"),
    (r"CAM.*_(?:D|DATA|DVP_D)_?([0-7])" + N + "$", "cam.d{n}"),
    (r"CAM.*_Y([2-9])" + N + "$|^Y([2-9])_GPIO", "cam.y{n}"),
    # audio
    (r"(?:ES7210|MIC|PDM|DMIC).*(?:PDM|DMIC).*(?:CLK|SCK|WS)|PDM_(?:CLK|SCK)|DMIC_CLK", "i2s.ws"),
    (r"(?:PDM|DMIC).*(?:DATA|DIN|DAT|SD)|MIC_DATA", "i2s.din"),
    (r"(?:I2S|AUDIO|CODEC|SPK|MIC|ES\d+|DAC|NS4168|SPEAKER|AMP|MAX98357).*MCLK|^MCLK", "i2s.mclk"),
    (r"(?:I2S|AUDIO|SPK|MIC|ES\d+|DAC|NS4168|SPEAKER|AMP|MAX98357|PCM).*(?:BCLK|BCK|SCLK|SCK|BLCK|_CLK)", "i2s.bclk"),
    (r"(?:I2S|AUDIO|SPK|MIC|ES\d+|DAC|NS4168|SPEAKER|AMP|MAX98357|PCM).*(?:_WS|LRCK|LRCLK|LCLK|WCLK|_LRC|_LCK|WORD_SELECT)", "i2s.ws"),
    (r"ASDOUT|ADC_SDOUT|MIC.*SDO", "i2s.din"), (r"SPK.*(?:SDO|_SD)$|_DSDIN", "i2s.dout"),
    (r"(?:CODEC|ES\d+|AUDIO).*I2C.*SDA|I2C_SDA", "i2c.sda"), (r"(?:CODEC|ES\d+|AUDIO).*I2C.*SCL|I2C_SCL", "i2c.scl"),
    (r"(?:PA|AMP|SPK|SPEAKER|MAX98357|CODEC)_?(?:PIN|EN|ENABLE|CTRL|CTL|CTLR|SHDN|SD_?MODE|MUTE|POWER)|GPIO_PA$|AUDIO.*_PA_|^PA_|POWER_AMP|I2S_SPK_GPIO_CTLR|SD_MODE", "amp.enable"),
    (r"(?:I2S|AUDIO|SPK|DAC|NS4168|SPEAKER|AMP|MAX98357|PCM).*(?:DOUT|_DO\b|DSDIN|SDOUT|DATA_OUT|_DATA" + N + "$)", "i2s.dout"), (r"MSM261.*BCLK", "i2s.bclk"), (r"MSM261.*WS|MP34.*(?:CLK|SCLK|LRCLK|BCLK)", "i2s.ws"),
    (r"(?:MSM261|MP34).*DATA", "i2s.din"), (r"^IIC_SDA$", "i2c.sda"), (r"^IIC_SCL$", "i2c.scl"), (r"^OV\d{4}_(?:XCLK|XCLK)$", "cam.xclk"), (r"^OV\d{4}_PCLK", "cam.pclk"),
    (r"^OV\d{4}_VSYNC", "cam.vsync"), (r"^OV\d{4}_HREF", "cam.href"), (r"^OV\d{4}_D([0-9])$", "cam.d{n}"), (r"^SPI_SCLK$", "spi.sclk"), (r"^SPI_MOSI$", "spi.mosi"), (r"^SPI_MISO$", "spi.miso"),
    (r"(?:MIC|I2S|AUDIO|ES7210).*(?:DIN|DSIN|_DI\b|SDIN|DATA_IN|_SD|_DATA|ASDOUT)", "i2s.din"),
    (r"I2S.*DOUT", "i2s.dout"),
    # touch
    (r"(?:TOUCH|TOOUCH|TP|CTP|TS|CST\d+|GT911|FT\d+).*(?:SDA)", "i2c.sda"),
    (r"(?:TOUCH|TOOUCH|TP|CTP|TS|CST\d+|GT911|FT\d+).*(?:SCL)", "i2c.scl"),
    (r"(?:TOUCH|TOOUCH|TP|CTP|TS|CST\d+|GT911|FT\d+)_.*(?:INT|IRQ)", "touch.int"),
    (r"(?:TOUCH|TOOUCH|TP|CTP|TS|CST\d+|GT911|FT\d+)_.*(?:RST|RESET)", "touch.reset"),
    # the card
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO|SPISD).*(?:_CLK|_SCK|_SCLK)", "sd.clk"),
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO|SPISD).*(?:_CMD|_MOSI|_DI$|_SDI)", "sd.cmd"),
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO|SPISD).*(?:_MISO|_SDO|DATA_?0|_D0|DAT0)", "sd.d0"),
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO).*(?:DATA_?1|_D1|DAT1)", "sd.d1"),
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO).*(?:DATA_?2|_D2|DAT2)", "sd.d2"),
    (r"(?:^|_)(?:SD|SDMMC|SDCARD|TF(?=_)|SDIO).*(?:DATA_?3|_D3|DAT3|_CS)|^SDCS", "sd.d3"),
    # the RGB, i80 and HUB75 displays
    (r"HUB75_(.*?)(?:_PIN)?$", "hub75.{n}"),
    (r"(?:LCD|RGB|DISPLAY|TFT).*(?:VSYNC|HSYNC|_DE" + N + r"$|DISP$)|(?:RGB|LCD)_(?:DATA|R|G|B)_?(?:[4-9]|1\d)", "rgb"),
    (r"(?:LCD|TFT|DISPLAY).*_WR" + N + "$", "lcd.wr"),
    (r"(?:LCD|TFT|DISPLAY).*_RD" + N + "$", "lcd.rd"),
    # displays on SPI and QSPI
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|OLED|DISP|QSPI|AMOLED|ST7\d+|GC9\d+|ILI\d+|SPI\d?_HOST).*(?:BL|BACKLIGHT|BCKL|LEDK)" + N + "(?:_?EN)?$|^BL_|BACKLIGHT|^BK_LIGHT|_BL$|_BL" + N + "$", "lcd.backlight"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|OLED|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_?TE" + N + "$", "lcd.te"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_?(?:RST|RESET|RES)" + N + r"(?:_\d|_V\d_\d)?$", "lcd.reset"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_(?:DC|RS|D_C)" + N + "$", "lcd.dc"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_(?:CS|SS)" + N + "$", "lcd.cs"),
    (r"(?:EPD|EINK|DISPLAY).*_BUSY", "lcd.busy"), (r"^RESET_GPIO$", "lcd.reset"), (r"^POWER_GPIO$|^HOLD$", "line"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|OLED|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_(?:MIS[O0]|SDO|DOUT)" + N + "$", "lcd.miso"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_(?:SCLK|SCK|CLK|PCLK|SCL)" + N + r"(?:_V\d_\d)?$", "lcd.sclk"),
    (r"(?:LCD|DISPLAY|TFT|EPD|EINK|DISP|QSPI|AMOLED|RLCD|ST7\d+|GC9\d+|ILI\d+|CO5300|SPI\d?_HOST).*_(?:MOSI|SDA|DIN|SDI|D_?0|DATA_?0|IO0)" + N + "$", "lcd.mosi"),
    (r"(?:LCD|DISPLAY|TFT|DISP|QSPI|AMOLED|CO5300|SPI\d?_HOST).*_(?:D|DATA_?|IO|SDIO)([1-7])" + N + "$", "lcd.d{n}"),
    # the rest
    (r"(?:ML307|NT26|MODEM|4G|LTE).*TX", "modem.tx"), (r"(?:ML307|NT26|MODEM|4G|LTE).*RX", "modem.rx"),
    (r"(?:ML307|NT26).*DTR", "modem.dtr"), (r"NT26_RI", "modem.ri"),
    (r"(?:MPU|IMU|BMI|QMI|LSM|RTC|PMU|PMIC|AXP|KEYBOARD|EXPANDER|XL9555|AW9523|IO_EXP|IOE|TCA).*_(?:INT|IRQ)", "chip.int"),
    (r"(?:BATTERY|BAT|VBAT|BATT|PWR|BUTTON)_?.*ADC|ADC_BUTTON|BAT_VSEN|^BATTERY_PIN|BAT_LV", "adc"),
    (r"(?:CHARG|CHRG|CHG).*(?:PIN|GPIO|DET)|CHRG", "charge"),
    (r"(?:WS2812|NEOPIXEL|RGB_LED|BUILTIN_LED|RGB_BUILTIN|LED_STRIP|LED_BUILTIN|STATUS_LED|_LED|^LED|^LAMP|LEDS)", "led"),
    (r"(?:BUTTON|KEY|BTN|_SW\d?$|TOUCH_PAD|ENCODER|KNOB)", "key"),
    (r"(?:BUZZER|BEEP|SPEAKER)" + N + "$", "speaker"),
    (r"I2C.*SDA|^SDA|_SDA" + N + r"(?:_\d|_V\d_\d)?$|SDA_IO|^BUS\d?_SDA", "i2c.sda"),
    (r"I2C.*SCL|^SCL|_SCL" + N + r"(?:_\d|_V\d_\d)?$|SCL_IO|^BUS\d?_SCL", "i2c.scl"),
]]


def role(name):
    """The role a pin's name gives it: '' for a name that is no wiring, '?' for one not known."""
    name = re.sub(r"[-.\s]+", "_", name).upper()
    for pattern, to in ROLES:
        m = pattern.search(name)
        if m:
            n = next((g for g in m.groups() if g), None) if m.groups() else None
            if to == "cam.y{n}":        # Arduino's camera names count the sensor's 10-bit bus
                return f"cam.d{int(n) - 2}"
            return to.replace("{n}", (n or "").lower())
    return "?"


# --- reading a source ------------------------------------------------------------------------

Fact = collections.namedtuple("Fact", "role value name")
NOT_PINS = {-1, 255, 0xFFFFFFFF}


def number(text, macros=None, depth=0):
    """The number a C token is: a literal, a pin name, a macro of either, a conditional chain of
    casts; None when it is no number."""
    t = re.sub(r"\(\s*(?:gpio_num_t|int8_t|uint8_t|int|size_t|uint16_t|uint32_t)\s*\)", "", str(text)).strip()
    while t.startswith("(") and t.endswith(")"):
        t = t[1:-1].strip()
    if re.fullmatch(r"-?\d+", t):
        return int(t)
    if re.fullmatch(r"0[xX][0-9a-fA-F]+[uUlL]*", t):
        return int(t.rstrip("uUlL"), 16)
    if t.endswith(("GPIO_NUM_NC", "GPIO_NC", "LCD_GPIO_NC", "PWM_NC")):
        return -1
    m = re.fullmatch(r"(?:&?pin_)?(?:GPIO_NUM_|GPIO_?|IO|G|gpio::)(\d+)", t)
    if m:
        return int(m.group(1))
    m = re.fullmatch(r"(\w+)\s*(<<|>>|\||\+|-)\s*(\w+)", t)
    if m:
        a, b = number(m.group(1), macros, depth + 1), number(m.group(3), macros, depth + 1)
        if a is None or b is None:
            return None
        return {"<<": a << b, ">>": a >> b, "|": a | b, "+": a + b, "-": a - b}[m.group(2)] if 0 <= b < 64 else None
    if macros and t in macros and depth < 8:
        return number(macros[t], macros, depth + 1)
    return None


def c_run(files, defines, *flags):
    """The preprocessor's output for C files without what they include; `defines` are NAME or
    NAME=VALUE, or !NAME for a macro the files define that must not be."""
    drop = [d[1:] for d in defines if d.startswith("!")]
    skip = re.compile(r"\s*#\s*(?:include|error|warning|pragma" + "".join(rf"|define\s+{d}\b" for d in drop) + ")")
    text = "\n".join(l for f in files for l in f.read_text(errors="replace").splitlines() if not skip.match(l))
    return text, subprocess.run(["cpp", *flags, "-undef", "-w", *(f"-D{d}" for d in defines if not d.startswith("!")), "-"],
                                input=text + "\n", capture_output=True, text=True).stdout


def c_macros(files, defines):
    """The object-like macros of C headers as the preprocessor leaves them."""
    out = {}
    for line in c_run(files, defines, "-dM")[1].splitlines():
        m = re.match(r"#define (\w+) (.+)", line)
        if m:
            out[m.group(1)] = m.group(2)
    return out


def c_text(files, defines):
    """The text of C files after the conditionals, without includes, macros left alone."""
    text, out = c_run(files, defines, "-P", "-fdirectives-only")
    return re.sub(r"/\*.*?\*/|//[^\n]*", "", out or text, flags=re.S)


# members of ESP-IDF's configuration structures that name a pin, outside a macro
MEMBERS = {"sda_io_num": "i2c.sda", "scl_io_num": "i2c.scl", "mosi_io_num": "spi.mosi", "data0_io_num": "spi.mosi",
           "sclk_io_num": "spi.sclk", "miso_io_num": "spi.miso", "dc_gpio_num": "lcd.dc", "cs_gpio_num": "spi.cs",
           "spics_io_num": "spi.cs", "int_gpio_num": "touch.int", "wr_gpio_num": "lcd.wr",
           "reset_gpio_num": "reset", "rst_gpio_num": "reset", "gpio_cs": "sd.d3"}
DRIVER = re.compile(r"(?:esp_lcd_new_panel_|esp_lcd_touch_new_i2c_|esp_lcd_touch_new_spi_)(\w+)")


def read_c(files, defines=(), names=()):
    """Facts of C headers and sources: macros and constants named after pins, structure members,
    I2C addresses of codecs and the display and touch drivers used."""
    macros = c_macros(files, defines)
    text = c_text(files, defines)
    if names:                               # only the C++ namespaces named
        text = "\n".join(m.group(2) for m in re.finditer(r"^namespace (\w+) \{\n(.*?)^\}", text, re.M | re.S) if m.group(1) in names)
    for m in re.finditer(r"(?:static|constexpr|const)[\w\s:]*?\b(\w+)\s*(?:=|\{)\s*([^;{}]+?)\s*\}?\s*;", text):
        macros.setdefault(m.group(1), m.group(2))
    for m in re.finditer(r"MP_QSTR_(\w+)\)\s*,\s*MP_ROM_PTR\(&pin_GPIO(\d+)\)", text):   # CircuitPython
        macros.setdefault(m.group(1), m.group(2))
    facts = []
    tens = any(re.search(r"(?:CAM|OV\d{4})\w*_D(?:ATA)?_?9(?:_PIN)?$", name, re.I) for name in macros)   # D2..D9: the sensor's 10 bits
    for name, value in macros.items():
        n = number(value, macros)
        if n is None or name.startswith("CONFIG_") and "PIN" not in name:
            continue
        if re.search(r"(?:_ADDR(?:ESS)?|_ADDR_\w+|_I2C_ADDR\w*)$", name.upper()):
            if 0x08 <= n <= 0xF0:
                facts.append(Fact("addr", n, name))
            continue
        r = role(name)
        if tens and re.fullmatch(r"cam\.d\d", r) and not re.search(r"Y\d", name):
            r = f"cam.d{int(r[5:]) - 2}"
        if r and 0 <= n <= 62 and n not in NOT_PINS:
            facts.append(Fact(r, n, name))
    for m in re.finditer(r"\.?\b(\w+)\s*=\s*([^,;{}]+)", text):
        to = MEMBERS.get(m.group(1))
        n = number(m.group(2), macros) if to else None
        if n is not None and 0 <= n <= 62:
            facts.append(Fact(to, n, f"{m.group(1)} = {m.group(2).strip()}"))
    facts += touch_maps(text, macros)
    for m in DRIVER.finditer(text):
        facts.append(Fact("chip", m.group(1).split("(")[0], m.group(0)))
    for m in re.finditer(r"\bnew (\w+)\s*\(\s*\w+\s*,\s*(0x[0-9a-fA-F]+)\s*[,)]", text):
        facts.append(Fact("addr", int(m.group(2), 16), m.group(1)))
    return facts


# --- touch panels ----------------------------------------------------------------------------

def c_value(text, names, depth=0):
    """The value of a C expression of numbers, truth values, + - * /, `?:` and names with a value
    (`names`: macros and constants, their text); None for anything else."""
    t = re.sub(r"static_cast<\w+>|\(\s*(?:u?int\d*_t|int|bool|size_t)\s*\)", "", text).strip()
    m = re.fullmatch(r"([^?:]+)\?([^?:]+):([^?:]+)", t)
    if m:
        test = c_value(m.group(1), names, depth + 1)
        return None if test is None else c_value(m.group(2 if test else 3), names, depth + 1)
    known = True

    def name(m):
        nonlocal known
        w = m.group(0)
        if w in ("true", "false"):
            return str(int(w == "true"))
        v = c_value(names[w], {k: x for k, x in names.items() if k != w}, depth + 1) if w in names and depth < 8 else None
        known = known and v is not None
        return str(v)
    t = re.sub(r"\b[A-Za-z_]\w*\b", name, t)
    if not known or not re.fullmatch(r"[\d\s()+*/-]+", t):
        return None
    try:
        return int(eval(t, {"__builtins__": {}}))   # digits and operators only
    except (SyntaxError, ZeroDivisionError, TypeError):
        return None


def flat(body):
    """The statements of a C function body outside its inner blocks, initialisers kept."""
    out, depth = [], 0
    for part in re.split(r"(=\s*\{|[{}])", body):
        if part.endswith("{"):
            depth += 1
        elif part == "}":
            depth -= 1
        elif depth <= 0:
            out.append(part)
    return "".join(out)


def touch_maps(text, macros):
    """What each `esp_lcd_touch_config_t` of a C source makes of its panel's coordinates, as Facts
    `touch.map`: "x_max y_max swap_xy mirror_x mirror_y" by the name of the driver it goes to."""
    facts = []
    for m in re.finditer(r"\besp_lcd_touch_config_t\s+(\w+)\s*=\s*\{", text):
        var, depth, end = m.group(1), 1, m.end()
        while depth and end < len(text):
            depth += {"{": 1, "}": -1}.get(text[end], 0)
            end += 1
        # the function around it: from the last line indented less than a statement
        starts = [f.start() for f in re.finditer(r"^(?: {4})?(?!\s|if\b|for\b|while\b|switch\b|else\b)[\w:*&<> ]+\([^;{}]*\)\s*(?:const |override )*\{", text[:m.start()], re.M)]
        start = starts[-1] if starts else 0
        names = dict(macros)
        for d in re.finditer(r"\b(?:u?int\d*_t|int|bool|size_t|auto)\s+(\w+)\s*=\s*([^;{}]+);", flat(text[text.find("{", start) + 1:m.start()])):
            names[d.group(1)] = re.sub(rf"\b{d.group(1)}\b", macros.get(d.group(1), "?"), d.group(2))
        after = text[end:end + 4000]
        driver = re.search(rf"esp_lcd_touch_new_(?:i2c|spi)_(\w+)\s*\([^;]*&{var}\b", after)
        value = {}
        for key in ("x_max", "y_max", "swap_xy", "mirror_x", "mirror_y"):
            k = re.search(rf"\.{key}\s*=\s*([^,;{{}}]+)", text[m.end():end]) or re.search(rf"\b{var}\.(?:flags\.)?{key}\s*=\s*([^;]+);", after)
            value[key] = c_value(k.group(1), names) if k else 0
            if k and k.group(1).strip().endswith(f"flags.{key}"):   # handed in: the default configuration's
                k = re.search(rf"\.touch_flags\s*=\s*\{{[^}}]*\.{key}\s*=\s*(\w+)", text)
                value[key] = c_value(k.group(1), names) if k else None
        if driver and value["x_max"] and value["y_max"] and None not in value.values():
            facts.append(Fact("touch.map", " ".join(str(int(v)) for v in value.values()), driver.group(1)))
    return facts


def touch_agrees(theirs, part, look):
    """Does firmware with the map `theirs` find a touch where the finger is? The page's corners
    through our panel (its `size` and `mount`, as `TouchPort::panel_point` does), then through
    esp_lcd_touch (mirror, then swap), then turned with that firmware's picture (the map's
    `turned`, quarter turns clockwise against the page's own picture)."""
    x_max, y_max, swap, mx, my, turned = (*map(int, theirs.split()), 0)[:6]
    (w, h), mount = part.get("size", look["touch"]), part.get("mount", {})
    for px in (0, look["touch"][0] - 1):
        for py in (0, look["touch"][1] - 1):
            x, y = (py, px) if mount.get("swap_xy") else (px, py)
            if x >= w or y >= h:
                return False
            x, y = w - 1 - x if mount.get("mirror_x") else x, h - 1 - y if mount.get("mirror_y") else y
            x, y = x_max - x if mx else x, y_max - y if my else y
            if swap:
                x, y = y, x
            pw, ph = look["touch"] if turned % 2 == 0 else look["touch"][::-1]
            for _ in range(turned):
                x, y, pw, ph = ph - 1 - y, x, ph, pw
            if abs(x - px) > 1 or abs(y - py) > 1:  # x_max is the size or the last pixel
                return False
    return True


def dts_tree(text):
    """A device tree source as nested (name, {property: text}, [children])."""
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.S)
    text = re.sub(r"^\s*(?:#|/include/|/dts-v1/|/delete).*$", "", text, flags=re.M)
    root = ("", {}, [])
    stack, buf = [root], ""
    for ch in text:
        if ch == "{":
            node = (buf.strip(), {}, [])
            stack[-1][2].append(node)
            stack.append(node)
            buf = ""
        elif ch == "}":
            if len(stack) > 1:
                stack.pop()
            buf = ""
        elif ch == ";":
            m = re.match(r"\s*([\w,.#-]+)\s*(?:=\s*(.*))?$", buf.strip(), re.S)
            if m and stack[-1] is not root:
                stack[-1][1][m.group(1)] = m.group(2) or ""
            buf = ""
        else:
            buf += ch
    return root


# Zephyr's pinmux names: <peripheral>_<signal>_GPIO<n>
PINMUX = [(r"I2C\d_SDA", "i2c.sda"), (r"I2C\d_SCL", "i2c.scl"), (r"SPIM\d_MOSI", "spi.mosi"), (r"SPIM\d_MISO", "spi.miso"),
          (r"SPIM\d_SCLK", "spi.sclk"), (r"SPIM\d_CSEL\d*", "spi.cs"), (r"I2S\d_MCLK", "i2s.mclk"), (r"I2S\d_[OI]_BCK", "i2s.bclk"),
          (r"I2S\d_[OI]_WS", "i2s.ws"), (r"I2S\d_O_SD", "i2s.dout"), (r"I2S\d_I_SD", "i2s.din"), (r"SDHC\d_CLKOUT|SDHC\d_CLK", "sd.clk"),
          (r"SDHC\d_CMD", "sd.cmd"), (r"SDHC\d_DATA(\d)", "sd.d"), (r"LCD_CAM_.*|LCD_.*|DVP_.*|CAM_.*", "?"), (r"LEDC_.*", "led.pwm")]


def read_dts(files, defines=(), names=()):
    """Facts of device trees (Zephyr's and Tactility's)."""
    facts = []
    for f in files:
        text = f.read_text(errors="replace")
        for m in re.finditer(r"\b([A-Z]\w+?)_GPIO(\d+)\b", re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.S)):
            for pattern, to in PINMUX:
                g = re.fullmatch(pattern, m.group(1))
                if g:
                    facts.append(Fact(to + (g.group(1) if to == "sd.d" else ""), int(m.group(2)), m.group(0)))
                    break

        def walk(node, path, bus):
            name, props, kids = node
            comp = props.get("compatible", "").strip('"').split('"')[0]
            here = f"{name} {comp}".lower()
            chip = comp.split(",")[-1]
            what = ("touch" if re.search(r"touch|ft5|ft3|gt911|cst|chsc|tt21", here) else
                    "lcd" if re.search(r"display|lcd|st7|ili9|gc9|co5300|mipi.dbi|ssd1|epd|sh8601|axs15231|jd9", here + path) else
                    "sd" if re.search(r"sdmmc|sdhc|sd-?card|sd@", here) else
                    "i2s" if "i2s" in here else "i2c" if "i2c" in here else "spi" if "spi" in here else
                    "cam" if re.search(r"camera|dvp|ov\d{4}|gc\d{4}", here) else "")
            for key, value in props.items():
                for i, g in enumerate(re.findall(r"&gpio(\d)\s+(\d+)", value)):
                    pin = int(g[0]) * 32 + int(g[1])
                    k = key.replace("-gpios", "").replace("-gpio", "").replace("pin-", "").replace("-", "_")
                    to = {"dc": "lcd.dc", "cmd_data": "lcd.dc", "busy": "lcd.busy", "mosi": "spi.mosi", "sclk": "spi.sclk",
                          "miso": "spi.miso", "sda": "i2c.sda", "scl": "i2c.scl", "bclk": "i2s.bclk", "ws": "i2s.ws",
                          "mclk": "i2s.mclk", "data_out": "i2s.dout", "data_in": "i2s.din", "cs": "spi.cs",
                          "clk": "sd.clk", "cmd": "sd.cmd", "d0": "sd.d0", "d1": "sd.d1", "d2": "sd.d2", "d3": "sd.d3"}.get(k)
                    if k in ("reset", "rst"):
                        to = {"touch": "touch.reset", "lcd": "lcd.reset"}.get(what, "reset")
                    elif k in ("int", "irq", "interrupt"):
                        to = "touch.int" if what == "touch" else "chip.int"
                    elif to is None:
                        to = role(f"{path}_{name}_{k}".split(":")[-1])
                    if (what == "cam" or "sc101" in here) and re.fullmatch(r"sd\.d\d", to or ""):
                        to = "cam" + to[2:]
                    if "8080" in here and re.fullmatch(r"sd\.d\d", to or ""):
                        to = "lcd" + to[2:]
                    facts.append(Fact(to, pin, f"{name.split('{')[0].strip()} {key}[{i}]"))
            m = re.match(r"<\s*(0x[0-9a-fA-F]+)\s*>", props.get("reg", ""))
            if m and "i2c" in bus and int(m.group(1), 16) <= 0x7F:
                facts.append(Fact("addr", int(m.group(1), 16), chip or name))
            if comp and ("i2c" in bus or what in ("lcd", "touch")):
                facts.append(Fact("chip", chip, comp))
            for kid in kids:
                walk(kid, f"{path}_{name}".lower(), name.lower())
        walk(dts_tree(text), "", "")
    return facts


def yaml_docs(files):
    import yaml     # PyYAML: only --extract needs it

    class Loose(yaml.SafeLoader):
        pass
    Loose.add_multi_constructor("!", lambda loader, tag, node: node.value if isinstance(node, yaml.ScalarNode) else None)
    for f in files:
        text = f.read_text(errors="replace")
        blocks = re.findall(r"^[ \t]*```ya?ml[^\n]*\n(.*?)^[ \t]*```", text, re.S | re.M) if f.suffix in (".md", ".mdx") else [text]
        for b in blocks:
            try:
                for doc in yaml.load_all(b, Loose):
                    if isinstance(doc, dict):
                        yield doc
            except yaml.YAMLError as e:
                print(f"{f}: {str(e).splitlines()[0]}", file=sys.stderr)


def read_board_manager(files, defines=(), names=()):
    """Facts of the YAML of Espressif's esp_board_manager (board_peripherals, board_devices), and
    of the flags a board's own C (setup_device.c) sets over the YAML's for its touch panel."""
    facts = []
    code = "".join(f.read_text(errors="replace") for f in files if f.suffix == ".c")
    files = [f for f in files if f.suffix != ".c"]
    set_in_c = {k: v in ("1", "true") for k, v in re.findall(r"\.flags\.(swap_xy|mirror_x|mirror_y)\s*=\s*(\w+)\s*;", code)}

    def pins(node, make, path=""):
        if isinstance(node, dict):
            for k, v in node.items():
                pins(v, make, f"{path}_{k}" if path else str(k))
        elif isinstance(node, list):
            for i, v in enumerate(node):
                pins(v, make, f"{path}_{i}")
        elif isinstance(node, int) and not isinstance(node, bool) and 0 <= node <= 62:
            to = make(path)
            if to:
                facts.append(Fact(to, node, path))

    for doc in yaml_docs(files):
        for p in doc.get("peripherals") or []:
            kind, name, cfg = p.get("type"), p.get("name", ""), p.get("config") or {}
            tail = lambda path: path.split("_pins_")[-1].removeprefix("pins_")
            if kind == "i2c":
                pins(cfg.get("pins"), lambda k: {"sda": "i2c.sda", "scl": "i2c.scl"}.get(k))
            elif kind == "i2s":
                pins(cfg.get("pins"), lambda k: {"mclk": "i2s.mclk", "bclk": "i2s.bclk", "ws": "i2s.ws", "clk": "i2s.ws",
                                                 "dout": "i2s.dout", "din": "i2s.din"}.get(k))
            elif kind == "spi":
                pins(cfg, lambda k: {"mosi_io_num": "spi.mosi", "data0_io_num": "spi.mosi", "sclk_io_num": "spi.sclk",
                                     "miso_io_num": "spi.miso"}.get(k.split("config_")[-1]))
            elif kind in ("gpio", "ledc"):
                pin = cfg.get("pin", cfg.get("gpio_num"))
                if isinstance(pin, int) and pin >= 0:
                    facts.append(Fact(role(name), pin, name))
        for d in doc.get("devices") or []:
            kind, name, cfg = d.get("type", ""), d.get("name", ""), d.get("config") or {}
            chip = d.get("chip")
            what = "touch" if "touch" in kind else "lcd" if "display" in kind else "sd" if "fs_" in kind or "sd" in name else "cam" if "camera" in kind else ""

            def make(path):
                leaf = re.sub(r"^.*?((?:cs|dc|reset|rst|int|te|busy|xclk|pclk|vsync|hsync|href|de|data_?\d*|data_io_\d+|clk|cmd|d\d|pwdn|bl|power)(?:_(?:gpio|io|pin))?(?:_num|_pin|_io)?)$", r"\1", path)
                key = re.sub(r"_(?:gpio|io|pin)?_?(?:num|pin|io)$", "", leaf)
                if what == "lcd":
                    return {"cs": "lcd.cs", "dc": "lcd.dc", "reset": "lcd.reset", "te": "lcd.te", "busy": "lcd.busy"}.get(key)
                if what == "touch":
                    return {"int": "touch.int", "reset": "touch.reset", "rst": "touch.reset"}.get(key)
                if what == "sd":
                    return {"clk": "sd.clk", "cmd": "sd.cmd", "d0": "sd.d0", "d1": "sd.d1", "d2": "sd.d2", "d3": "sd.d3", "cs": "sd.d3"}.get(key)
                if what == "cam":
                    m = re.search(r"data(?:_io)?_(\d)$|[_.]d(\d)$", path)
                    if m:
                        return f"cam.d{m.group(1) or m.group(2)}"
                    return {"xclk": "cam.xclk", "pclk": "cam.pclk", "vsync": "cam.vsync", "href": "cam.href", "de": "cam.href",
                            "pwdn": "cam.pwdn", "reset": "cam.reset"}.get(key)
                return None
            if what == "sd" and re.search(r"'clk': 0, 'cmd': 0|'cmd': 0, 'd0': 0", str(cfg)):
                what = ""                   # the dedicated slot of the P4: its pins are not in the matrix
            pins(cfg, lambda path: None if "level" in path else make(path))
            for node in [cfg, *(d.get("peripherals") or [])]:
                if not isinstance(node, dict):
                    continue
                for k in ("address", "i2c_addr", "i2c_address", "dev_addr", "addr"):
                    a = node.get(k)
                    for v in a if isinstance(a, list) else [a]:
                        if isinstance(v, int) and chip:
                            facts.append(Fact("addr", v >> 1 if kind == "audio_codec" else v, str(chip)))
            t = cfg.get("touch_config") or {}
            if chip and what == "touch" and t.get("x_max"):
                flags = {**(t.get("flags") or {}), **set_in_c}
                facts.append(Fact("touch.map", " ".join(str(int(v)) for v in (t["x_max"], t["y_max"], *(flags.get(k) or 0 for k in ("swap_xy", "mirror_x", "mirror_y")))), str(chip)))
            if chip and chip not in ("internal", "none", "generic", "gpio") and kind in ("audio_codec", "display_lcd", "lcd_touch", "gpio_expander", "custom", "power_ctrl"):
                facts.append(Fact("chip", str(chip), name))
    return facts


def read_esphome(files, defines=(), names=()):
    """Facts of ESPHome configurations, YAML or the YAML blocks of a page."""
    facts = []

    def pin(value):
        if isinstance(value, dict):
            if set(value) & {"number"} and not any(isinstance(v, str) and k not in ("number", "mode") for k, v in value.items()):
                return pin(value["number"])
            return None
        value = re.sub(r"\$\{?(\w+)\}?", lambda m: str(subs.get(m.group(1), "")), str(value))
        m = re.fullmatch(r"(?:GPIO|IO|G)?(\d+)", value.strip().upper())
        return int(m.group(1)) if m else None

    keys = {"i2c": {"sda": "i2c.sda", "scl": "i2c.scl"},
            "spi": {"clk_pin": "spi.sclk", "mosi_pin": "spi.mosi", "miso_pin": "spi.miso", "sd0_pin": "spi.mosi"},
            "display": {"cs_pin": "lcd.cs", "dc_pin": "lcd.dc", "reset_pin": "lcd.reset", "busy_pin": "lcd.busy", "backlight_pin": "lcd.backlight"},
            "touchscreen": {"interrupt_pin": "touch.int", "reset_pin": "touch.reset"},
            "i2s_audio": {"i2s_lrclk_pin": "i2s.ws", "i2s_bclk_pin": "i2s.bclk", "i2s_mclk_pin": "i2s.mclk"},
            "speaker": {"i2s_dout_pin": "i2s.dout"}, "microphone": {"i2s_din_pin": "i2s.din"},
            "esp32_camera": {"power_down_pin": "cam.pwdn", "reset_pin": "cam.reset", "vsync_pin": "cam.vsync", "href_pin": "cam.href", "pixel_clock_pin": "cam.pclk"},
            "light": {"pin": "led"}}
    subs = {}
    docs = list(yaml_docs(files))
    for doc in docs:
        subs.update(doc.get("substitutions") or {} if isinstance(doc.get("substitutions"), dict) else {})
    for doc in docs:
        for section, body in doc.items():
            for item in body if isinstance(body, list) else [body]:
                if not isinstance(item, dict):
                    continue
                for k, v in item.items():
                    to = keys.get(section, {}).get(k)
                    if to and pin(v) is not None:
                        facts.append(Fact(to, pin(v), f"{section}.{k}"))
                    if k == "data_pins" and isinstance(v, list):
                        for i, p in enumerate(v):
                            if pin(p) is not None:
                                facts.append(Fact({"spi": "spi.mosi" if i == 0 else f"lcd.d{i}", "esp32_camera": f"cam.d{i}"}.get(section, "?"), pin(p), f"{section}.data_pins[{i}]"))
                    if k in ("external_clock", "i2c_pins") and isinstance(v, dict):
                        for kk, vv in v.items():
                            to = {"pin": "cam.xclk", "sda": "i2c.sda", "scl": "i2c.scl"}.get(kk)
                            if to and pin(vv) is not None:
                                facts.append(Fact(to, pin(vv), f"{section}.{k}.{kk}"))
                if section in ("output", "switch", "binary_sensor") and pin(item.get("pin")) is not None:
                    name = f"{item.get('id', '')} {item.get('name', '')}"
                    r = role(name) if section != "binary_sensor" else "key"
                    facts.append(Fact(r, pin(item["pin"]), f"{section} {name.strip()}"))
                if isinstance(item.get("address"), int) and item.get("platform"):
                    facts.append(Fact("addr", item["address"], str(item["platform"])))
    return facts


def read_flags(files, defines=(), names=()):
    """Facts of the `-DNAME=VALUE` build flags of PlatformIO configurations."""
    facts = []
    for f in files:
        text = re.sub(r"^\s*[;#].*$|\s;.*$", "", f.read_text(errors="replace"), flags=re.M)
        flags = dict(re.findall(r"-D\s*(\w+)=([\w']+)", text))
        for name, value in flags.items():
            n, r = number(value, flags), role(name)
            if n is not None and r and 0 <= n <= 62:
                facts.append(Fact(r, n, name))
    return facts


def read_esphome_models(files, defines=(), names=()):
    """Facts of the display models in ESPHome's own Python (`DriverChip("NAME", cs_pin=..)`,
    `CHIP.extend("NAME", ..)`), for the models `names` lists."""
    keys = {"cs_pin": "lcd.cs", "dc_pin": "lcd.dc", "reset_pin": "lcd.reset", "te_pin": "lcd.te", "busy_pin": "lcd.busy"}
    facts = []
    for f in files:
        for node in ast.walk(ast.parse(f.read_text())):
            if isinstance(node, ast.Call) and node.args and isinstance(node.args[0], ast.Constant) and node.args[0].value in names:
                for k in node.keywords:
                    pins = k.value.elts if isinstance(k.value, (ast.List, ast.Tuple)) else [k.value]
                    for p in pins:
                        n = number(p.value) if isinstance(p, ast.Constant) else None
                        if k.arg in keys and n is not None and n >= 0:
                            facts.append(Fact(keys[k.arg], n, f"{node.args[0].value} {k.arg}"))
    return facts


def read_m5unified(files, defines=(), names=()):
    """Facts of M5Unified's board tables and of its microphone and speaker set-up, for the
    `board_t` names `names` lists (`board_unknown` rows cover boards a table does not name)."""
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", files[0].read_text(), flags=re.S)
    columns = {"i2c_ex_in": ["i2c.scl", "i2c.sda", "header", "header"], "sd": ["sd.clk", "sd.cmd", "sd.d0", "sd.d1", "sd.d2", "sd.d3"],
               "other0": ["led"], "other1": ["line"], "port_bc": ["header"] * 4}
    facts = []
    for table, roles in columns.items():
        body = re.search(r"_pin_table_" + table + r"\[\]\[\d+\] = \{(.*?)\n\};", text, re.S).group(1)
        for board, row in re.findall(r"\{\s*board_t::(\w+)\s*,([^}]*)\}", body):
            if board in names:
                for r, v in zip(roles, row.split(",")):
                    n = number(v)
                    if n not in (None, 255):
                        facts.append(Fact(r, n, f"{board} {table}"))
    boards, ends = set(), True
    for line in text.splitlines():
        if re.search(r"#(?:if|elif|else|endif)", line):
            boards, ends = set(), True
        m = re.match(r"\s*case board_t::(\w+)\s*:", line)
        if m:
            boards, ends = ({m.group(1)} if ends else boards | {m.group(1)}), False
        elif re.search(r"\bbreak;|\bdefault:", line):
            ends = True
            boards = set() if "default" in line else boards
        m = re.search(r"(mic|spk)_cfg\.pin_(mck|bck|ws|data_in|data_out)\s*=\s*(\w+);", line)
        if m and boards & set(names):
            n = number(m.group(3))
            to = {"mck": "i2s.mclk", "bck": "i2s.bclk", "ws": "i2s.ws", "data_in": "i2s.din", "data_out": "i2s.dout"}[m.group(2)]
            if n is not None and n >= 0:
                facts.append(Fact(to, n, f"{m.group(1)}_cfg.pin_{m.group(2)}"))
    return facts


# --- schematics ------------------------------------------------------------------------------

# the GPIO on each pin of the bare ESP32-S3 (QFN56, datasheet Table 2-1)
S3_PINS = {**{5 + i: i for i in range(15)}, **{21 + i: 15 + i for i in range(7)}, 36: 48, 37: 47, **{38 + i: 33 + i for i in range(6)},
           44: 39, 45: 40, 47: 41, 48: 42, 49: 43, 50: 44, 51: 45, 52: 46}
# names pins have beside or instead of their GPIO's, for the chips whose symbols use them
FUNCTIONS = {"esp32c6": {"XTAL_32K_P": 0, "XTAL_32K_N": 1, "MTMS": 4, "MTDI": 5, "MTCK": 6, "MTDO": 7, "U0TXD": 16, "U0RXD": 17,
                         "SDIO_CMD": 18, "SDIO_CLK": 19, "SDIO_DATA0": 20, "SDIO_DATA1": 21, "SDIO_DATA2": 22, "SDIO_DATA3": 23},
             "esp32c5": {"XTAL_32K_P": 0, "XTAL_32K_N": 1, "MTMS": 2, "MTDI": 3, "MTCK": 4, "MTDO": 5, "U0TXD": 11, "U0RXD": 12}}
# what a schematic's labels and the pins of the chips call the signals, beside ROLES
SHEET = [(re.compile(p), r) for p, r in [
    (r"(?:CAM|DVP|CSI)_?(?:XCLK|MCLK)|^XCLK|XMCLK", "cam.xclk"), (r"(?:CAM|DVP|CSI)_?PCLK|^PCLK$", "cam.pclk"), (r"(?:CAM|DVP|CSI)_?VSYNC|^VSYNC$", "cam.vsync"),
    (r"(?:CAM|DVP|CSI)_?(?:HREF|HSYNC)|^HREF$", "cam.href"), (r"(?:CAM|DVP|CSI)_?D([0-7])$", "cam.d{n}"),
    (r"DSDIN|I2S_DIN|SDIN|^DIN$|SPK_DAT|^ASDIN", "i2s.dout"), (r"ASDOUT|SDOUT|MIC_DAT|ES7210_OUT", "i2s.din"),
    (r"^(?:I2S_?)?(?:SCLK|BCLK|BCK|SCK)$|SCLK/|_BCLK|I2S.*(?:SCLK|BCK)", "i2s.bclk"), (r"(?:^|_)LRC?K|^WS$|I2S_WS|LRCLK", "i2s.ws"), (r"MCLK", "i2s.mclk"),
    (r"QSPI_?SIO?0|QSPI_D0|LCD_(?:SDA|DIN|MOSI|D0|SDIO0)$", "lcd.mosi"), (r"QSPI_S(?:IO?)?1$|LCD_SDIO1", "lcd.d1"), (r"QSPI_S(?:IO?)?2$|LCD_SDIO2", "lcd.d2"),
    (r"QSPI_S(?:IO?)?3$|LCD_SDIO3", "lcd.d3"), (r"QSPI_SCL|LCD_(?:SCL|CLK|SCK)$", "lcd.sclk"), (r"PA_(?:CTRL|EN|CTL)|4150_CTR|SPK_EN", "amp.enable"),
    (r"(?:ESP32|TP|I2C|SYS|EXT|IIC|AUDIO)\d?_?SDA|^SDA$|^SDA\d?$", "i2c.sda"), (r"(?:ESP32|TP|I2C|SYS|EXT|IIC|AUDIO)\d?_?SCL|^SCL$", "i2c.scl"),
    (r"(?:TP|CTP|TOUCH)_?INT", "touch.int"), (r"(?:TP|CTP|TOUCH)_?(?:RST|RESET)", "touch.reset"), (r"(?:RTC|QMI|IMU|AXP|EXIO|GYRO)\w*_?INT|AXP_IRQ", "chip.int"),
    (r"(?:SD|TF)_?(?:SCK|SCLK|CLK)|SDMMC_CLK|SDIO_CLK", "sd.clk"), (r"(?:SD|TF)_?(?:MOSI|CMD|DI)$|SDMMC_CMD", "sd.cmd"), (r"(?:SD|TF)_?(?:MISO|D0|DO|DATA0)$|SDMMC_D(?:ATA)?0", "sd.d0"),
    (r"^SDCS$|SD_?CS|(?:SD|TF)_?D3", "sd.d3"), (r"BAT_?ADC|ADC_?BAT|BAT_V", "adc"), (r"^KEY|BOOT|BTN|SYS_OUT|PWR_KEY", "key"), (r"WS2812|RGB_(?:IN|LED|DI)|^LED", "led"),
]]


def sheet_role(name):
    name = name.upper().replace("-", "_")
    if re.fullmatch(r"(?:(?:GPIO|IO|G)_?\d+|NET.*|NL.*|PI.*|.)", name):
        return None                                 # a label that only repeats the pin
    for pattern, to in SHEET:
        m = pattern.search(name)
        if m:
            return to.replace("{n}", m.group(1) if m.groups() else "")
    r = role(name)
    return r if r not in ("", "?") else None


def altium_netlist(path):
    """({net: [pin]}, {component: [pin]}, {pin: its name}) of a schematic Altium Designer printed
    to PDF: the outline lists every net with its pins (`U2-16`), and beside each pin lies hidden
    text with its number (`PIU2016`), next to the visible pin name or net label."""
    import pymupdf      # only --extract needs it
    doc = pymupdf.open(path)
    if any(name == "Reference Designators" for _, name, _ in doc.get_toc(simple=True)):
        return orcad_netlist(doc)
    nets, comps, stack = collections.defaultdict(set), collections.defaultdict(set), []
    clean = lambda t: re.sub(r"\(.*?\)", "", t).strip()
    for level, name, _ in doc.get_toc(simple=True):
        stack = stack[:level - 1] + [""] * (level - 1 - len(stack)) + [name.strip()]
        if "Nets" in stack:
            i = stack.index("Nets")
            if len(stack) > i + 3 and stack[i + 2] == "Pins":
                nets[stack[i + 1]].add(clean(stack[i + 3]))
        elif "Components" in stack and len(stack) == stack.index("Components") + 3:
            comps[clean(stack[-2])].add(clean(stack[-1]))
    token = {"PI{}0{}".format(*p.rsplit("-", 1)): p for ps in comps.values() for p in ps if "-" in p}
    names = {}
    for page in doc:
        words = [w[:5] for w in page.get_text("words")]
        labels = [w for w in words if not re.match(r"(?:PI|NL|CO)[A-Z]|\d{1,3}$|.$", w[4])]
        for x0, y0, x1, y1, text in words:
            pin, best = token.get(text), None
            if pin is None:
                continue
            for a0, b0, a1, b1, t in labels:
                for flat in (True, False):          # a horizontal pin, a vertical one
                    c, cc = ((y0 + y1) / 2, (b0 + b1) / 2) if flat else ((x0 + x1) / 2, (a0 + a1) / 2)
                    if abs(cc - c) <= 0.9 * min(y1 - y0, x1 - x0):
                        gap = max(a0 - x1, x0 - a1) if flat else max(b0 - y1, y0 - b1)
                        far = max(gap, 0) + 8 * abs(cc - c)     # its own row before the next one's
                        if gap <= 40 and (best is None or far < best[0]):
                            best = (far, t)
            if best:
                names.setdefault(pin, best[1])
    return {n: sorted(p) for n, p in nets.items()}, {c: sorted(p) for c, p in comps.items()}, names


def orcad_netlist(doc):
    """The same of one OrCAD Capture printed: a net's outline entry holds `U5.DIN (U5.4)`."""
    nets, comps, names, net = collections.defaultdict(set), collections.defaultdict(set), {}, None
    for level, name, _ in doc.get_toc(simple=True):
        m = re.match(r"(\w+)\.(.+?)(?: \(\w+\.(\w+)\))?$", name.strip())
        if level <= 2:
            net = name.strip()
        elif m and net:
            pin = f"{m.group(1)}-{m.group(3) or m.group(2)}"
            nets[net].add(pin)
            comps[m.group(1)].add(pin)
            names[pin] = m.group(2)
    return {n: sorted(p) for n, p in nets.items()}, {c: sorted(p) for c, p in comps.items()}, names


# pins by their number: what a schematic's symbol calls them may be another's
PMIC_RAILS = {12: "bldo1", 14: "bldo2", 15: "aldo4", 16: "aldo3", 18: "aldo1", 19: "aldo2"}    # AXP2101, X-Powers TG28
SUPPLY_PINS = {"es8311": ({"ASDOUT", "DSDIN", "DACVREF"}, {3: "pvdd", 4: "dvdd", 11: "avdd"}),
               "es7210": ({"VDDM", "VDDA", "MICBIAS12", "VDDP"}, {6: "vddp", 7: "vddd", 22: "vdda", 23: "vddm"})}


def rails(nets, comps, labels):
    """What an AXP2101's switchable regulators feed of the audio chips, as Facts `rail`:
    "es8311.avdd aldo1", the way from pin to pin through up to three resistors or beads. A chip
    is known by the names of its pins, the pins by their numbers."""
    net_of = {p: n for n, ps in nets.items() for p in ps}
    says = {c: {labels.get(p, "").upper() for p in ps} for c, ps in comps.items()}
    pin = lambda p: int(p.rsplit("-", 1)[1]) if p.rsplit("-", 1)[1].isdigit() else 0
    pmics = {c for c, ps in comps.items() if len(ps) in (40, 41) and sum(bool(re.search(r"[AB]LDO\d", t)) for t in says[c]) >= 3}
    facts = []
    for c in sorted(comps):
        for chip, (own, pins) in SUPPLY_PINS.items():
            for p in comps[c] if len(own & says[c]) >= 2 else []:
                todo, seen = [(net_of.get(p), [])] if pin(p) in pins else [], set()
                while todo:
                    net, way = todo.pop(0)
                    if net is None or net in seen:
                        continue
                    seen.add(net)
                    source = next((q for q in nets[net] if q.rsplit("-", 1)[0] in pmics), None)
                    if source:
                        if pin(source) in PMIC_RAILS:
                            facts.append(Fact("rail", f"{chip}.{pins[pin(p)]} {PMIC_RAILS[pin(source)]}", " - ".join([p, *way, f"{source} ({net})"])))
                        break
                    for q in nets[net] if len(way) < 3 and len(nets[net]) <= 25 else []:   # not through a large net: ground
                        part = q.rsplit("-", 1)[0]
                        if re.match(r"(?:R|FB|L)\d", part) and len(comps.get(part, [])) == 2:
                            todo += [(net_of.get(o), way + [part]) for o in comps[part] if o != q]
    return facts


def read_altium(files, defines=(), names=()):
    """Facts of a schematic: what each GPIO's net, or the pins of the parts on it, are called.
    `names` says which chip or module the SoC is (`esp32c6`) and may name its designator."""
    facts = []
    for f in files:
        nets, comps, labels = altium_netlist(f)
        if len(nets) < 10:                          # printed without its nets
            continue
        net_of = {p: n for n, ps in nets.items() for p in ps}
        facts += rails(nets, comps, labels)
        gpio = lambda p: re.search(r"(?:GPIO|IO)_?(\d{1,2})(?!\d)", labels.get(p, ""))
        soc = next((n for n in names if n in comps), None) or max(
            comps, key=lambda c: (sum(bool(gpio(p)) for p in comps[c]) if len(comps[c]) >= 25 and not re.match(r"(?:J|P|H|CN)\d", c) else 0))
        functions = next((FUNCTIONS[n] for n in names if n in FUNCTIONS), {})
        for p in comps.get(soc, []):
            number_ = p.rsplit("-", 1)[1]
            if len(comps[soc]) in (56, 57) and "esp32s3" in names:
                n = S3_PINS.get(int(number_)) if number_.isdigit() else None
            else:
                n = int(gpio(p).group(1)) if gpio(p) else functions.get(labels.get(p, ""))
            if p not in net_of:
                continue
            m = re.fullmatch(r"(?:GPIO|IO|GP)_?(\d{1,2})", net_of[p])
            n = int(m.group(1)) if m else n         # a net named after its pin is surer than a label's place
            if n is None:
                continue
            net, seen = [net_of[p]], set()
            while net:                              # the net, and those behind a series resistor
                at = net.pop()
                if at in seen or len(nets.get(at, [])) > 20:    # a supply
                    continue
                seen.add(at)
                pins = [q for q in nets.get(at, []) if q != p]
                said = [(at, at)] + [(labels.get(q, ""), f"{at}: {q} {labels.get(q, '')}") for q in pins if re.match(r"(?:U|IC)\d", q)]
                hits = [(sheet_role(t), where) for t, where in said if sheet_role(t)]
                if hits:
                    facts.append(Fact(hits[0][0], n, hits[0][1]))
                    break
                for q in pins:
                    c = q.rsplit("-", 1)[0]
                    if re.match(r"R\d", c) and len(comps.get(c, [])) == 2 and len(seen) < 3:
                        net += [net_of[o] for o in comps[c] if o != q and o in net_of]
    return facts


READERS = {"c": read_c, "dts": read_dts, "board_manager": read_board_manager, "esphome": read_esphome, "flags": read_flags,
           "esphome_models": read_esphome_models, "m5unified": read_m5unified, "altium": read_altium}


# --- our wiring in the same vocabulary --------------------------------------------------------

DISPLAY_IDS = ("lcd", "oled", "epd", "tddi")
# chips that are one to a driver, or that answer alike: what a source calls one another may
# call by its family. (pattern of a source's name, the chips of ours it covers)
FAMILIES = [(r"ft5x06|ft3x67|ft5\d+|ft6\d+|ft3\d+|ft\w*", {"ft6336u", "ft5x06", "ft3168", "ft6146"}),
            (r"cst816\w*|cst820|cst\w*", {"cst816", "cst820", "cst9217", "cst9220", "cst3530", "cst226se"}),
            (r"gt911|gt1151|gt9\w*", {"gt911", "gt1151"}),
            (r"tca9554\w*|pca9554\w*|tca95\w*|pca955\w*|xl9555\w*|xl9535\w*|io_expander", {"tca9554", "pca9557", "tca9555", "xl9555", "xl9535"}),
            (r"st7789\w*|st7796\w*|st7735\w*", {"st7789", "st7789v2", "st7796", "st7735s"}),
            (r"ili9341|ili9342\w*|gc9a01|gc9107|st77916|spd2010|co5300|sh8601|axs15231b?|nv3\w+|jd9\w+|ek\w+|ssd\w+|sh1106",
             {"ili9341", "ili9342c", "gc9a01", "gc9107", "st77916", "spd2010", "co5300", "sh8601", "axs15231b", "nv3023",
              "nv3041a", "nv3030b", "jd9853", "jd9365", "jd9165", "ek79007", "ssd1306", "ssd1681", "ssd1677", "sh1106"}),
            (r"pcf85063\w*|pcf8563|bm8563|rx8\d+\w*|rx81\w*", {"pcf85063a", "pcf8563", "bm8563", "rx8130ce"}),
            (r"bmi270|bmi\w*|qmi8658\w*|mpu6886|mpu\w*|icm\w*|lsm6\w*", {"bmi270", "qmi8658", "mpu6886", "icm_42607_p", "lsm6ds3tr_c"})]


def ours(dev):
    """{role: {value: what of ours}} of a resolved device; `addr` holds {address: [chip]}."""
    w = dev.get("wiring", {})
    lines = w.get("lines", {})
    out = collections.defaultdict(dict)

    def put(r, line, what):
        pins = [line] if isinstance(line, int) else pinshare.gpio_pins(line, lines) if line is not None else []
        for p in pins:
            if p != 255 and p < 64:
                out[r].setdefault(p, what)

    parts = w.get("part", [])
    cards = {p["id"] for p in parts if p.get("chip") == "sdcard" or "SD" in str(p.get("part", ""))}
    pdm = {p["i2s"] for p in parts if p.get("chip") in pinshare.PDM and "i2s" in p}
    for b in w.get("bus", []):
        if b["id"] in pdm and "ws" in b:        # a PDM microphone's clock, which sources also call its SCK
            put("i2s.bclk", b["ws"], b["id"])
        kind, members = b["kind"], [p for p in parts if b["id"] in (p.get("bus"), p.get("spi"))]
        card = kind == "sdmmc" or (kind == "spi" and members and all(p["id"] in cards for p in members))
        names = {"i2c": "i2c", "i2s": "i2s", "uart": "modem", "sdmmc": "sd", "dvp": "cam", "csi": "cam", "spi": "spi"}.get(kind)
        for key in ("sda", "scl", "mclk", "bclk", "ws", "dout", "din", "tx", "rx", "clk", "cmd", "sclk", "mosi", "miso",
                    "xclk", "pclk", "vsync", "href"):
            if key in b:
                if names:
                    put(f"{names}.{key}", b[key], b["id"])
                if kind == "spi" and any(p["id"] in cards for p in members):
                    put({"sclk": "sd.clk", "mosi": "sd.cmd", "miso": "sd.d0"}.get(key), b[key], b["id"])
                if kind == "spi" and not card:
                    put(f"lcd.{key}", b[key], b["id"])
        if "wr" in b:
            put("lcd.wr", b["wr"], b["id"])
        for i, p in enumerate(b.get("data", [])):
            put({"sdmmc": f"sd.d{i}", "dvp": f"cam.d{i}", "i80": f"lcd.d{i}"}.get(kind, f"{kind}.{i}"), p, b["id"])
            if kind == "hub75":
                put(f"hub75.{'r1 g1 b1 r2 g2 b2 a b c d e lat oe clk'.split()[i]}", p, b["id"])
        if kind == "i80" and b.get("data"):
            put("lcd.mosi", b["data"][0], b["id"])
    for p in parts:
        what = ("lcd" if "dc" in p or "backlight" in p or "panel" in p or "glass" in p or p["id"] in DISPLAY_IDS else
                "touch" if p["id"] in ("touch", "tp") else "sd" if p["id"] in cards else "cam" if p["id"].startswith("camera") else p["id"])
        if what == "touch" and dev.get("look", {}).get("touch"):
            out["touch"]["panel"] = (p, dev["look"])
        for key in ("dc", "te", "busy", "int", "backlight", "pwdn", "reset", "enable"):
            put({"enable": "amp.enable"}.get(key, f"{what}.{key}") if key != "int" or what == "touch" else "chip.int", p.get(key), p["id"])
        if "reset" in p:
            put("reset", p["reset"], p["id"])
        put("sd.d3" if what == "sd" else "lcd.cs" if what == "lcd" else f"{what}.cs", p.get("cs"), p["id"])
        put("spi.cs", p.get("cs"), p["id"])
        put("i2s.dout", p.get("dout"), p["id"])
        put("i2s.din", p.get("din"), p["id"])
        for l in p.get("uart_lines", []):
            put(f"modem.{l['name'].lower()}", l["pin"], p["id"])
        for a in p.get("addresses", []) + ([p["address"]] if "address" in p else []):
            out["addr"].setdefault(a, []).append(p.get("chip") or p.get("part") or p["id"])
        if p.get("chip") in SUPPLY_PINS:
            out["rail"][p["chip"]] = {n: str(p.get("analog_supply" if n == "avdd" and "analog_supply" in p else "supply", "none")).split(".")[-1]
                                      for n in SUPPLY_PINS[p["chip"]][1].values()}
        if p.get("chip") or p.get("part"):
            out["chip"].setdefault(p.get("chip") or p.get("part"), p["id"])
    for name, line in lines.items():
        put("line", line, name)
        if name in ("backlight", "bl"):
            put("lcd.backlight", line, name)
        if name in ("speaker", "amp", "pa"):
            put("amp.enable", line, name)
    for k in w.get("key", []):
        for p in [k.get("pin"), *k.get("encoder", [])]:
            put("key", p, k["id"])
    for l in w.get("ladder", []):
        put("adc", l["pin"], "ladder")
    for s in w.get("strip", []):
        put("led", s["pin"], s["id"])
    if "coprocessor" in w:
        put("reset", w["coprocessor"]["enable"], "coprocessor")
    if "battery" in w:
        put("adc", w["battery"]["pin"], "battery")
    if "speaker" in w:
        put("speaker", w["speaker"], "speaker")
    for i in w.get("input", []):
        if i["to"].startswith("gpio"):
            put("input", int(i["to"][4:]), str(i["from"]))
    for pin, text in dev.get("expansion", []):
        out["header"].setdefault(pin, text)
    for port in dev.get("look", {}).get("ports", []):
        for pin, text in port.get("pins", []):
            out["header"].setdefault(pin, text)
    return out


# what a role of a source may be called in ours: an SPI bus is the display's, the card's or both;
# an OLED's DISPLAY_SDA is an I2C bus; a reset may be shared
ALSO = {"lcd.mosi": ("spi.mosi", "i2c.sda", "sd.cmd"), "lcd.sclk": ("spi.sclk", "i2c.scl", "lcd.wr"), "lcd.miso": ("spi.miso",),
        "lcd.cs": ("spi.cs",), "spi.cs": ("lcd.cs", "sd.d3"), "spi.mosi": ("sd.cmd", "lcd.d0", "led"), "spi.sclk": ("sd.clk", "lcd.sclk", "lcd.wr"),
        "spi.miso": ("sd.d0",), "sd.d3": ("spi.cs",), "sd.cmd": ("spi.mosi",), "sd.clk": ("spi.sclk",),
        "lcd.reset": ("reset",), "touch.reset": ("reset",), "touch.int": ("chip.int",), "chip.int": ("touch.int", "input"),
        "amp.enable": ("line",), "lcd.backlight": ("line",), "led": ("line",), "led.pwm": ("lcd.backlight", "led", "line", "speaker"),
        "adc": ("key", "input"), "i2s.dout": ("speaker",), "charge": ("input",), "key": ("adc", "touch.int", "input", "chip.int"), "speaker": ("i2s.dout",),
        "reset": ("lcd.reset", "touch.reset"), "cam.reset": ("reset",), "cam.pwdn": ("line",), "lcd.te": ("line",),
        "lcd.d1": ("spi.miso",), "modem.dtr": ("modem.mrdy",), "modem.ri": ("modem.srdy",),
        **{f"sd.d{i}": (f"lcd.d{i}",) for i in range(1, 4)}, "sd.d0": ("spi.miso", "lcd.d0")}
SKIP = ("", "?", "rgb", "lcd.rd", "chip")


def norm(text):
    return re.sub(r"[^a-z0-9]", "", text.lower())


def same_chip(theirs, chip):
    """Does the name a source gives a chip (a macro, a compatible, a driver class) mean ours?"""
    t, c = norm(theirs), norm(chip)
    if c in t or t in c:
        return True
    return any(re.search(p, t) and chip in fam for p, fam in FAMILIES)


def judge(fact, mine):
    """('agrees' | 'differs' | 'not wired', what of ours) of one fact against `ours`."""
    r, v, name = fact
    if r == "touch.map":
        panel = mine["touch"].get("panel")
        if not panel or not same_chip(name, panel[0].get("chip", "")):
            return "not wired", ""
        part, look = panel
        return "agrees" if touch_agrees(v, part, look) else "differs", f"size {part.get('size', look['touch'])}, mount {part.get('mount', {})}"
    if r == "rail":
        (chip, pin), rail = v.split()[0].split("."), v.split()[1]
        at = mine["rail"].get(chip)
        return ("agrees" if at[pin] == rail else "differs", f"{chip}.{pin} {at[pin]}") if at else ("not wired", "")
    if r == "addr":
        chips = [c for cs in mine["addr"].values() for c in cs]
        named = [c for c in chips if same_chip(re.sub(r"_?(?:I2C_)?_?ADDR(?:ESS)?", "", name), c)]
        for a in (v, v >> 1):           # ESP-IDF's codec drivers take the address in 8 bits
            if any(c in mine["addr"].get(a, []) for c in named) or (not named and a in mine["addr"]):
                return "agrees", f"{'/'.join(mine['addr'][a])} at {a:#x}"
        if named:
            at = [f"{a:#x}" for a, cs in mine["addr"].items() if set(cs) & set(named)]
            return "differs", f"{'/'.join(sorted(set(named)))} at {', '.join(at)}"
        return "not wired", ""
    roles = (r, *ALSO.get(r, ()))
    for q in roles:
        if v in mine.get(q, {}):
            return "agrees", f"{q} ({mine[q][v]})"
    if v in mine["header"]:
        return "agrees", f"header {mine['header'][v]}"
    if r == "header":
        return "not wired", ""
    if mine.get(r) and r not in ("key", "led", "adc", "line"):    # a board has several of those
        return "differs", f"{r} on {', '.join(str(p) for p in mine[r])}"
    others = [f"{q} ({w[v]})" for q, w in mine.items() if q not in ("addr", "chip", "rail", "header", "spi.cs", "reset") and v in w]
    if others and not all(o.startswith(("line", "input", "reset")) for o in others):
        return "differs", "GPIO is " + ", ".join(others)
    return "not wired", ""


def results(targets=()):
    """(family, device, source, Fact, verdict, ours) of every fact of the extract."""
    extract = json.loads(EXTRACT.read_text())["devices"]
    for family, dev in pinshare.devices(targets):
        mine = ours(dev)
        for source, facts in extract.get(dev["id"], {}).items():
            for f in facts:
                f = Fact(*f)
                if f.role not in SKIP:
                    yield (family, dev["id"], source, f, *judge(f, mine))


def check():
    """Errors: differences no `accept` entry explains, and entries that explain nothing."""
    accepts = tomllib.loads(MAP.read_text()).get("accept", [])
    used, errs, counts = set(), [], collections.Counter()
    for family, dev, source, f, verdict, mine in results():
        if verdict == "differs":
            hits = [i for i, a in enumerate(accepts) if dev in a["devices"] and source.split(":")[0] in a["sources"]
                    and f.role == a["role"] and f.value in a["values"]]
            used.update(hits)
            if hits:
                verdict = "accepted"
            else:
                errs.append(f"devices/{family}: {dev}: {source} has {f.role} {f.value} ({f.name}); ours: {mine}")
        counts[verdict] += 1
    errs += [f"{MAP.name}: accept entry {a} matches no difference" for i, a in enumerate(accepts) if i not in used]
    return errs, counts


# --- the sources -----------------------------------------------------------------------------

def fetch(root):
    """Shallow, sparse clones of the sources at their pinned commits, and the makers' schematics
    (each its own download, pinned by its hash)."""
    doc = tomllib.loads(MAP.read_text())
    for m in doc["map"]:
        at = root / m["source"] / m["files"][0]
        if "url" in m and not at.exists():
            at.parent.mkdir(parents=True, exist_ok=True)
            request = urllib.request.Request(m["url"], headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(request, timeout=120) as r:
                body = r.read()
            if hashlib.sha256(body).hexdigest() != m["sha256"]:
                print(f"{m['url']}: changed since it was read (sha256)", file=sys.stderr)
            at.write_bytes(body)
    for name, s in doc["source"].items():
        if not s["url"]:
            continue
        at = root / name
        if not (at / ".git").exists():
            at.mkdir(parents=True, exist_ok=True)
            git = lambda *a: subprocess.run(["git", "-C", str(at), *a], check=True)
            git("init", "-q")
            git("remote", "add", "origin", s["url"])
            git("sparse-checkout", "set", "--no-cone", *s["paths"])
            git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", s["commit"])
            git("checkout", "-q", "FETCH_HEAD")
        print(f"{name}: {s['commit'][:12]}")


def extract(root, only=()):
    """Read the sources again into tests/wiring/sources.json; the sources in `only` alone when it
    names some, the rest of the extract kept."""
    doc = tomllib.loads(MAP.read_text())
    devices = collections.defaultdict(dict)
    if only:
        for d, by in json.loads(EXTRACT.read_text())["devices"].items():
            devices[d] = {s: f for s, f in by.items() if s.split(":")[0] not in only}
    for m in doc["map"]:
        if only and m["source"] not in only:
            continue
        s = doc["source"][m["source"]]
        files = []
        for pattern in m["files"]:
            hits = sorted((root / m["source"]).glob(pattern))
            if not hits:
                print(f"{m['source']}: no {pattern}", file=sys.stderr)
            files += [h for h in hits if h.is_file()]
        facts = sorted(set(READERS[m.get("reader", s["reader"])](files, m.get("defines", []), m.get("names", []))))
        if m.get("turned"):
            facts = [f._replace(value=f"{f.value} {m['turned']}") if f.role == "touch.map" else f for f in facts]
        if not facts:
            print(f"{m['source']}: nothing read for {m['devices']} from {m['files']}", file=sys.stderr)
        key = m["source"] + (f":{m['label']}" if "label" in m else "")
        for d in m["devices"]:
            devices[d][key] = [list(f) for f in facts if f.role not in SKIP]
    body = ",\n".join(f'  {json.dumps(d)}: {{\n' + ",\n".join(f"   {json.dumps(s)}: {json.dumps(f)}" for s, f in sorted(by.items())) + "\n  }"
                      for d, by in sorted(devices.items()))
    EXTRACT.parent.mkdir(parents=True, exist_ok=True)
    EXTRACT.write_text('{\n "generated_by": "python3 scripts/wiring_sources.py --extract",\n "about": "[role, value, name in the '
                       'source] of each board definition scripts/wiring-sources.toml maps to a device",\n "devices": {\n' + body + "\n }\n}\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("targets", nargs="*")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--report", action="store_true")
    ap.add_argument("--differs", action="store_true", help="with --report: only the facts that differ")
    ap.add_argument("--fetch", metavar="DIR", type=pathlib.Path)
    ap.add_argument("--extract", metavar="DIR", type=pathlib.Path)
    ap.add_argument("--only", metavar="SOURCE", action="append", default=[], help="with --extract: read this source alone again")
    a = ap.parse_args()
    if a.fetch:
        fetch(a.fetch)
    if a.extract:
        extract(a.extract, a.only)
    if a.report:
        for family, dev, source, f, verdict, mine in results(a.targets):
            if verdict == "differs" or not a.differs:
                print(f"{verdict:9} {dev:30} {source:22} {f.role:14} {f.value:<4} {f.name:40} {mine}")
    if a.check:
        errs, counts = check()
        print("\n".join(errs + [", ".join(f"{n} {v}" for v, n in counts.most_common())]))
        sys.exit(1 if errs else 0)


if __name__ == "__main__":
    main()
