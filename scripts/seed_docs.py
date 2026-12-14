#!/usr/bin/env python3
"""Seed link-hub READMEs for chips and devices from the device research.

One-off generator: it writes crates/chips/src/<function>/<chip>/README.md,
devices/<vendor>/src/<family>/README.md, docs/devices.md and docs/components.md
from the research data (devices.json, components.json) plus the curated table below
(I2C addresses, a few modelling facts, official datasheets and reference drivers).
Do not re-run it over READMEs that have since been edited by hand.

    python3 -I scripts/seed_docs.py --research DIR [--cache links.json] [--check]

--check verifies every datasheet and driver link (GitHub paths through `gh api`, other
URLs with a ranged GET) and stores the result in the cache. Curated links that answer 404 are
dropped; links that came from the research are kept and marked dead.
"""
import argparse, json, os, re, subprocess, sys, datetime
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import urlparse, unquote

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TODAY = datetime.date.today().isoformat()

# ---------------------------------------------------------------- link helpers
GH = 'https://github.com/'
def esp_codec(x): return f'{GH}espressif/esp-adf/tree/master/components/esp_codec_dev/device/{x}'
def bsp(x): return f'{GH}espressif/esp-bsp/tree/master/components/{x}'
def bsp_lcd(x): return bsp(f'lcd/esp_lcd_{x}')
def bsp_touch(x): return bsp(f'lcd_touch/esp_lcd_touch_{x}')
def bsp_io(x): return bsp(f'io_expander/esp_io_expander_{x}')
def iot(x): return f'{GH}espressif/esp-iot-solution/tree/master/components/{x}'
def iot_lcd(x): return iot(f'display/lcd/esp_lcd_{x}')
def iot_touch(x): return iot(f'display/lcd_touch/esp_lcd_touch_{x}')
def gfx(x): return f'{GH}moononournation/Arduino_GFX/blob/master/src/display/Arduino_{x}.cpp'
def lgfx(x): return f'{GH}lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_{x}.hpp'
def lgfx_t(x): return f'{GH}lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_{x}.hpp'
def m5gfx(x): return f'{GH}m5stack/M5GFX/blob/master/src/lgfx/v1/panel/Panel_{x}.hpp'
def m5u(x): return f'{GH}m5stack/M5Unified/blob/master/src/utility/{x}'
def slib(x): return f'{GH}lewisxhe/SensorLib/blob/master/src/{x}'
def xpl(x): return f'{GH}lewisxhe/XPowersLib/blob/master/src/{x}'
def lx(x): return f'{GH}torvalds/linux/blob/master/{x}'
def xz(x): return f'{GH}78/xiaozhi-esp32/blob/main/main/audio/codecs/{x}'
def cam(x): return f'{GH}espressif/esp32-camera/blob/master/sensors/{x}.c'
def camsens(x): return f'{GH}espressif/esp-video-components/tree/master/esp_cam_sensor/sensors/{x}'
def idf(x): return f'{GH}espressif/esp-idf/blob/master/{x}'
def esp_doc(x): return f'https://www.espressif.com/sites/default/files/documentation/{x}'
def ti(x): return f'https://www.ti.com/lit/ds/symlink/{x}.pdf'
def st(x): return f'https://www.st.com/resource/en/datasheet/{x}.pdf'
def nxp(x): return f'https://www.nxp.com/docs/en/data-sheet/{x}.pdf'
def bosch(x): return f'https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/{x}.pdf'
M5DS = 'https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/'
GXEPD2 = f'{GH}ZinggJM/GxEPD2'

# Domains of chip makers: a datasheet hosted there counts as official.
OFFICIAL_DOMAINS = ['espressif.com', 'ti.com', 'nxp.com', 'st.com', 'bosch-sensortec.com', 'analog.com',
                    'invensense.tdk.com', 'sensirion.com', 'knowles.com', 'xmos.com', 'onsemi.com', 'diodes.com',
                    'epsondevice.com', 'liteon.com', 'everest-semi.com', 'wch-ic.com', 'aosong.com', 'memsic.com',
                    'cuidevices.com', 'ovt.com', 'quectel.com', 'monolithicpower.com', 'awinic.com', 'x-powers.com',
                    'qstcorp.com', 'galaxycore.com', 'sitronix.com.tw', 'focaltech-systems.com', 'goodix.com',
                    'hynitron.com', 'ilitek.com', 'solomon-systech.com', 'sdcard.org', 'nsiway.com.cn', 'injoinic.com',
                    'silergy.com', 'xinluda.com', 'chipone.com', 'himax.com.tw', 'raydium.com.tw', 'novatek.com.tw',
                    'jadard.com', 'parade.com', 'cellwise-semi.com']
OWN_PARTS_OF = {'M5PM1': 'm5stack', 'M5IOE1': 'm5stack'}  # parts whose maker is the board vendor

# ---------------------------------------------------------------- curated part data
# key: research part name. fields: addr, facts, ds [(label, url)], drv [urls], see (free text)
P = {}
def part(name, addr=None, facts=None, ds=(), drv=(), see=None):
    P[name] = dict(addr=addr, facts=facts, ds=list(ds), drv=list(drv), see=see)

# SoCs
for soc, slug, core in [('ESP32-S3', 'esp32-s3', 'dual Xtensa LX7, 240 MHz'), ('ESP32', 'esp32', 'dual Xtensa LX6, 240 MHz'),
                        ('ESP32-C6', 'esp32-c6', 'RISC-V, Wi-Fi 6 + BLE + 802.15.4'), ('ESP32-P4', 'esp32-p4', 'dual RISC-V 360-400 MHz, no radio'),
                        ('ESP32-C3', 'esp32-c3', 'single RISC-V 160 MHz, Wi-Fi 4 + BLE'), ('ESP32-C5', 'esp32-c5', 'RISC-V, dual-band Wi-Fi 6')]:
    part(soc, facts=core, ds=[('Datasheet', esp_doc(f'{slug}_datasheet_en.pdf')),
                              ('Technical reference manual (register map)', esp_doc(f'{slug}_technical_reference_manual_en.pdf')),
                              ('Product page', f'https://www.espressif.com/en/products/socs/{slug}')],
         drv=[f'{GH}espressif/esp-idf', f'{GH}esp-rs/esp-hal', f'{GH}espressif/qemu'])
P['ESP32']['facts'] += '. The SoC m5emu emulates today (crates/esp32, on top of esp32sim)'
P['ESP32-S3']['facts'] += '. Not emulated yet; the research ranks it the first model to add (111 of 121 good boards)'
P['ESP32-C6']['facts'] += '. Also used as the Wi-Fi co-processor of ESP32-P4 boards (ESP-Hosted over SDIO)'
P['ESP32-C5']['facts'] += '. Also used as a Wi-Fi co-processor of ESP32-P4 boards (ESP-Hosted over SDIO)'
P['ESP32-P4']['facts'] += '; Wi-Fi comes from an ESP32-C6/C5 over SDIO (ESP-Hosted)'
for s in ('ESP32-C6', 'ESP32-C5', 'ESP32-P4'):
    P[s]['drv'].append(f'{GH}espressif/esp-hosted-mcu')
part('ESP32-S31', facts='Newest Espressif SoC in the research (dual-core RISC-V); documents may be preliminary',
     ds=[('Product page', 'https://www.espressif.com/en/products/socs/esp32-s31'), ('Datasheet', esp_doc('esp32-s31_datasheet_en.pdf'))],
     drv=[f'{GH}espressif/esp-idf'])

# Codecs
EV = 'http://www.everest-semi.com/pdf/'
part('ES8311', addr='0x18 (0x19 with CE high)',
     facts='Mono codec, ADC + DAC. Chip ID registers 0xFD/0xFE read 0x83/0x11. The register map is in the separate ES8311 user guide. '
           'Can take its clock from SCLK when there is no MCLK. On many boards its DAC output is also the AEC reference (internal or wired into an ES7210 input)',
     ds=[('Product brief (Everest)', EV + 'ES8311%20PB.pdf'), ('Datasheet rev 7, copy hosted by Espressif', 'https://dl.espressif.com/dl/schematics/Audio_ES8311.pdf')],
     drv=[esp_codec('es8311'), bsp('es8311'), xz('es8311_audio_codec.cc'), lx('sound/soc/codecs/es8311.c')])
part('ES7210', addr='0x40-0x43 (AD0/AD1)',
     facts='Four-channel audio ADC with I2S/TDM output. On esp-box style boards MIC1/MIC2 are microphones and MIC3 carries the DAC output as the echo reference',
     ds=[('Product brief (Everest)', EV + 'ES7210%20PB.pdf'), ('Datasheet rev 21 (Waveshare copy)', 'https://files.waveshare.com/wiki/common/ES7210_DS.pdf')],
     drv=[esp_codec('es7210'), bsp('es7210'), xz('box_audio_codec.cc')])
part('ES8388', addr='0x10 (0x11 with CE high)', facts='Stereo codec; register-compatible with the ES8328 (Linux es8328 driver)',
     ds=[('Product brief (Everest)', EV + 'ES8388%20PB.pdf')],
     drv=[esp_codec('es8388'), xz('es8388_audio_codec.cc'), lx('sound/soc/codecs/es8328.c')])
part('ES7243E', facts='Stereo audio ADC (mics only)', ds=[('Product brief (Everest)', EV + 'ES7243E%20PB.pdf')], drv=[esp_codec('es7243e')])
part('ES8389', facts='Stereo codec, successor of the ES8388 class', ds=[('Product brief (Everest)', EV + 'ES8389%20PB.pdf')],
     drv=[esp_codec('es8389'), xz('es8389_audio_codec.cc'), lx('sound/soc/codecs/es8389.c')])
part('ES8156', facts='Stereo DAC only', ds=[('Product brief (Everest)', EV + 'ES8156%20PB.pdf')], drv=[esp_codec('es8156')])
part('ES8374', facts='Mono codec', ds=[('Product brief (Everest)', EV + 'ES8374%20PB.pdf')], drv=[esp_codec('es8374'), xz('es8374_audio_codec.cc')])
part('TLV320AIC3204', addr='0x18', facts='Stereo codec with paged registers (page select at register 0)',
     ds=[('Datasheet (TI)', ti('tlv320aic3204'))], drv=[lx('sound/soc/codecs/tlv320aic32x4.c')])
part('TLV320AIC3104', addr='0x18', ds=[('Datasheet (TI)', ti('tlv320aic3104'))], drv=[lx('sound/soc/codecs/tlv320aic3x.c')])
for p_ in ('PCM5101A', 'PCM5100A', 'PCM5102A'):
    part(p_, facts='Plain I2S stereo DAC in hardware mode: no control bus, so a model is an I2S sink',
         ds=[('Datasheet PCM510xA (TI)', ti('pcm5102a'))], drv=[lx('sound/soc/codecs/pcm5102a.c')])
