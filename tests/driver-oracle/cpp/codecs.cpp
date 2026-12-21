// esp_codec_dev's codec drivers against the models: the volume and microphone gain in decibels,
// mute, word length and power as the model's audio paths decode them.
// flags: -include stdlib.h
// include: shim esp-adf/components/esp_codec_dev/include esp-adf/components/esp_codec_dev/interface
// include: esp-adf/components/esp_codec_dev/device/include esp-adf/components/esp_codec_dev/device/priv_include
// sources: esp-adf/components/esp_codec_dev/esp_codec_dev_vol.c
// sources: esp-adf/components/esp_codec_dev/device/common/codec_ref_mgr.c
// sources: esp-adf/components/esp_codec_dev/device/es8311/es8311.c esp-adf/components/esp_codec_dev/device/es8388/es8388.c
// sources: esp-adf/components/esp_codec_dev/device/es8389/es8389.c esp-adf/components/esp_codec_dev/device/es8374/es8374.c
// sources: esp-adf/components/esp_codec_dev/device/es8156/es8156.c esp-adf/components/esp_codec_dev/device/es7210/es7210.c
// sources: esp-adf/components/esp_codec_dev/device/es7243e/es7243e.c esp-adf/components/esp_codec_dev/device/aw88298/aw88298.c
// sources: esp-adf/components/esp_codec_dev/device/tas5805m/tas5805m.c
#include "oracle.hpp"
extern "C" {
#include "aw88298_dac.h"
#include "es7210_adc.h"
#include "es7243e_adc.h"
#include "es8156_dac.h"
#include "es8311_codec.h"
#include "es8374_codec.h"
#include "es8388_codec.h"
#include "es8389_codec.h"
#include "tas5805m_dac.h"
#include "esp_codec_dev_os.h"
void esp_codec_dev_sleep(int ms) { oracle_delay_us(ms * 1000); }
// a handle that survives the 32-bit compare-and-set of codec_ref_mgr.c
esp_codec_dev_mutex_handle_t esp_codec_dev_mutex_create(void) { return (esp_codec_dev_mutex_handle_t)1; }
int esp_codec_dev_mutex_lock(esp_codec_dev_mutex_handle_t, int) { return 0; }
int esp_codec_dev_mutex_unlock(esp_codec_dev_mutex_handle_t) { return 0; }
void esp_codec_dev_mutex_destroy(esp_codec_dev_mutex_handle_t) {}
}
using oracle::bus;
#define OK(call) SAME(call, 0)

// the drivers' control interface: the register big end first, the data as the driver lays it out
static uint8_t address = 0x10;
static int rd(const audio_codec_ctrl_if_t *, int reg, int reg_len, void *data, int data_len) {
    uint8_t r[2] = {(uint8_t)(reg_len > 1 ? reg >> 8 : reg), (uint8_t)reg};
    return bus.write_read(address, r, reg_len, (uint8_t *)data, data_len) ? 0 : -1;
}
static int wr(const audio_codec_ctrl_if_t *, int reg, int reg_len, void *data, int data_len) {
    std::vector<uint8_t> b;
    if (reg_len > 1) b.push_back(reg >> 8);
    b.push_back(reg);
    b.insert(b.end(), (uint8_t *)data, (uint8_t *)data + data_len);
    return bus.write(address, b.data(), b.size()) ? 0 : -1;
}
static bool is_open(const audio_codec_ctrl_if_t *) { return true; }
static int open_(const audio_codec_ctrl_if_t *, void *, int) { return 0; }
static int close_(const audio_codec_ctrl_if_t *) { return 0; }
static int info(const audio_codec_ctrl_if_t *, audio_codec_ctrl_info_t *i) { i->type = AUDIO_CODEC_CTRL_I2C; i->i2c.addr = address; i->i2c.port = 0; return 0; }
static audio_codec_ctrl_if_t ctrl = {};
static int pin(int16_t, bool) { return 0; }
static int setup(int16_t, audio_gpio_dir_t, audio_gpio_mode_t) { return 0; }
static bool level(int16_t) { return true; }
static audio_codec_gpio_if_t gpio = {setup, pin, level};
/// no compensation: the driver's decibels are the codec's
static const esp_codec_dev_hw_gain_t flat = {3.3f, 3.3f, 0};

static Chip *start(const char *name) {
    oracle::begin((std::string(name) + " (esp_codec_dev)").c_str());
    address++;   // the drivers count users per address
    return bus.add(address, name);
}