part('PCM5122', addr='0x4C-0x4F', facts='I2S DAC with I2C control and paged registers', ds=[('Datasheet (TI)', ti('pcm5122'))],
     drv=[lx('sound/soc/codecs/pcm512x.c')])

# Amplifiers
PASSIVE_AMP = 'Analog amplifier with a GPIO enable at most: nothing for firmware to talk to, so no model is needed beyond the enable pin'
for p_ in ('NS4150B', 'AW8737A', 'SC8002B', 'APA2068', 'AW8010', 'MD8002A', 'NS8002', 'FM8002E', 'TPA6211A1'):
    part(p_, facts=PASSIVE_AMP)
P['TPA6211A1']['ds'] = [('Datasheet (TI)', ti('tpa6211a1'))]
I2S_AMP = 'I2S input class-D amplifier with no control bus: a model is an I2S TX sink (m5emu plays the Core2 NS4168 this way)'
part('I2S amp (part not named)', facts=I2S_AMP + '. Boards here name no part')
part('MAX98357A', facts=I2S_AMP, ds=[('Datasheet (Analog Devices)', 'https://www.analog.com/media/en/technical-documentation/data-sheets/MAX98357A-MAX98357B.pdf')],
     drv=[lx('sound/soc/codecs/max98357a.c')])
part('NS4168', facts=I2S_AMP)
part('AW88298', addr='0x36', facts='Smart amplifier: I2S audio in, I2C control (CoreS3). esp_codec_dev checks the ID register 0x00 (0x1852)',
     drv=[esp_codec('aw88298'), m5u('Speaker_Class.inl')])
part('AW87559', facts='Class-K amplifier with I2C configuration and analog input')
part('TAS2780', facts='Smart amplifier, I2S/TDM in, I2C control', ds=[('Datasheet (TI)', ti('tas2780'))], drv=[lx('sound/soc/codecs/tas2780.c')])
part('TAS5805M', addr='0x2C-0x2F', facts='Stereo class-D amplifier with DSP, I2S in, I2C control (books/pages)',
     ds=[('Datasheet (TI)', ti('tas5805m'))], drv=[esp_codec('tas5805m'), lx('sound/soc/codecs/tas5805m.c')])

# Microphones
ANALOG_MIC = 'Analog MEMS microphone into a codec input: passive, no model needed'
for p_ in ('MSM381A3729H9BPC', 'ZTS6216', 'LMA3729T381-OY3S', 'LMA2718B381-OA7', 'AOS3729A-T42', 'AP2718AT', 'B4013AM422-42',
           'CDX4013', 'GMI4013S2C40DB', 'GMI4015P-2C-42DB', 'LMA2718B331-OE1'):
    part(p_, facts=ANALOG_MIC)
I2S_MIC = 'I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots, L/R pin selects the slot)'
part('I2S mic (part not named)', facts=I2S_MIC + '. Boards here name no part')
part('INMP441', facts=I2S_MIC, ds=[('Datasheet (TDK)', 'https://invensense.tdk.com/wp-content/uploads/2015/02/INMP441.pdf')])
part('ICS-43434', facts=I2S_MIC, ds=[('Datasheet (TDK)', 'https://invensense.tdk.com/wp-content/uploads/2016/02/DS-000069-ICS-43434-v1.2.pdf')])
part('SPH0645LM4H-B', facts=I2S_MIC, ds=[('Datasheet (Knowles)', 'https://www.knowles.com/docs/default-source/model-downloads/sph0645lm4h-b-datasheet-rev-c.pdf')])
part('MSM261S4030H0R', facts=I2S_MIC)
PDM_MIC = 'PDM microphone: clock in, 1-bit data out; the ESP32 I2S peripheral decimates it in PDM RX mode (m5emu does this for the SPM1423)'
part('PDM mic (part not named)', facts=PDM_MIC + '. Boards here name no part')
for p_ in ('SPM1423HM4H-B', 'MSM261D4030H1CPM', 'MSM261DHP006', 'CMM-4030DT-261280', 'T3902', 'MP34DT05-A'):
    part(p_, facts=PDM_MIC)
P['MP34DT05-A']['ds'] = [('Datasheet (ST)', st('mp34dt05-a'))]

# Displays
CMDSET = 'MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A'
part('ST7789', facts=f'SPI (or 8080) TFT controller, 240x320 frame memory; smaller panels sit at an offset in it. {CMDSET}; RDDID 0x04. m5emu: a PanelSpec in the panel model (ST7789V2 135x240)',
     ds=[('ST7789V datasheet v1.3, copy hosted by Espressif', 'https://dl.espressif.com/dl/schematics/LCD_ST7789.pdf'),
         ('ST7789V3 datasheet (Waveshare copy)', 'https://files.waveshare.com/wiki/common/ST7789V3_V0.1.pdf')],
     drv=[idf('components/esp_lcd/src/esp_lcd_panel_st7789.c'), gfx('ST7789'), lgfx('ST7789'), lx('drivers/gpu/drm/panel/panel-sitronix-st7789v.c'),
          lx('drivers/staging/fbtft/fb_st7789v.c')])
part('ST7735', facts=f'SPI TFT controller, 132x162 frame memory. {CMDSET}. m5emu: a PanelSpec (ST7735S 80x160 on the StickC)',
     ds=[('ST7735R datasheet (Adafruit copy)', 'https://cdn-shop.adafruit.com/datasheets/ST7735R_V0.2.pdf')],
     drv=[gfx('ST7735'), lgfx('ST7735'), lx('drivers/gpu/drm/sitronix/st7735r.c'), lx('drivers/staging/fbtft/fb_st7735r.c')])
part('ST7796', facts=f'SPI TFT controller, 320x480. {CMDSET}', drv=[bsp_lcd('st7796'), gfx('ST7796'), lgfx('ST7796')])
part('ST77916', facts='QSPI TFT controller (360x360 round panels): commands and pixels over 1-4 lines, frame memory inside', drv=[iot_lcd('st77916'), gfx('ST77916'), lgfx('ST77916')])
part('ST77922', facts='QSPI controller with integrated touch', drv=[iot_lcd('st77922')])
part('ST7701S', facts='RGB (or MIPI-DSI) panel driver: initialised over 3-wire SPI, then pixels stream on the RGB bus with no frame memory in the chip',
     drv=[iot_lcd('st7701'), lx('drivers/gpu/drm/panel/panel-sitronix-st7701.c')])
part('ST7703', facts='MIPI-DSI panel driver', drv=[iot_lcd('st7703'), lx('drivers/gpu/drm/panel/panel-sitronix-st7703.c')])
part('ST7262', facts='RGB panel driver; the ESP32-S3 streams pixels from PSRAM through its LCD_CAM RGB interface',
     drv=[idf('components/esp_lcd/rgb/esp_lcd_panel_rgb.c')])
part('ST7102', facts='MIPI-DSI panel driver')
part('ST7121', facts='MIPI-DSI panel driver (a Tab5 panel revision)', drv=[iot_lcd('st7121')])
part('ST7123', facts='MIPI-DSI panel driver with integrated touch (a Tab5 panel revision)', drv=[iot_lcd('st7123'), iot_touch('st7123')])
part('ST7305', facts='Reflective (RLCD) monochrome controller over SPI; the research notes the datasheet resolution (264x320) does not match the 400x300 panel')
part('CO5300', facts='QSPI AMOLED controller (466x466 and similar), frame memory inside', drv=[iot_lcd('co5300'), gfx('CO5300'), m5gfx('CO5300')])
part('SH8601', facts='QSPI AMOLED controller, frame memory inside', drv=[iot_lcd('sh8601'), gfx('SH8601'), lgfx('SH8601Z')])
part('AXS15231B', addr='touch at 0x3B', facts='QSPI display controller with integrated touch (touch read over I2C)', drv=[iot_lcd('axs15231b'), gfx('AXS15231B')])
part('SPD2010', addr='touch at 0x53', facts='QSPI display controller with integrated touch', drv=[iot_lcd('spd2010'), iot_touch('spd2010'), gfx('SPD2010')])
part('NV3041A', facts='QSPI TFT controller (480x272)', drv=[gfx('NV3041A'), lgfx('NV3041A')])
part('NV3023', facts='SPI TFT controller', drv=[gfx('NV3023')])
part('NV3030B', facts='SPI TFT controller')
part('GC9A01', facts=f'SPI TFT controller for 240x240 round panels. {CMDSET}', ds=[('GC9A01A datasheet (BuyDisplay copy)', 'https://www.buydisplay.com/download/ic/GC9A01A.pdf')],
     drv=[bsp_lcd('gc9a01'), gfx('GC9A01'), lgfx('GC9A01')])
part('GC9107', facts='SPI TFT controller (128x128)', drv=[iot_lcd('gc9107'), gfx('GC9107')])
part('GC9D01N', facts='SPI TFT controller (160x160 round)', drv=[iot_lcd('gc9d01'), gfx('GC9D01')])
part('GC9503', facts='RGB panel driver initialised over 3-wire SPI', drv=[bsp_lcd('gc9503')])
part('GC9309NA', facts='SPI TFT controller')
part('ILI9341', facts=f'SPI TFT controller, 240x320. {CMDSET}', ds=[('Datasheet (Adafruit copy)', 'https://cdn-shop.adafruit.com/datasheets/ILI9341.pdf')],
     drv=[bsp_lcd('ili9341'), gfx('ILI9341'), lgfx('ILI9341'), lx('drivers/gpu/drm/tiny/ili9341.c')])
part('ILI9342C', facts=f'SPI TFT controller, 320x240 (the ILI9341 with landscape scan). {CMDSET}. m5emu: a PanelSpec (Core, Core2); RDDID low byte 0xE3 on the Core2',
     ds=[('Datasheet (M5Stack copy)', M5DS + 'ILI9342C-ILITEK.pdf')], drv=[gfx('ILI9342'), lgfx('ILI9342'), m5gfx('ILI9342')])
part('ILI9486', facts='SPI/8080 TFT controller, 320x480', drv=[gfx('ILI9486'), lx('drivers/gpu/drm/tiny/ili9486.c'), lx('drivers/staging/fbtft/fb_ili9486.c')])
part('ILI9881C', facts='MIPI-DSI panel driver (first Tab5 panel)', drv=[bsp_lcd('ili9881c'), lx('drivers/gpu/drm/panel/panel-ilitek-ili9881c.c')])
part('JD9853', facts='SPI TFT controller', drv=[m5gfx('JD9853'), lgfx('JD9853')])
part('JD9165', facts='MIPI-DSI panel driver', drv=[iot_lcd('jd9165')])
part('EK79007', facts='MIPI-DSI panel driver (1024x600)', drv=[iot_lcd('ek79007')])
part('HI8561', facts='MIPI-DSI panel driver with touch (TDDI)', drv=[slib('TouchDrvHI8561.hpp')])
part('RM69A10', facts='MIPI-DSI AMOLED driver')
part('SSD1306', addr='0x3C or 0x3D (I2C)', facts='Monochrome OLED controller 128x64, page-addressed GDDRAM; I2C control byte 0x00 = command, 0x40 = data',
     ds=[('Datasheet (Adafruit copy)', 'https://cdn-shop.adafruit.com/datasheets/SSD1306.pdf')],
     drv=[idf('components/esp_lcd/src/esp_lcd_panel_ssd1306.c'), gfx('SSD1306'), lgfx('SSD1306'), lx('drivers/gpu/drm/solomon/ssd130x.c')])
part('SH1106', addr='0x3C (I2C)', facts='Monochrome OLED controller, 132x64 RAM (SSD1306-like, page addressing only)',
     drv=[gfx('SH1106'), lx('drivers/gpu/drm/solomon/ssd130x.c'), lx('drivers/staging/fbtft/fb_sh1106.c')])
EPD = 'E-paper controller over SPI with a BUSY pin; firmware writes a frame to RAM, then triggers a refresh and waits on BUSY'
part('SSD1681', facts=EPD + ' (200x200)', drv=[bsp_lcd('ssd1681'), GXEPD2])
part('SSD1677', facts=EPD + ' (up to 800x480)', drv=[m5gfx('SSD1677'), GXEPD2])
part('SSD16xx (exact IC unverified)', facts=EPD + '. The research could not pin the exact SSD16xx part', drv=[GXEPD2])
part('SSD2683', facts=EPD)
part('SSD2677', facts=EPD)
part('FM6126A', facts='HUB75 LED matrix row/column driver: the ESP32 shifts RGB data out in parallel (I2S/LCD DMA); no register model beyond the shift chain',
     drv=[f'{GH}mrcodetastic/ESP32-HUB75-MatrixPanel-DMA'])

# Touch
part('CST816', addr='0x15', facts='Gesture at 0x01, finger count at 0x02, X/Y from 0x03; chip ID at 0xA7 (0xB4 CST816S, 0xB5 CST816T, 0xB6 CST816D). Sleeps after a while and answers again only after a touch or reset',
     ds=[('CST816S datasheet (Waveshare copy)', 'https://files.waveshare.com/upload/5/51/CST816S_Datasheet_EN.pdf'),
         ('CST816S datasheet v1.3 (BuyDisplay copy)', 'https://www.buydisplay.com/download/ic/DS-CST816S_DS_V1.3.pdf')],
     drv=[bsp_touch('cst816s'), lx('drivers/input/touchscreen/hynitron-cst816x.c'), slib('TouchDrvCSTXXX.hpp'), lgfx_t('CSTxxx')])
part('CST820', addr='0x15', facts='Hynitron touch controller close to the CST816; the research leaves open whether one model can serve both',
     drv=[slib('TouchDrvCSTXXX.hpp'), lgfx_t('CSTxxx')])
part('CST3530', facts='Hynitron touch controller')
part('CST9220', facts='Hynitron touch controller', drv=[iot_touch('cst9220')])
part('CST9217', facts='Hynitron touch controller', drv=[slib('TouchDrvCSTXXX.hpp')])
part('CST226SE', facts='Hynitron touch controller', drv=[slib('TouchDrvCSTXXX.hpp')])
part('GT911', addr='0x5D or 0x14 (chosen by the INT level at reset)',
     facts='16-bit register addresses. Product ID "911" at 0x8140, status at 0x814E (bit 7 = data ready, firmware writes 0 to clear), points from 0x814F; config block 0x8047-0x80FF with checksum',
     drv=[bsp_touch('gt911'), lx('drivers/input/touchscreen/goodix.c'), slib('TouchDrvGT911.hpp'), lgfx_t('GT911')])
part('GT1151', addr='0x14', facts='Goodix touch controller (GT911-like protocol)', drv=[bsp_touch('gt1151'), lx('drivers/input/touchscreen/goodix.c')])
part('GT9895', facts='Goodix Berlin-series touch controller', drv=[slib('TouchDrvGT9895.hpp'), lx('drivers/input/touchscreen/goodix_berlin_core.c')])
FT = 'TD_STATUS at 0x02 (point count), points from 0x03 in 6-byte records; chip ID at 0xA3, vendor ID at 0xA8'
part('FT6336', addr='0x38', facts=FT + '. m5emu models the FT6336U (Core2); the model also stands for the FT5x06/FT6x36 family',
     ds=[('FT6336U application note (register map, Core Electronics copy)', 'https://core-electronics.com.au/attachments/localcontent/FT6336UAppNote_192908d4091.pdf')],
     drv=[bsp_touch('ft5x06'), iot_touch('ft6336u'), lx('drivers/input/touchscreen/edt-ft5x06.c'), slib('TouchDrvFT6X36.hpp'), lgfx_t('FT5x06')])
part('FT5x06', addr='0x38', facts=FT, drv=[bsp_touch('ft5x06'), lx('drivers/input/touchscreen/edt-ft5x06.c'), lgfx_t('FT5x06')])
part('FT3168', addr='0x38', facts=FT + ' (FocalTech FT5x06/FT6x36 protocol)', drv=[bsp_touch('ft5x06'), slib('TouchDrvFocalTech.hpp')])
part('FT6146', addr='0x38', facts=FT, drv=[bsp_touch('ft5x06'), slib('TouchDrvFocalTech.hpp')])
part('TT21100', addr='0x24', facts='Parade touch controller (ESP32-S3-BOX)', drv=[bsp_touch('tt21100')])
part('XPT2046', facts='Resistive touch ADC on SPI (ADS7846-compatible): one command byte, 12-bit result',
     ds=[('Datasheet (BuyDisplay copy)', 'https://www.buydisplay.com/download/ic/XPT2046.pdf')],
     drv=[lx('drivers/input/touchscreen/ads7846.c'), lgfx_t('XPT2046'), f'{GH}atanisoft/esp_lcd_touch_xpt2046'])
part('CHSC5432', facts='Chipsemi touch controller', drv=[slib('TouchDrvChipshine.hpp')])
part('MPR121', addr='0x5A-0x5D', facts='12-electrode capacitive touch sensor (keys, not a panel)', ds=[('Datasheet (NXP)', nxp('MPR121'))],
     drv=[lx('drivers/input/keyboard/mpr121_touchkey.c'), f'{GH}adafruit/Adafruit_MPR121'])
part('PT2042AD4', facts='Capacitive touch key IC; on the Echo Pyramid it is read through an STM32G030 co-processor')
part('Si12T', facts='Capacitive touch key IC')

# Power
PASSIVE_CHG = 'Linear Li-ion charger without a data bus: no model needed; firmware sees at most a charge-status pin or a battery ADC divider'
for p_ in ('ETA6098', 'TP4054', 'TP4057', 'LGS4056', 'AP5056', 'ME4055', 'MP2636', 'CS8501', 'EA3036', 'ET9742', 'ETA6003', 'HM6245',
           'IP2326', 'ME4054B', 'TP5000'):
    part(p_, facts=PASSIVE_CHG)
P['EA3036']['facts'] = 'Triple buck regulator without a data bus: no model needed'
P['CS8501']['facts'] = 'Boost converter without a data bus: no model needed'
P['ET9742']['facts'] = 'Power switch / charger without a data bus: no model needed'
part('AXP2101', addr='0x34', facts='PMIC with 4 DC-DC + 11 LDO, charger and fuel gauge; chip ID register 0x03 reads 0x4A. Modelled in m5emu (Core2 v1.1+, the host-facing PowerChip trait)',
     ds=[('Datasheet v1.4 (whycan copy)', 'https://whycan.com/files/members/7106/AXP2101_Datasheet_V1.4.pdf'),
         ('Datasheet (Waveshare copy)', 'https://files.waveshare.com/wiki/common/X-power-AXP2101_SWcharge_V1.0.pdf')],
     drv=[xpl('XPowersAXP2101.tpp'), m5u('power/AXP2101_Class.inl')])
part('AXP192', addr='0x34', facts='PMIC (Core2 v1.0, StickC); chip ID register 0x03 reads 0x03. Modelled in m5emu',
     ds=[('Datasheet (M5Stack copy)', M5DS + 'AXP192_datasheet_en.pdf')],
     drv=[xpl('XPowersAXP192.tpp'), m5u('power/AXP192_Class.inl'), lx('drivers/mfd/axp20x.c')])
part('IP5306', addr='0x75 (I2C variant only)', facts='Power bank SoC; the I2C variant (M5Stack Core) exposes charge state and the power-key behaviour. Modelled in m5emu',
     drv=[m5u('power/IP5306_Class.inl')])
part('BQ27220', addr='0x55', facts='Single-cell fuel gauge, 2-byte standard commands (voltage 0x08, SOC 0x2C)',
     ds=[('Datasheet (TI)', ti('bq27220'))], drv=[iot('sensors/battery_fuel_gauge/bq27220'), slib('GaugeBQ27220.hpp'), m5u('power/BQ27220_Class.inl'), lx('drivers/power/supply/bq27xxx_battery.c')])
part('M5PM1', facts='M5Stack power-management MCU (firmware on a Puya PY32L020): power key, rails, wake sources', drv=[m5u('power/M5PM1_Class.inl')])
part('INA226', addr='0x40-0x4F', facts='Current/voltage monitor', ds=[('Datasheet (TI)', ti('ina226'))], drv=[lx('drivers/hwmon/ina2xx.c'), m5u('power/INA226_Class.inl')])
part('INA3221', addr='0x40-0x43', facts='Three-channel current/voltage monitor (Core2 v1.1). Modelled in m5emu', ds=[('Datasheet (TI)', ti('ina3221'))],
     drv=[lx('drivers/hwmon/ina3221.c'), m5u('power/INA3221_Class.inl')])
part('SY6970', addr='0x6A', facts='Switch-mode charger with I2C (BQ25895-like register map)', drv=[xpl('PowersSY6970.tpp')])
part('BQ25616', facts='Switch-mode charger with I2C', ds=[('Datasheet (TI)', ti('bq25616'))])
part('ADC081C02x', addr='0x50-0x5A', facts='8-bit I2C ADC (battery voltage)', ds=[('Datasheet (TI)', ti('adc081c021'))], drv=[lx('drivers/iio/adc/ti-adc081c.c')])
part('CW2017', facts='CellWise fuel gauge')
part('FUSB302B', addr='0x22', facts='USB-C PD controller', ds=[('Datasheet (onsemi)', 'https://www.onsemi.com/pdf/datasheet/fusb302b-d.pdf')],
     drv=[lx('drivers/usb/typec/tcpm/fusb302.c')])
part('TG28', facts='Power IC named in xiaozhi board code only; function unverified')

# RTC
part('PCF85063A', addr='0x51', facts='BCD time registers from 0x04 (seconds, bit 7 = OS flag); control at 0x00-0x01, alarm 0x0B-0x0F, timer 0x10-0x11',
     ds=[('Datasheet (NXP)', nxp('PCF85063A')), ('Product page (NXP)', 'https://www.nxp.com/products/PCF85063A')],
     drv=[lx('drivers/rtc/rtc-pcf85063.c'), slib('SensorPCF85063.hpp')])