static void format(const audio_codec_if_t *c, Chip *chip, const char *path) {
    if (!c->set_fs) return;
    for (int bits : {16, 24, 32}) {
        esp_codec_dev_sample_info_t fs = {}; fs.bits_per_sample = bits; fs.channel = 2; fs.sample_rate = 16000; fs.mclk_multiple = bits == 24 ? 384 : 256;
        if (c->set_fs(c, &fs) == 0) SAME_AT(path, chip_get(chip, path), bits);
    }
    esp_codec_dev_sample_info_t fs = {}; fs.bits_per_sample = 16; fs.channel = 2; fs.sample_rate = 16000; fs.mclk_multiple = 256;
    OK(c->set_fs(c, &fs));
}
/// The DAC side: from `lo` dB in `step`s to `hi`.
static void playback(const audio_codec_if_t *c, Chip *chip, double lo, double hi, double step, double tol, bool mutes = true, bool restarts = true, double base = 0) {
    if (c->enable) OK(c->enable(c, true));
    format(c, chip, "play.bits");
    OK(c->mute(c, false));
    SAME(chip_get(chip, "play.live"), 1); SAME(chip_get(chip, "play.master"), 0);
    for (double db = lo; db <= hi; db += step) { OK(c->set_vol(c, db)); NEAR(chip_get(chip, "play.db0"), db + base, tol); }
    c->set_vol(c, 0);
    OK(c->mute(c, true)); if (mutes) SAME(chip_get(chip, "play.live"), 0);
    OK(c->mute(c, false)); SAME(chip_get(chip, "play.live"), 1);
    if (restarts && c->enable && c->enable(c, false) == 0) { SAME(chip_get(chip, "play.live"), 0); OK(c->enable(c, true)); c->mute(c, false); SAME(chip_get(chip, "play.live"), 1); }
}
static void capture(const audio_codec_if_t *c, Chip *chip, double lo, double hi, double step, double base) {
    SAME(chip_get(chip, "rec.live"), 1);
    c->set_mic_gain(c, lo);
    double zero = chip_get(chip, "rec.db0") - lo;
    NEAR(zero, base, 0.51);
    for (double db = lo; db <= hi; db += step) { OK(c->set_mic_gain(c, db)); NEAR(chip_get(chip, "rec.db0") - zero, db, 0.01); }
    if (c->mute_mic) { OK(c->mute_mic(c, true)); SAME(chip_get(chip, "rec.live"), 0); OK(c->mute_mic(c, false)); SAME(chip_get(chip, "rec.live"), 1); }
}