part('PCF8563', addr='0x51', facts='BCD time registers from 0x02 (seconds, bit 7 = VL flag). m5emu models it as BM8563 (same register map)',
     ds=[('Datasheet (NXP)', nxp('PCF8563'))], drv=[lx('drivers/rtc/rtc-pcf8563.c'), slib('SensorPCF8563.hpp')])
part('BM8563', addr='0x51', facts='PCF8563 register-compatible RTC (Core2, StickC). Modelled in m5emu',
     drv=[m5u('rtc/PCF8563_Class.inl'), lx('drivers/rtc/rtc-pcf8563.c')], see='PCF8563')
part('RX8130CE', addr='0x32', facts='Epson RTC with backup-battery switch', ds=[('Product page (Epson)', 'https://www5.epsondevice.com/en/products/rtc/rx8130ce.html')],
     drv=[m5u('rtc/RX8130_Class.inl'), lx('drivers/rtc/rtc-ds1307.c')])
part('RX8025T', addr='0x32', ds=[('Product page (Epson)', 'https://www5.epsondevice.com/en/products/rtc/rx8025t.html')], drv=[lx('drivers/rtc/rtc-rx8025.c')])

# Motion
part('QMI8658', addr='0x6B (0x6A with SA0 low)', facts='6-axis IMU; WHO_AM_I register 0x00 reads 0x05',
     ds=[('QMI8658A datasheet rev A (Waveshare copy)', 'https://files.waveshare.com/upload/5/5f/QMI8658A_Datasheet_Rev_A.pdf')],
     drv=[slib('SensorQMI8658.hpp')])
part('BMI270', addr='0x68 (0x69)', facts='6-axis IMU; chip ID register 0x00 reads 0x24. Firmware uploads an 8 KB config blob before the sensor runs (INTERNAL_STATUS 0x21 then reports init OK). Modelled in m5emu',
     ds=[('Datasheet (Bosch)', bosch('bst-bmi270-ds000'))],
     drv=[f'{GH}boschsensortec/BMI270_SensorAPI', bsp('sensors/bmi270'), m5u('imu/BMI270_Class.inl'), lx('drivers/iio/imu/bmi270/bmi270_core.c')])
part('BMM150', addr='0x10-0x13', facts='Magnetometer; chip ID register 0x40 reads 0x32 once the power bit (0x4B) is set',
     ds=[('Datasheet (Bosch)', bosch('bst-bmm150-ds001'))],
     drv=[f'{GH}boschsensortec/BMM150_SensorAPI', iot('sensors/magnetometer/bmm150'), m5u('imu/BMM150_Class.inl'), lx('drivers/iio/magnetometer/bmc150_magn.c')])
part('BMM350', addr='0x14-0x15', facts='Magnetometer', ds=[('Datasheet (Bosch)', bosch('bst-bmm350-ds001'))],
     drv=[f'{GH}boschsensortec/BMM350_SensorAPI', iot('sensors/magnetometer/bmm350')])
part('MPU6886', addr='0x68', facts='6-axis IMU (Core2 v1.0, StickC, Gray); WHO_AM_I register 0x75 reads 0x19. Modelled in m5emu', drv=[m5u('imu/MPU6886_Class.inl')])
part('LIS2DH12', addr='0x18 or 0x19', facts='Accelerometer; WHO_AM_I register 0x0F reads 0x33', ds=[('Datasheet (ST)', st('lis2dh12'))],
     drv=[iot('sensors/imu/lis2dh12'), lx('drivers/iio/accel/st_accel_core.c')])
part('SC7A20', addr='0x18 or 0x19', facts='Accelerometer with a LIS2DH12-style register map (WHO_AM_I differs)')
part('LSM6DS3TR-C', addr='0x6A or 0x6B', facts='6-axis IMU; WHO_AM_I register 0x0F reads 0x6A', ds=[('Datasheet (ST)', st('lsm6ds3tr-c'))],
     drv=[m5u('imu/LSM6DS3TRC_Class.inl'), lx('drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c')])
part('ICM-42607-P', addr='0x68 or 0x69', facts='6-axis IMU of the ICM-42670 family (ESP32-S3-BOX-3)', drv=[bsp('sensors/icm42670')])
part('ICM-20948', addr='0x68 or 0x69', facts='9-axis IMU; WHO_AM_I register 0x00 reads 0xEA (register banks)',
     ds=[('Datasheet (TDK)', 'https://invensense.tdk.com/wp-content/uploads/2016/06/DS-000189-ICM-20948-v1.3.pdf')])
part('MMC5603', addr='0x30', facts='Magnetometer')
part('MXC6655XA', addr='0x15', facts='Accelerometer')
part('QMA6100P', facts='Accelerometer', drv=[bsp('qma6100p')])
part('QMA7981', facts='Accelerometer')
part('QMC5883L', addr='0x0D', facts='Magnetometer', drv=[slib('SensorQMC5883L.hpp')])

# IO expanders
part('TCA9554', addr='0x20-0x27 (TCA9554A: 0x38-0x3F)', facts='8-bit GPIO expander, four registers: 0 input, 1 output, 2 polarity, 3 configuration (1 = input, resets to 0xFF). Boards use it for LCD reset, power latches and amp enable',
     ds=[('Datasheet (TI)', ti('tca9554'))], drv=[bsp_io('tca9554'), lx('drivers/gpio/gpio-pca953x.c')])
part('PCA9557', addr='0x18-0x1F', facts='8-bit GPIO expander with the TCA9554 register layout, but polarity resets to 0xF0 and there is no interrupt',
     ds=[('Datasheet (NXP)', nxp('PCA9557'))], drv=[lx('drivers/gpio/gpio-pca953x.c')])
T16 = '16-bit GPIO expander, eight registers: input 0/1, output 2/3, polarity 4/5, configuration 6/7'
part('TCA9555', addr='0x20-0x27', facts=T16, ds=[('Datasheet (TI)', ti('tca9555'))], drv=[bsp_io('tca95xx_16bit'), lx('drivers/gpio/gpio-pca953x.c')])
part('XL9555', addr='0x20-0x27', facts=T16 + ' (TCA9555 clone)', drv=[bsp_io('tca95xx_16bit'), slib('ExtensionIOXL9555.hpp')])
part('XL9535', addr='0x20-0x27', facts=T16 + ' (TCA9535 clone)', drv=[bsp_io('tca95xx_16bit')])
part('PI4IOE5V6408', addr='0x43 or 0x44', facts='8-bit GPIO expander with its own register map (ID at 0x01, direction 0x03, output 0x05, high-Z 0x07, input 0x0F)',
     ds=[('Datasheet (Diodes)', 'https://www.diodes.com/assets/Datasheets/PI4IOE5V6408.pdf')], drv=[bsp_io('pi4ioe5v6408'), m5u('PI4IOE5V6408_Class.inl')])
part('AW9523B', addr='0x58-0x5B', facts='16-bit GPIO expander with LED current drive; ID register 0x10 reads 0x23 (CoreS3)',
     ds=[('Datasheet (M5Stack copy)', M5DS + 'K128%20CoreS3/AW9523B.PDF')], drv=[bsp_io('aw9523'), lx('drivers/pinctrl/pinctrl-aw9523.c')])
part('M5IOE1', facts='M5Stack IO-expander MCU (firmware on a Puya PY32L020)', drv=[bsp_io('m5ioe1'), m5u('M5IOE1_Class.inl')])
CH = 'WCH RISC-V MCU running Waveshare expander firmware: the register map is whatever Waveshare\'s demo code uses, not a standard part'
part('CH32V003 (Waveshare expander firmware)', facts=CH, ds=[('CH32V003 product page (WCH)', 'https://www.wch-ic.com/products/CH32V003.html')])
part('CH32V006 (Waveshare expander firmware)', facts=CH, ds=[('CH32V006 product page (WCH)', 'https://www.wch-ic.com/products/CH32V006.html')])
part('STM32G030 (co-processor)', facts='STM32 MCU with board-specific firmware (Echo Pyramid touch and LEDs): model the firmware\'s I2C protocol, not the MCU',
     ds=[('Datasheet (ST)', st('stm32g030c6'))])
part('STM8 (co-processor)', facts='STM8 MCU with board-specific firmware: model the firmware\'s protocol, not the MCU')

# Camera
part('OV2640', addr='0x30 (SCCB)', facts='2 MP DVP sensor with JPEG output; register banks selected by 0xFF; PID 0x0A/0x0B reads 0x26/0x42',
     drv=[cam('ov2640'), camsens('ov2640'), lx('drivers/media/i2c/ov2640.c')])
part('OV3660', addr='0x3C (SCCB)', facts='3 MP DVP sensor, 16-bit register addresses', drv=[cam('ov3660'), camsens('ov3660')])
part('OV5640', addr='0x3C (SCCB)', facts='5 MP DVP/MIPI sensor, 16-bit register addresses; chip ID 0x300A/0x300B reads 0x56/0x40',
     ds=[('Datasheet (SparkFun copy)', 'https://cdn.sparkfun.com/datasheets/Sensors/LightImaging/OV5640_datasheet.pdf')],
     drv=[cam('ov5640'), camsens('ov5640'), lx('drivers/media/i2c/ov5640.c')])
part('OV5647', addr='0x36 (SCCB)', facts='5 MP MIPI-CSI sensor (ESP32-P4 boards)', drv=[camsens('ov5647'), lx('drivers/media/i2c/ov5647.c')])
part('OV3640', addr='0x3C (SCCB)', facts='3 MP DVP sensor', drv=[cam('ov3640'), camsens('ov3640')])
part('OV2710', facts='2 MP sensor', drv=[camsens('ov2710')])
part('GC0308', addr='0x21 (SCCB)', facts='VGA DVP sensor', drv=[cam('gc0308'), camsens('gc0308')])
part('GC2145', addr='0x3C (SCCB)', facts='2 MP DVP sensor', drv=[cam('gc2145'), camsens('gc2145'), lx('drivers/media/i2c/gc2145.c')])
part('BF3901', facts='VGA sensor', drv=[camsens('bf3901')])
part('SC101IOT', facts='1 MP DVP sensor', drv=[cam('sc101iot'), camsens('sc101iot')])
part('SC2336', facts='2 MP MIPI-CSI sensor', drv=[camsens('sc2336')])
part('SC2356', facts='2 MP MIPI-CSI sensor')

# Modems, DSPs
part('ML307', facts='LTE Cat.1 module driven with AT commands over UART: a model is an AT responder plus a data path', drv=[f'{GH}78/esp-ml307'])
part('EC801E', facts='LTE Cat.1 module, AT commands over UART', ds=[('Product page (Quectel)', 'https://www.quectel.com/product/lte-ec801e-cn-cat-1-bis/')], drv=[f'{GH}78/esp-ml307'])
part('NT26', facts='LTE Cat.1 module, AT commands over UART', drv=[f'{GH}78/esp-ml307'])
part('XU316', facts='XMOS xcore.ai running voice firmware (AEC, NS, beamforming): the ESP32 gets processed audio over I2S; control over I2C or SPI',
     ds=[('xcore.ai product page (XMOS)', 'https://www.xmos.com/xcore-ai')], drv=[f'{GH}respeaker/ReSpeaker_Lite'])
part('XVF3800', facts='XMOS voice processor (4-mic array, AEC): I2S audio, I2C control',
     ds=[('Product page (XMOS)', 'https://www.xmos.com/xvf3800')], drv=[f'{GH}respeaker/reSpeaker_XVF3800_USB_4MIC_ARRAY'])
part('HX6538', facts='Himax AI vision processor (SenseCAP Watcher), linked to the ESP32-S3 over SPI')

# Sensors
part('SHTC3', addr='0x70', facts='Temperature/humidity; 16-bit commands (ID read 0xEFC8, wake 0x3517, sleep 0xB098), CRC-8 per word',
     ds=[('Product page (Sensirion)', 'https://sensirion.com/products/catalog/SHTC3')], drv=[lx('drivers/hwmon/shtc1.c')])
part('GXHTC3', addr='0x70', facts='SHTC3-compatible temperature/humidity sensor', see='SHTC3', drv=[lx('drivers/hwmon/shtc1.c')])
part('SHT40', addr='0x44', facts='Temperature/humidity; one-byte commands, CRC-8 per word', ds=[('Product page (Sensirion)', 'https://sensirion.com/products/catalog/SHT40')],
     drv=[lx('drivers/hwmon/sht4x.c')])
part('AHT20', addr='0x38', facts='Temperature/humidity; trigger 0xAC 0x33 0x00, read 6-7 bytes', drv=[iot('sensors/humiture/aht20'), lx('drivers/hwmon/aht10.c')])
part('AHT30', addr='0x38', facts='Temperature/humidity, AHT20 protocol', drv=[bsp('sensors/aht30'), lx('drivers/hwmon/aht10.c')])
part('LTR-553ALS', addr='0x23', facts='Ambient light and proximity (CoreS3)', drv=[slib('SensorLTR553.hpp'), lx('drivers/iio/light/ltr501.c')])
part('LTR-303ALS', addr='0x29', facts='Ambient light', drv=[lx('drivers/iio/light/ltr501.c')])
part('LTR-308ALS', addr='0x53', facts='Ambient light')
part('HP203B', addr='0x76 or 0x77', facts='Barometer / altimeter')

# Chips m5emu models that the research does not list as board parts
EXTRA_PARTS = {
    'sdcard': dict(func='storage', name='SD card (SPI mode)', maker='SD Association (standard)', bus='SPI',
                   facts='microSD card in SPI mode: CMD0/CMD8/ACMD41 init, CMD17/CMD24 block read/write, CRC optional in SPI mode. Modelled in m5emu (Core, Core2)',
                   ds=[('SD Physical Layer Simplified Specification', 'https://www.sdcard.org/downloads/pls/')],
                   drv=[idf('components/sdmmc/sdmmc_cmd.c'), idf('components/esp_driver_sdspi/src/sdspi_host.c')],
                   users=['m5stack/core', 'm5stack/core2']),
    'sk6812': dict(func='led', name='SK6812', maker='Opsco (Worldsemi WS2812 compatible)', bus='single-wire (RMT)',
                   facts='Addressable RGB LED, WS2812-compatible single-wire timing (GRB order, 24 bits per LED, reset by a long low). Modelled in m5emu (M5GO / Fire LED bars)',
                   ds=[('Datasheet (Adafruit copy)', 'https://cdn-shop.adafruit.com/product-files/1138/SK6812+LED+datasheet+.pdf')],
                   drv=[f'{GH}espressif/idf-extra-components/tree/master/led_strip'],
                   users=['m5stack/core']),
}

# ---------------------------------------------------------------- organisation
FUNC_DIR = {'soc': 'soc', 'radio': 'soc', 'codec': 'audio', 'amp': 'audio', 'mic': 'audio', 'display': 'display', 'touch': 'touch',
            'power': 'power', 'rtc': 'rtc', 'imu': 'motion', 'ioexp': 'io_expander', 'camera': 'camera', 'modem': 'radio',
            'dsp': 'dsp', 'sensor': 'sensor'}
FUNC_TITLE = {'soc': 'SoC', 'audio': 'Audio (codecs, amplifiers, microphones)', 'display': 'Display controllers', 'touch': 'Touch controllers',
              'power': 'Power (PMIC, chargers, gauges, monitors)', 'rtc': 'Real-time clocks', 'motion': 'Motion (IMU, accelerometers, magnetometers)',
              'io_expander': 'IO expanders and co-processors', 'camera': 'Camera sensors', 'radio': 'Radio (cellular modems)', 'dsp': 'DSP / voice processors',
              'sensor': 'Environment and light sensors', 'storage': 'Storage', 'led': 'LEDs'}
FUNC_ORDER = list(FUNC_TITLE)
MERGE = {'ESP32-C6 (co-processor)': 'ESP32-C6', 'ESP32-C5 (co-processor)': 'ESP32-C5', 'AXS15231B (integrated touch)': 'AXS15231B',
         'SPD2010 (integrated touch)': 'SPD2010', 'ST77922 (integrated touch)': 'ST77922'}
DIR_OVERRIDE = {'I2S amp (part not named)': 'i2s_amp', 'I2S mic (part not named)': 'i2s_mic', 'PDM mic (part not named)': 'pdm_mic',
                'SSD16xx (exact IC unverified)': 'ssd16xx', 'CH32V003 (Waveshare expander firmware)': 'ch32v003',
                'CH32V006 (Waveshare expander firmware)': 'ch32v006', 'STM32G030 (co-processor)': 'stm32g030', 'STM8 (co-processor)': 'stm8',
                'FT6336': 'ft6336u'}
def snake(s): return re.sub(r'[^a-z0-9]+', '_', s.lower()).strip('_')
def part_dir(name): return DIR_OVERRIDE.get(name) or snake(name)

VENDOR = {'Waveshare': 'waveshare', 'Espressif': 'espressif', 'M5Stack': 'm5stack', 'Kevin / Kevincoooool (鱼鹰科技)': 'kevin',
          'Alientek (正点原子)': 'alientek', 'Seeed Studio': 'seeed', 'LilyGO': 'lilygo', 'Nologo Tech (无名科技)': 'nologo',
          'DIY (xiaozhi breadboard reference)': 'diy', 'MagiClick (神奇按钮)': 'magiclick', 'Guition': 'guition', 'RaspiAudio': 'raspiaudio',
          'Spotpear': 'spotpear', 'LCDWiki / Quandong (全动)': 'lcdwiki', 'Movecall': 'movecall', 'LCEDA / JLC (立创EDA course projects)': 'lceda',
          'Xiaozhi AI-IoT Vietnam': 'xiaozhi_vietnam', 'Xmini (open hardware, oshwhub tenclass01)': 'xmini', 'DFRobot': 'dfrobot',
          'Zhengchen (征辰科技)': 'zhengchen', 'LCKFB / JLC (立创开发板)': 'lckfb', 'Assistant Core': 'assistant_core', 'CHD (虫洞)': 'chd',
          'Maza AI': 'maza_ai', 'Labplus (盛思)': 'labplus', 'CyberAI (赛博)': 'cyberai', 'Freenove': 'freenove', 'unknown': 'generic',
          'WDMomo (open hardware)': 'wdmomo', 'XOrigin (unverified)': 'xorigin', 'FutureProofHomes': 'futureproofhomes', 'Nabu Casa': 'nabucasa',
          'RYMCU': 'rymcu', 'Zectrix': 'zectrix', 'NullLab': 'nulllab', 'iMike78 (open hardware)': 'micimike', 'Minsi (敏思科技)': 'minsi',
          'Guition (sold as Taiji Pi 太极派, JC3636W518)': 'guition', 'Wireless-Tag': 'wireless_tag', 'unknown (小智云聊 Yunliao)': 'yunliao',
          'WK (维控智能)': 'wk', 'GenjuTech (亘具科技)': 'genjutech', 'Jiuchuan (九川科技)': 'jiuchuan', 'unknown ("LC")': 'generic',
          'Onju (justLV, open hardware)': 'onju', 'unknown (嘟嘟开发板 "Du")': 'du', 'DIY (ElectronBot, oshwhub txp666)': 'diy',
          'unknown (AliExpress "HU-087")': 'generic', 'DIY (Otto robot, oshwhub txp666)': 'diy', 'unknown (qebabe)': 'qebabe',
          'DOIT (四博智联)': 'doit', 'Mixly / MixGo (元控)': 'mixgo', 'FoloToy': 'folotoy', 'unknown ("Surfer")': 'generic'}