int main() {
    ctrl.open = open_; ctrl.is_open = is_open; ctrl.read_reg = rd; ctrl.write_reg = wr; ctrl.close = close_; ctrl.get_info = info;
    {
        Chip *chip = start("es8311");
        es8311_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_BOTH; cfg.pa_pin = -1; cfg.use_mclk = true; cfg.hw_gain = flat;
        auto *c = es8311_codec_new(&cfg); CHECK(c);
        if (c) { playback(c, chip, -95.5, 32, 0.5, 0.01); capture(c, chip, 0, 42, 6, 30); }   // the driver opens the PGA at 30 dB
    }
    {
        Chip *chip = start("es8388");
        es8388_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_BOTH; cfg.pa_pin = -1; cfg.hw_gain = flat;
        auto *c = es8388_codec_new(&cfg); CHECK(c);
        if (c) { playback(c, chip, -96, 0, 0.5, 0.01); capture(c, chip, 0, 24, 3, 0); }
    }
    {
        Chip *chip = start("es8389");
        es8389_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_BOTH; cfg.pa_pin = -1; cfg.use_mclk = true; cfg.hw_gain = flat;
        auto *c = es8389_codec_new(&cfg); CHECK(c);
        if (c) {
            // its mute sets the ADC's bits (20h), not the DAC's (40h), by the datasheet
            playback(c, chip, -95.5, 32, 0.5, 0.01, false);
            SAME(chip_get(chip, "rec.live"), 1); OK(c->mute(c, true)); SAME(chip_get(chip, "rec.live"), 0); OK(c->mute(c, false));
            // its gains are the datasheet's 3.5 dB and 3 dB steps above
            for (double db = 3; db <= 36; db += 3) { OK(c->set_mic_gain(c, db)); NEAR(chip_get(chip, "rec.db0"), db + 0.5, 0.01); }
        }
    }
    {
        Chip *chip = start("es8374");
        es8374_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_BOTH; cfg.pa_pin = -1;
        auto *c = es8374_codec_new(&cfg); CHECK(c);
        // disabled it is told to stop (00h = 7Fh) and nothing in the driver starts it again: whether the
        // part comes back is not known, so a second enable is not checked
        if (c) { playback(c, chip, -96, 0, 0.5, 0.01, true, false); for (double db = 0; db <= 21; db += 3) { c->set_mic_gain(c, db); NEAR(chip_get(chip, "rec.db0"), db, 0.01); } }
    }
    {
        Chip *chip = start("es8156");
        es8156_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.pa_pin = -1; cfg.hw_gain = flat;
        auto *c = es8156_codec_new(&cfg); CHECK(c);
        if (c) playback(c, chip, -95.5, 32, 0.5, 0.01);
    }
    {
        Chip *chip = start("tas5805m");
        tas5805m_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_DAC; cfg.reset_pin = -1; cfg.hw_gain = flat;
        auto *c = tas5805m_codec_new(&cfg); CHECK(c);
        if (c) playback(c, chip, -100, 0, 0.5, 0.01, true, true, -9.5);   // its table sets AGAIN (54h) to 13h
    }
    {
        Chip *chip = start("es7243e");
        es7243e_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl;
        auto *c = es7243e_codec_new(&cfg); CHECK(c);
        if (c) { OK(c->enable(c, true)); SAME(chip_get(chip, "rec.live"), 1); c->set_mic_gain(c, 0); double z = chip_get(chip, "rec.db0"); for (double db : {3., 12., 24., 30., 34.5, 36., 37.5}) { OK(c->set_mic_gain(c, db)); NEAR(chip_get(chip, "rec.db0") - z, db, 0.01); } OK(c->enable(c, false)); SAME(chip_get(chip, "rec.live"), 0); }
    }
    {
        Chip *chip = start("aw88298");
        aw88298_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.gpio_if = &gpio; cfg.reset_pin = -1; cfg.hw_gain = flat;
        auto *c = aw88298_codec_new(&cfg); CHECK(c);
        if (c) {
            OK(c->enable(c, true));
            esp_codec_dev_sample_info_t fs = {}; fs.bits_per_sample = 16; fs.channel = 1; fs.sample_rate = 16000; OK(c->set_fs(c, &fs));
            OK(c->mute(c, false));
            for (double db = -95.5; db <= 0; db += 0.5) { OK(c->set_vol(c, db)); NEAR_AT(oracle::num(db), 20 * log10(chip_get(chip, "gain")), db, 0.05); }
            OK(c->mute(c, true)); SAME(chip_get(chip, "gain"), 0); OK(c->mute(c, false)); CHECK(chip_get(chip, "gain") > 0);
            OK(c->enable(c, false)); SAME(chip_get(chip, "gain"), 0);
        }
    }
    {
        Chip *chip = start("es7210");
        // two microphones on standard I2S, then three and four as a TDM frame
        for (int mics : {ES7210_SEL_MIC1 | ES7210_SEL_MIC2, ES7210_SEL_MIC1 | ES7210_SEL_MIC2 | ES7210_SEL_MIC3, ES7210_SEL_MIC1 | ES7210_SEL_MIC2 | ES7210_SEL_MIC3 | ES7210_SEL_MIC4}) {
            es7210_codec_cfg_t cfg = {}; cfg.ctrl_if = &ctrl; cfg.mic_selected = mics;
            auto *c = es7210_codec_new(&cfg); CHECK(c);
            if (!c) break;
            OK(c->enable(c, true));
            esp_codec_dev_sample_info_t fs = {}; fs.bits_per_sample = 16; fs.channel = 2; fs.sample_rate = 16000; OK(c->set_fs(c, &fs));
            for (double db : {0., 3., 15., 30., 34.5, 36., 37.5}   /* the driver takes 33 dB for 30 */) {
                OK(c->set_mic_gain(c, db));
                double want = 1000 * pow(10, (db - 30) / 20);
                if (mics == 3) { NEAR(chip_get(chip, "slot0of2"), want, 1); NEAR(chip_get(chip, "slot1of2"), want, 1); }
                else for (int s = 0; s < 4; s++) NEAR_AT("slot " + std::to_string(s), chip_get(chip, ("slot" + std::to_string(s) + "of4").c_str()), s == 3 && mics == 7 ? 0 : want, 1);
            }
            if (c->set_mic_channel_gain && mics == 15) {
                OK(c->set_mic_channel_gain(c, ESP_CODEC_DEV_MAKE_CHANNEL_MASK(2), 0));
                OK(c->set_mic_gain(c, 30)); OK(c->set_mic_channel_gain(c, ESP_CODEC_DEV_MAKE_CHANNEL_MASK(2), 0));
                NEAR(chip_get(chip, "slot1of4"), 1000 * pow(10, -30 / 20.), 1);   // the frame is MIC1, MIC3, MIC2, MIC4
                NEAR(chip_get(chip, "slot0of4"), 1000, 1);
            }
            if (c->mute_mic) { OK(c->mute_mic(c, true)); SAME(chip_get(chip, "slot0of2"), 0); OK(c->mute_mic(c, false)); }
            OK(c->enable(c, false)); CHECK(chip_get(chip, "slot0of2") <= 0);
        }
    }
    return oracle::finish("codecs");
}