FAMILY = {  # research id -> family dir, where the name-derived slug is poor
    'quandong-esp32-s3-spi-2.8': 'es3c28p', 'lcdwiki-es3c35p': 'es3c35p', 'quandong-esp32-s3-spi-4.0': 'es3c40p',
    'magiclick-2p4': 'magiclick_2p4', 'magiclick-2p5': 'magiclick_2p5', 'magiclick-c3--c3-nv3023': 'magiclick_c3', 'magiclick-c3--c3-v2-gc9a01': 'magiclick_c3',
    'zhengchen-1.54tft': 'tft_1_54', 'zhengchen-cam': 'ai_camera', 'kevin-yuying-313lcd': 'yuying_313lcd',
    'fork-assistantcore-2.0-touch': 'box_2_0_touch', 'fork-assistantcore-1.83-2mic': 'box_1_83_2mic',
    'seeed-xiao-esp32s3-respeaker-xvf3800': 'respeaker_xvf3800', 'seeed-respeaker-lite--respeaker-lite-kit-xiao-esp32-s3': 'respeaker_lite',
    'seeed-respeaker-lite--koala-satellite-formatbce-case-led-ring-': 'respeaker_lite', 'kevin-sp-dev--sp-v4-es8311': 'sp_dev',
    'kevin-sp-dev--sp-v3-no-codec-i2s': 'sp_dev', 'espressif-esp32-s3-korvo-2': 'esp32_s3_korvo_2',
    'waveshare-esp32-p4-wifi6-touch-lcd-3.5': 'esp32_p4_wifi6_touch_lcd_3_5', 'alientek-atk-dnesp32s3': 'atk_dnesp32s3',
    'minsi-k08-dual': 'k08_dual', 'nologo-xingzhi-metal-1.54-wifi': 'xingzhi_metal_1_54', 'taiji-pi-s3': 'taiji_pi_s3',
    'espressif-esp32-p4-function-ev-board': 'esp32_p4_function_ev_board', 'espressif-esp32-korvo': 'esp32_korvo', 'yunliao-s3': 'yunliao_s3',
    'dfrobot-df-s3-ai-cam': 'esp32_s3_ai_camera', 'wk-esp32s3-dev': 'esp32_s3_dev', 'genjutech-s3-1.54tft': 's3_1_54_tft',
    'lc-s3-wifi-1.54tft': 'lc_s3_wifi_1_54_tft', 'surfer-c3-1.14tft': 'surfer_c3_1_14_tft', 'onju-voice': 'onju_voice',
    'du-chatx': 'chatx', 'electron-bot': 'electronbot', 'fork-qebabe-xiaoche': 'xiaoche', 'hu-087': 'hu_087',
    'xmini-c3--c3-4g-ml307': 'xmini_c3', 'xmini-c3--c3-v3': 'xmini_c3', 'xmini-c3--c3': 'xmini_c3', 'kevin-c3': 'kevin_c3',
    'movecall-moji2-esp32c5': 'moji2', 'guition-jc4827w543': 'jc4827w543', 'm5stack-cardputer-adv': 'cardputer',
    'nabucasa-home-assistant-voice-pe': 'home_assistant_voice_pe', 'micimike-nest-mini-drop-in': 'nest_mini_drop_in',
    'diy-bread-compact-esp32--spi-lcd-st7789-ili9341-gc9a01': 'bread_compact_esp32', 'diy-bread-compact-esp32--oled-ssd1306-128x64-128x32': 'bread_compact_esp32',
    'diy-bread-compact-s3--wi-fi-lcd-camera': 'bread_compact_esp32_s3', 'diy-bread-compact-s3--wi-fi-spi-lcd': 'bread_compact_esp32_s3',
    'diy-bread-compact-s3--oled-wi-fi-ml307-ec801e-or-nt26-4g': 'bread_compact_esp32_s3', 'spotpear-sp-esp32-s3-1.28-box': 'esp32_s3_ai_driver_board',
    'alientek-atk-dnesp32s3-box': 'atk_dnesp32s3_box', 'fork-xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307': 's3_lcd_2_4_ml307',
    'generic-minispeaker-0.96': 'minispeaker_0_96', 'generic-aicoders3': 'aicoders3', 'm5stack-core-s3': 'cores3', 'm5stack-stick-s3': 'sticks3',
    'fork-wireless-tag-wtp4c5mp07s': 'wtp4c5mp07s', 'seeed-reterminal-sticky': 'reterminal_sticky', 'folotoy-ai-passport': 'ai_passport',
}
VENDOR_PREFIXES = ['Waveshare', 'Espressif', 'M5Stack', 'LILYGO', 'Seeed Studio', 'Seeed', 'Alientek', 'Kevin', 'Guition', 'RaspiAudio', 'Spotpear',
                   'LCDWIKI', 'Movecall', 'LCEDA Course Example', 'Xiaozhi AI-IoT Vietnam', 'DFRobot', 'Zhengchen', 'LCKFB', 'CHD', 'Maza AI', 'Labplus',
                   'CyberAI', 'Freenove', 'Nologo', 'MagiClick', 'Magiclick', 'WDMomo', 'XOrigin', 'FutureProofHomes', 'RYMCU', 'Zectrix', 'NullLab',
                   'Minsi', 'Wireless-Tag', 'GenjuTech', 'Jiuchuan', 'DOIT', 'MixGo', 'FoloToy', 'Xmini', 'Onju', 'MiciMike']
# board-level parts that carry nothing for a model or for a later reader
BORING = re.compile(r'\b(LDO|ESD|TVS|protection|MOSFET|buck|boost|regulator|DC-DC|load switch|diode|level shift|crystal|antenna|fuse)', re.I)

def family_of(x):
    if x['id'] in FAMILY: return FAMILY[x['id']]
    n = re.sub(r'\(.*?\)', '', x['name']); n = re.sub(r'[^\x00-\x7f]', '', n).replace('"', '')
    for v in VENDOR_PREFIXES:
        if n.startswith(v + ' '): n = n[len(v) + 1:]
    s = snake(n.split(' / ')[0]).replace('e_paper', 'epaper').replace('wi_fi_6', 'wifi6')
    if s[0].isdigit(): s = 'board_' + s
    return s

# Hand-written additions for the boards m5emu already emulates.
EXTRA_DOCS = {
    'm5stack-core2': [('product', 'https://docs.m5stack.com/en/core/core2'), ('notes', '../../../../docs/hardware.md')],
}
REPO_DEVICES = {  # research id -> m5emu device ids
    'm5stack-core2': 'core2 (v1.3), core2-v11, core2-v10',
}

# ---------------------------------------------------------------- link checking
def gh_check(url):
    m = re.match(r'https://github\.com/([^/]+)/([^/#?]+)(?:/(tree|blob)/([^/]+)/(.*))?$', url)
    if not m: return None
    o, r, _, ref, path = m.groups()
    api = f'repos/{o}/{r}' + (f'/contents/{path}?ref={ref}' if path else '')
    p = subprocess.run(['gh', 'api', '-X', 'GET', api, '--silent'], capture_output=True, text=True)
    if p.returncode == 0: return 'ok'
    return 'dead' if '404' in (p.stderr + p.stdout) else 'unchecked'

def http_check(url):
    if not url.startswith('http'): return 'ok'
    for extra in ([], ['-I']):
        p = subprocess.run(['curl', '-s', '-o', '/dev/null', '-w', '%{http_code}', '-L', '-m', '25', '-r', '0-1023',
                            '-A', 'Mozilla/5.0 (X11; Linux x86_64) link-check'] + extra + [url], capture_output=True, text=True)
        code = p.stdout.strip()
        if code in ('200', '206'): return 'ok'
    if code in ('404', '410'):
        # nxp.com answers 404 to non-browser clients for documents that exist
        return 'unchecked' if urlparse(url).netloc.endswith('nxp.com') else 'dead'
    if code == '000': return 'unreachable'
    return 'unchecked'  # 403, 405, 429, 5xx: the site refuses robots

def check(url):
    return gh_check(url) or http_check(url)

# ---------------------------------------------------------------- generation
def md_link(label, url): return f'[{label}]({url})'

def gh_label(url):
    m = re.match(r'https://github\.com/([^/]+)/([^/#?]+)(?:/(?:tree|blob)/[^/]+/(.*))?$', url)
    if not m: return urlparse(url).netloc
    o, r, path = m.groups()
    if not path: return f'{o}/{r}'
    tail = '/'.join(path.split('/')[-2:]) if path.count('/') else path
    return f'{r}: {tail}'

def dead_mark(st):
    return {'dead': f' (dead link, 404 on {TODAY})', 'unreachable': f' (unreachable on {TODAY})'}.get(st, '')

def is_official(url, part_name):
    host = urlparse(url).netloc.lower()
    if any(host == d or host.endswith('.' + d) for d in OFFICIAL_DOMAINS):
        return not (host.endswith('espressif.com') and not part_name.startswith('ESP32'))
    own = OWN_PARTS_OF.get(part_name)
    return bool(own and own in host)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--research', required=True)
    ap.add_argument('--cache', required=True)
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--out', default=ROOT)
    a = args = ap.parse_args()
    devices = json.load(open(os.path.join(a.research, 'devices.json')))
    comps = json.load(open(os.path.join(a.research, 'components.json')))

    # families
    fam = {}
    for x in devices:
        v, f = VENDOR[x['manufacturer']], family_of(x)
        x['_vf'] = f'{v}/{f}'
        fam.setdefault(x['_vf'], []).append(x)
    for vf in fam: assert re.fullmatch(r'[a-z][a-z0-9_]*/[a-z][a-z0-9_]*', vf), vf
    for vf in ('m5stack/core', 'm5stack/stickc'): assert vf not in fam

    # components, merged
    C = {}
    for c in comps:
        name = MERGE.get(c['part'], c['part'])
        if name in C:
            t = C[name]; t['variants'] += c['variants']; t['variants_alt'] += c['variants_alt']; t['datasheets'] += c['datasheets']
            t['also'].append(c); continue
        c = dict(c); c['variants'] = list(c['variants']); c['variants_alt'] = list(c['variants_alt']); c['datasheets'] = list(c['datasheets'])
        c['also'] = []; c['name'] = name; c['fdir'] = FUNC_DIR[c['function']]; c['dir'] = part_dir(name)
        C[name] = c
    byid = {x['id']: x for x in devices}
    def comp_path(name):
        c = C[MERGE.get(name, name)]; return f"{c['fdir']}/{c['dir']}"
    seen = {}
    for c in C.values():
        k = comp_path(c['name']); assert k not in seen, (k, c['name'], seen.get(k)); seen[k] = c['name']

    # links to check
    urls = set()
    for name, c in C.items():
        cur = P.get(name, {})
        urls.update(c['datasheets']); urls.update(u for _, u in cur.get('ds', [])); urls.update(cur.get('drv', []))
    for e in EXTRA_PARTS.values():
        urls.update(u for _, u in e['ds']); urls.update(e['drv'])
    cache = json.load(open(a.cache)) if os.path.exists(a.cache) else {}
    if a.check:
        todo = sorted(u for u in urls if u not in cache)
        with ThreadPoolExecutor(8) as ex:
            for u, r in zip(todo, ex.map(check, todo)):
                cache[u] = r
        json.dump(cache, open(a.cache, 'w'), indent=1, sort_keys=True)
    status = lambda u: cache.get(u, 'unchecked')
    report = {'dropped': [], 'dead_research': []}

    def write(rel, text):
        if len(text) > 5000: print("OVERSIZE", rel, len(text), file=sys.stderr)
        p = os.path.join(a.out, rel); os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, 'w').write(text)

    vlabel = lambda x: x['variant'] if x['variant'] and x['variant'] != x['name'] else x['name']

    # ------------------------------------------------ component READMEs
    comp_info = {}
    for name, c in C.items():
        cur = P.get(name, {})
        rel_dir = f"crates/chips/src/{c['fdir']}/{c['dir']}"
        maker = c['maker'] or 'maker unknown'
        bus = c['bus'] if c['bus'] and c['bus'] != '—' else None
        L = [f"# {name}", '']
        fname = c['function_name']
        if len(fname) > 1 and fname[1].islower(): fname = fname[0].lower() + fname[1:]
        line = f"{maker} {fname}"
        if bus: line += ', no data bus' if bus == 'none' else f", {bus}"
        if cur.get('addr'): line += f", touch on I2C at {cur['addr'][9:]}" if cur['addr'].startswith('touch at ') else f", I2C address {cur['addr']}"
        L += [line + '.', '']
        if c['also']:
            L += ['Also listed in the research as: ' + ', '.join(f"{o['part']} ({o['function_name'].lower()})" for o in c['also']) + '.', '']
        facts = cur.get('facts')
        notes = [n for n in [facts, c.get('notes')] + [o.get('notes') for o in c['also']] if n]
        if c['m5emu'] and (not facts or 'm5emu' not in facts):
            notes.append(f"m5emu: {c['m5emu']}")
        elif not c['m5emu'] and c['needs_model']:
            notes.append('m5emu: not modelled')
        if cur.get('see'):
            notes.append(f"See also [{cur['see']}](../../{comp_path(cur['see'])}/README.md).")
        if notes:
            L += ['## For the model', ''] + [f'- {n.rstrip(".")}.' for n in notes] + ['']
        # datasheets
        ds, n_off = [], 0
        for lab, u in cur.get('ds', []):
            s = status(u)
            if s == 'dead': report['dropped'].append((name, u, s)); continue
            off = is_official(u, name); n_off += off
            ds.append((0 if off else 1, f"- {md_link(lab, u)}{'' if off else ''}"))
        known = {u for _, u in cur.get('ds', [])}
        for u in c['datasheets']:
            if u in known: continue
            s = status(u); off = is_official(u, name) and s not in ('dead', 'unreachable'); n_off += off
            if s in ('dead', 'unreachable'): report['dead_research'].append((name, u, s))
            host = urlparse(u).netloc
            fn = unquote(os.path.basename(urlparse(u).path)) or host
            ds.append((0 if off else 1, f"- {md_link(fn, u)} ({'official' if off else host + ' copy'}, from the research){dead_mark(s)}"))
        L += ['## Datasheets', '']
        if ds:
            L += [t for _, t in sorted(ds, key=lambda t: t[0])]
        if not n_off:
            L += ['- No official datasheet from the maker linked yet' + (' (the copies above are mirrors).' if ds else '.')]
        L += ['']
        drv = []
        for u in cur.get('drv', []):
            s = status(u)
            if s == 'dead': report['dropped'].append((name, u, s)); continue
            drv.append(f'- {md_link(gh_label(u), u)}')
        if drv: L += ['## Reference drivers', ''] + drv + ['']
        # users
        users = {}
        for vid in c['variants'] + c['variants_alt']:
            x = byid[vid]; alt = vid in c['variants_alt'] and vid not in c['variants']
            users.setdefault(x['_vf'], []).append((x, alt))
        good = set(c['variants_good'])
        order = sorted(users, key=lambda vf: (not vf.startswith(('m5stack', 'espressif')), not any(x['id'] in good for x, _ in users[vf]), vf))
        L += [f"## Devices using it ({len(users)} families, {len(set(c['variants'] + c['variants_alt']))} variants)", '']
        items = []
        for vf in order:
            alts = all(alt for _, alt in users[vf])
            items.append(f"[{vf}](../../../../../devices/{vf.split('/')[0]}/src/{vf.split('/')[1]})" + (' (option)' if alts else ''))
        body = ', '.join(items)
        head = '\n'.join(L)
        budget = max(1200, 3200 - len(head))
        if len(body) > budget:
            cut = body[:budget].rsplit(', ', 1)[0]
            shown = cut.count('](')
            body = cut + f', and {len(items) - shown} more: see [docs/devices.md](../../../../../docs/devices.md).'
        L += [body, '']
        write(f'{rel_dir}/README.md', '\n'.join(L))
        comp_info[name] = dict(path=comp_path(name), n_off=n_off, users=len(users), maker=maker, fdir=c['fdir'], m5emu=bool(c['m5emu']),
                               needs=c['needs_model'], bus=bus)

    for key, e in EXTRA_PARTS.items():
        L = [f"# {e['name']}", '', f"{e['maker']}, {e['bus']}.", '', '## For the model', '', f"- {e['facts']}.", '', '## Datasheets / specifications', '']
        L += [f'- {md_link(l, u)}' for l, u in e['ds'] if status(u) != 'dead'] + ['', '## Reference drivers', '']
        L += [f'- {md_link(gh_label(u), u)}' for u in e['drv'] if status(u) != 'dead'] + ['', '## Devices using it', '']
        L += [', '.join(f"[{vf}](../../../../../devices/{vf.split('/')[0]}/src/{vf.split('/')[1]})" for vf in e['users']), '']
        write(f"crates/chips/src/{e['func']}/{key}/README.md", '\n'.join(L))
        comp_info[e['name']] = dict(path=f"{e['func']}/{key}", n_off=1, users=len(e['users']), maker=e['maker'], fdir=e['func'], m5emu=True,
                                    needs=True, bus=e['bus'])

    # ------------------------------------------------ device READMEs
    def disp_str(d):
        if not d or d.get('none'): return 'none'
        s = ' '.join(t for t in [f"{d['size_in']}\"" if d.get('size_in') else None, d.get('res'), d.get('type_norm') or d.get('type')] if t)
        if d.get('controller'): s += f" ({d['controller']}{', ' + d['bus'] if d.get('bus') else ''})"
        return s or 'unknown'
    def audio_str(x):
        a = x['audio'] or {}
        parts = [c['part'] for c in (a.get('codec') or []) if c.get('part')]
        amp = (a.get('amp') or {}).get('part')
        if amp and amp.split()[0] not in {p.split()[0] for p in parts}: parts.append(amp)
        return ' + '.join(parts) or ('none' if not x['has_mic'] and not x['has_speaker'] else 'unnamed')
    def cam_str(x):
        c = x['camera'] or {}
        return 'none' if c.get('none') else (c.get('sensor') or 'yes, sensor unnamed')
    def soc_str(s):
        bits = [s.get('part') or s.get('family')]
        if s.get('module') and s['module'] != s.get('part'): bits.append(f"in {s['module']}")
        if s.get('cores') or s.get('mhz'): bits.append(f"{s.get('cores') or '?'} cores at {s.get('mhz') or '?'} MHz")
        mem = []
        mem.append(f"{s['flash_mb']} MB flash" if s.get('flash_mb') is not None else 'flash size unknown')
        if s.get('psram_mb') is not None:
            mem.append(f"{s['psram_mb']} MB {s['psram_type'] + ' ' if s.get('psram_type') else ''}PSRAM" if s['psram_mb'] else 'no PSRAM')
        else: mem.append('PSRAM unknown')
        t = ', '.join(bits) + '; ' + ', '.join(mem)
        if s.get('wifi_coprocessor'): t += f"; Wi-Fi co-processor {s['wifi_coprocessor']}"
        if s.get('notes'): t += f". {s['notes']}"
        return t
    def item_str(i):
        if isinstance(i, str): return i
        t = ' '.join(v for v in [i.get('part'), f"({i['maker']})" if i.get('maker') else None] if v)
        n = i.get('notes')
        if not t: return f"{i.get('kind', '')}: {n or ''}".strip(': ')
        return f"{i.get('kind', '')}: {t}{' - ' + n if n else ''}".strip(': ')

    dev_rows = []
    for vf, xs in sorted(fam.items()):
        vendor, family = vf.split('/')
        x0 = xs[0]
        rel = f'devices/{vendor}/src/{family}'
        up = '../../../../crates/chips/src/'
        multi = len(xs) > 1
        title = x0['name']
        short = {x['id']: re.sub(r'\s*\(.*', '', vlabel(x)) or vlabel(x) for x in xs}
        if len(set(short.values())) < len(xs): short = {x['id']: vlabel(x) for x in xs}
        L = [f'# {title}', '']
        d0 = x0['display']
        desc = f"{x0['soc'].get('family') or x0['soc'].get('part')} board"
        ds_ = disp_str(d0)
        desc += f" with a {ds_} display" if ds_ not in ('none', 'unknown') else ' without a display'
        au = audio_str(x0)
        desc += f"; audio: {au}" if au not in ('none',) else '; no audio'
        cs = cam_str(x0)
        if cs != 'none': desc += f"; camera: {cs}"
        L += [desc + '.' + (f' {len(xs)} variants below.' if multi else ''), '']
        ids = ', '.join(f"`{x['id']}`" for x in xs)
        L += [f"Research records: {ids} (fit {', '.join(sorted({x['fit']['rating'] for x in xs}))}). "
              + (f"In m5emu as: {REPO_DEVICES[x0['id']]}." if x0['id'] in REPO_DEVICES else 'Not emulated yet.'), '']
        if x0.get('related'): L += [f"Related: {x0['related']}", '']
        per = []
        for x in xs:
            v = {}
            v['soc'] = f"- SoC: {soc_str(x['soc'])}"
            v['disp'] = f"- Display: {disp_str(x['display'])}" + (f"; touch {x['display']['touch_controller']}" if x['display'] and x['display'].get('touch_controller') else '')
            if x.get('display_options'):
                v['dopt'] = '- Display options: ' + '; '.join(disp_str(o) for o in x['display_options'])
            xa = x['audio'] or {}
            mic = xa.get('mics') or {}
            aud = f"- Audio: {audio_str(x)}"
            if mic.get('count') or mic.get('type'): aud += f"; mics: {mic.get('count') or '?'} x {mic.get('part') or mic.get('type') or 'unnamed'}"
            aud += f"; duplex {xa.get('duplex') or 'unknown'}, echo reference {x['aec_ref']}" + ('' if x['aec_ref_verified'] or x['aec_ref'] not in ('board-loopback',) else ' (unverified)')
            v['aud'] = aud
            if cam_str(x) != 'none': v['cam'] = f"- Camera: {cam_str(x)}"
            mod = (x['connectivity'] or {}).get('modem')
            if mod: v['mod'] = f"- Modem: {mod}"
            if x.get('merge_note'): v['note'] = f"- Note: {x['merge_note']}"
            per.append(v)
        keys = list(dict.fromkeys(k for v in per for k in v))
        common = [k for k in keys if all(v.get(k) == per[0].get(k) for v in per)]
        shared = [per[0][k] for k in common if per[0].get(k)]
        if shared: L += ['## Summary' if not multi else '## Common to all variants', ''] + shared + ['']
        if multi:
            L += ['## Variants', '']
            for x, v in zip(xs, per):
                own = [v[k] for k in keys if k not in common and k in v]
                L += [f'### {vlabel(x)}', ''] + (own or ['- no difference recorded in the research']) + ['']
        # one parts table for the family; a part not on every variant names its variants
        rows, other = {}, {}
        for x in xs:
            for c in x['components']:
                nm = MERGE.get(c['part'], c['part'])
                r = rows.setdefault((c['function'], nm), dict(c=c, on=[], alt=True))
                if short[x['id']] not in r['on']: r['on'].append(short[x['id']])
                r['alt'] &= not c['primary']
            linked = {MERGE.get(c['part'], c['part']).split(' ')[0].upper() for c in x['components']}
            for o in (x['other_ics'] or []):
                if o.get('part') and not any(o['part'].upper().startswith(p) for p in linked) and not BORING.search(f"{o.get('function')} {o['part']}"):
                    other.setdefault(o['part'], o.get('function') or '?')
        L += ['## Parts', '', '| Function | Part | Bus |' + (' Only on |' if multi else ''), '| --- | --- | --- |' + (' --- |' if multi else '')]
        for (fn, nm), r in rows.items():
            c = r['c']
            only = '' if not multi or len(r['on']) == len(xs) else ', '.join(r['on'])
            L += [f"| {fn}{' (alt)' if r['alt'] else ''} | [{c['part']}]({up}{comp_path(c["part"])}) | {c['bus'] or ''} |" + (f' {only} |' if multi else '')]
        if other:
            L += ['', 'Other parts: ' + '; '.join(f'{k} ({v})' for k, v in other.items())]
        L += ['']
        # links
        docs, fw, src = [], [], []
        for x in xs:
            docs += [(d['kind'], d['url']) for d in x['docs'] if (d['url'] or '').startswith('http')]
            fw += [(f['name'], f['url']) for f in x['official_firmware'] if (f['url'] or '').startswith('http')]
            src += [u for u in x['sources'] if u.startswith('http')]  # the research also cites local files
        docs += EXTRA_DOCS.get(x0['id'], [])
        def uniq(seq, key=lambda t: t[1]):
            out, s = [], set()
            for t in seq:
                if key(t) not in s: s.add(key(t)); out.append(t)
            return out
        docs, fw = uniq(docs), uniq(fw)
        kind_order = {'product': 0, 'wiki': 1, 'notes': 1, 'schematic': 2, 'pinout': 3, 'datasheet': 4}
        docs.sort(key=lambda t: kind_order.get(t[0], 9))
        L += ['## Links', '']
        L += [f"- {k}: {md_link('docs/hardware.md', u) if u.startswith('..') else u}" for k, u in docs]
        for x in xs:
            if x.get('xiaozhi_folder'):
                u = f"https://github.com/78/xiaozhi-esp32/tree/main/main/boards/{x['xiaozhi_folder']}"
                if u not in {v for _, v in fw}: fw.append(('xiaozhi config', u))
        fw = uniq(fw)
        L += [f"- firmware: {md_link(n, u)}" for n, u in fw]
        shown = {u for _, u in docs} | {u for _, u in fw}
        rest = [u for u in uniq([(None, s) for s in src]) if u[1] not in shown]
        if rest:
            L += ['- sources: ' + ', '.join(md_link(gh_label(u).replace('www.', ''), u) for _, u in rest[:5])
                  + (f' (+{len(rest) - 5} more in the research)' if len(rest) > 5 else '')]
        L += ['']
        # looks
        looks = []
        for x in xs:
            pre = f'{vlabel(x)}: ' if multi else ''
            inp = [item_str(i) for i in (x['input'] or [])]
            if inp: looks.append(f"- {pre}inputs: " + '; '.join(inp))
            bat = (x['power'] or {}).get('battery')
            if bat: looks.append(f"- {pre}battery: {bat}")
            oth = (x['connectivity'] or {}).get('other')
            if oth: looks.append(f"- {pre}ports and extras: {oth}")
        looks = uniq([(None, l) for l in looks])
        if looks:
            L += ['## Looks (from the research only)', ''] + [l for _, l in looks] + ['']
        conf = '; '.join(f"{vlabel(x) + ': ' if multi else ''}{x['confidence']['level']}" + (f" - {x['confidence']['notes']}" if x['confidence'].get('notes') else '') for x in xs)
        L += ['## Confidence', '', conf, '']
        text = '\n'.join(L)
        if len(text) > 5000:  # trim long free text, the research keeps the full notes
            text = re.sub(r'(- sources: )[^\n]*\n', '', text)
        if len(text) > 5000:
            text = re.sub(r'\nOther parts: [^\n]*\n', '\n', text)
        if len(text) > 5000:
            head, _, tail = text.partition('## Confidence')
            tail = tail[:max(200, 4990 - len(head) - 20)].rsplit(' ', 1)[0] + ' ...\n'
            text = head + '## Confidence' + tail
        if len(text) > 5000:
            head, _, tail = text.partition('## Looks (from the research only)')
            conf_part = tail[tail.find('## Confidence'):] if '## Confidence' in tail else ''
            text = head + conf_part
        write(f'{rel}/README.md', text)
        for x in xs:
            dev_rows.append((vendor, x, vf))

    # ------------------------------------------------ hand-written READMEs for the other m5emu devices
    write('devices/m5stack/src/core/README.md', CORE_README)
    write('devices/m5stack/src/stickc/README.md', STICKC_README)

    # ------------------------------------------------ docs/devices.md
    L = ['# Devices', '', f'Generated by `scripts/seed_docs.py` on {TODAY} from the device research ({len(devices)} variants in {len(fam)} families) and the two m5emu families it does not cover. '
         'Families marked * are emulated by m5emu. Each README links to the parts, documents and firmware.', '',
         '| Vendor | Device | SoC | Display | Audio | Camera | README |', '| --- | --- | --- | --- | --- | --- | --- |']
    L += ['| m5stack | M5Stack Basic / Gray / M5GO / Fire * | ESP32 | 2.0" 320x240 (ILI9342C) | speaker on DAC | none | [m5stack/core](../devices/m5stack/src/core) |',
          '| m5stack | M5StickC / StickC Plus * | ESP32 (PICO-D4) | 0.96" 80x160 (ST7735S) / 1.14" 135x240 (ST7789V2) | SPM1423 PDM mic | none | [m5stack/stickc](../devices/m5stack/src/stickc) |']
    for vendor, x, vf in sorted(dev_rows, key=lambda t: (t[0], t[1]['name'], t[1]['id'])):
        nm = x['name'] + (f" ({x['variant']})" if x['variant'] and x['variant'] != x['name'] else '') + (' *' if x['id'] in REPO_DEVICES else '')
        L.append(f"| {vendor} | {nm.replace('|', '/')} | {x['soc'].get('family')} | {disp_str(x['display']).replace('|', '/')} | {audio_str(x)} | {cam_str(x)} | [{vf}](../devices/{vendor}/src/{vf.split('/')[1]}) |")
    os.makedirs(os.path.join(a.out, 'docs'), exist_ok=True)
    open(os.path.join(a.out, 'docs/devices.md'), 'w').write('\n'.join(L) + '\n')

    # ------------------------------------------------ docs/components.md
    L = ['# Components', '', f'Generated by `scripts/seed_docs.py` from the device research on {TODAY}. Columns: devices = families using the part; '
         'model = m5emu models it (yes), it needs a model (no) or it is passive (-); datasheet = an official one is linked.', '']
    for f in FUNC_ORDER:
        rows = sorted(((n, i) for n, i in comp_info.items() if i['fdir'] == f), key=lambda t: (-t[1]['users'], t[0]))
        if not rows: continue
        L += [f'## {FUNC_TITLE[f]}', '', '| Part | Maker | Bus | Devices | Model | Datasheet |', '| --- | --- | --- | --- | --- | --- |']
        for n, i in rows:
            L.append(f"| [{n}](../crates/chips/src/{i['path']}) | {i['maker']} | {i['bus'] or ''} | {i['users']} | "
                     f"{'yes' if i['m5emu'] else ('no' if i['needs'] else '-')} | {'official' if i['n_off'] else 'mirror or none'} |")
        L += ['']
    open(os.path.join(a.out, 'docs/components.md'), 'w').write('\n'.join(L))

    no_off = sorted(n for n, i in comp_info.items() if not i['n_off'])
    print(f'components: {len(comp_info)}, families: {len(fam) + 2}, without official datasheet: {len(no_off)}', file=sys.stderr)
    print('dropped curated links:', *report['dropped'], sep='\n  ', file=sys.stderr)
    print('dead research links:', *report['dead_research'], sep='\n  ', file=sys.stderr)

CORE_README = """# M5Stack Basic, Gray, M5GO, Fire

The first M5Stack cores: an ESP32-D0WDQ6 with 16 MB flash (Fire adds PSRAM), a 2.0" 320x240 ILI9342C on VSPI shared with
the microSD slot, three keys under the screen, a speaker on the DAC pin through an amplifier, and an IP5306 for the battery.
Gray adds an IMU; M5GO and Fire add ten SK6812 LEDs in the base and an analog microphone.

Not in the device research (which covers voice-capable boards). In m5emu as: core-basic, core-gray, m5go, core-fire.

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32/README.md) | |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c/README.md) | SPI (VSPI) |
| power | [IP5306](../../../../crates/chips/src/power/ip5306/README.md) | I2C 0x75 |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886/README.md) (Gray, M5GO, Fire) | I2C 0x68 |
| storage | [microSD](../../../../crates/chips/src/storage/sdcard/README.md) | SPI, CS G4 |
| led | [SK6812](../../../../crates/chips/src/led/sk6812/README.md) x10 (M5GO, Fire) | G15 |

## Links

- product: [Basic](https://docs.m5stack.com/en/core/basic), [Gray](https://docs.m5stack.com/en/core/gray), [M5GO](https://docs.m5stack.com/en/core/m5go), [Fire](https://docs.m5stack.com/en/core/fire)
- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5GFX](https://github.com/m5stack/M5GFX), [M5Stack (legacy Arduino library)](https://github.com/m5stack/M5Stack)
- pin table: the doc comment at the top of this crate's `lib.rs`

## Looks

Keys A, B, C under the screen (G39, G38, G37); red power key on the left side, handled by the IP5306 (click on, double click off).
"""

STICKC_README = """# M5StickC, M5StickC Plus

ESP32-PICO-D4 (4 MB flash in the package, no PSRAM) with a small IPS display on its own SPI pins, an AXP192, an MPU6886,
a BM8563, an SPM1423 PDM microphone, two keys, a red LED and an infrared LED. The Plus has the larger display
(ST7789V2, 135x240, against the ST7735S, 80x160) and a buzzer.

Not in the device research (which covers voice-capable boards). In m5emu as: stickc, stickc-plus.

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32/README.md) (PICO-D4) | |
| display | [ST7735](../../../../crates/chips/src/display/st7735/README.md) (StickC) / [ST7789](../../../../crates/chips/src/display/st7789/README.md) (Plus) | SPI, 3-wire |
| power | [AXP192](../../../../crates/chips/src/power/axp192/README.md) | I2C 0x34 |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886/README.md) | I2C 0x68 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563/README.md) | I2C 0x51 |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423hm4h_b/README.md) | PDM, CLK G0, DATA G34 |

## Links

- product: [M5StickC](https://docs.m5stack.com/en/core/m5stickc), [M5StickC Plus](https://docs.m5stack.com/en/core/m5stickc_plus)
- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5StickC (legacy)](https://github.com/m5stack/M5StickC), [M5StickCPlus (legacy)](https://github.com/m5stack/M5StickC-Plus)
- pin table: the doc comment at the top of this crate's `lib.rs`

## Looks

Key A is the large M5 key on the front (G37); key B on the side (G39); power key on the other side (AXP192 PEK).
AXP192: LDO2 = backlight, LDO3 = display supply, GPIO0 = microphone supply, EXTEN = 5 V out.
"""

if __name__ == '__main__':
    main()
