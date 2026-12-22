// Espressif's esp_lcd panel and touch drivers against the models. The display's picture is held
// against the controllers' address tables (datasheets ST7789V §8.12, ILI9341 §8.2.29, GC9A01A
// §6.2.16: MV exchanges the counters, MX mirrors the columns, MY the rows), the touch points
// against the fingers in every setting of the drivers' own swap and mirror flags.
// include: shim esp-idf/components/esp_lcd/include esp-idf/components/esp_lcd/interface
// include: esp-bsp/components/lcd/esp_lcd_gc9a01/include esp-bsp/components/lcd/esp_lcd_ili9341/include
// include: esp-bsp/components/lcd/esp_lcd_st7796/include esp-bsp/components/lcd/esp_lcd_st7796/priv_include
// include: esp-iot-solution/components/display/lcd/esp_lcd_st77916/include esp-iot-solution/components/display/lcd/esp_lcd_st77916/priv_include
// include: esp-iot-solution/components/display/lcd/esp_lcd_co5300/include esp-iot-solution/components/display/lcd/esp_lcd_co5300/priv_include
// include: esp-iot-solution/components/display/lcd/esp_lcd_sh8601/include esp-iot-solution/components/display/lcd/esp_lcd_gc9107/include
// include: esp-iot-solution/components/display/lcd/esp_lcd_spd2010/include
// include: esp-bsp/components/lcd_touch/esp_lcd_touch/include esp-bsp/components/lcd_touch/esp_lcd_touch_gt911/include
// include: esp-bsp/components/lcd_touch/esp_lcd_touch_gt1151/include esp-bsp/components/lcd_touch/esp_lcd_touch_ft5x06/include
// include: esp-bsp/components/lcd_touch/esp_lcd_touch_cst816s/include esp-bsp/components/lcd_touch/esp_lcd_touch_tt21100/include
// sources: esp-idf/components/esp_lcd/src/esp_lcd_panel_st7789.c esp-idf/components/esp_lcd/src/esp_lcd_panel_ssd1306.c
// sources: esp-idf/components/esp_lcd/src/esp_lcd_panel_ops.c esp-idf/components/esp_lcd/src/esp_lcd_panel_io.c
// sources: esp-bsp/components/lcd/esp_lcd_gc9a01/esp_lcd_gc9a01.c esp-bsp/components/lcd/esp_lcd_ili9341/esp_lcd_ili9341.c
// sources: esp-bsp/components/lcd/esp_lcd_st7796/esp_lcd_st7796_general.c
// sources: esp-iot-solution/components/display/lcd/esp_lcd_st77916/esp_lcd_st77916_spi.c
// sources: esp-iot-solution/components/display/lcd/esp_lcd_co5300/esp_lcd_co5300_spi.c
// sources: esp-iot-solution/components/display/lcd/esp_lcd_sh8601/esp_lcd_sh8601.c esp-iot-solution/components/display/lcd/esp_lcd_gc9107/esp_lcd_gc9107.c
// sources: esp-iot-solution/components/display/lcd/esp_lcd_spd2010/esp_lcd_spd2010.c
// sources: esp-bsp/components/lcd_touch/esp_lcd_touch/esp_lcd_touch.c esp-bsp/components/lcd_touch/esp_lcd_touch_gt911/esp_lcd_touch_gt911.c
// sources: esp-bsp/components/lcd_touch/esp_lcd_touch_gt1151/esp_lcd_touch_gt1151.c esp-bsp/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c
// sources: esp-bsp/components/lcd_touch/esp_lcd_touch_cst816s/esp_lcd_touch_cst816s.c esp-bsp/components/lcd_touch/esp_lcd_touch_tt21100/esp_lcd_touch_tt21100.c
// flags: -include stdlib.h -Drgb_endian=rgb_ele_order -DLCD_RGB_ENDIAN_RGB=LCD_RGB_ELEMENT_ORDER_RGB -DLCD_RGB_ENDIAN_BGR=LCD_RGB_ELEMENT_ORDER_BGR -DCONFIG_ESP_LCD_TOUCH_MAX_POINTS=5 -DCONFIG_ESP_LCD_TOUCH_MAX_BUTTONS=1
#include "oracle.hpp"
#include <functional>
extern "C" {
#include "esp_lcd_co5300.h"
#include "esp_lcd_gc9107.h"
#include "esp_lcd_gc9a01.h"
#include "esp_lcd_ili9341.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_io_interface.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_ssd1306.h"
#include "esp_lcd_panel_vendor.h"
#include "esp_lcd_sh8601.h"
#include "esp_lcd_spd2010.h"
#include "esp_lcd_st7796.h"
#include "esp_lcd_st77916.h"
#include "esp_lcd_touch.h"
#include "esp_lcd_touch_cst816s.h"
#include "esp_lcd_touch_ft5x06.h"
#include "esp_lcd_touch_gt1151.h"
#include "esp_lcd_touch_gt911.h"
#include "esp_lcd_touch_tt21100.h"
esp_err_t esp_lcd_new_panel_st7796_general(const esp_lcd_panel_io_handle_t, const esp_lcd_panel_dev_config_t *, esp_lcd_panel_handle_t *);
esp_err_t esp_lcd_new_panel_st77916_spi(const esp_lcd_panel_io_handle_t, const esp_lcd_panel_dev_config_t *, esp_lcd_panel_handle_t *);
esp_err_t esp_lcd_new_panel_co5300_spi(const esp_lcd_panel_io_handle_t, const esp_lcd_panel_dev_config_t *, esp_lcd_panel_handle_t *);
}
using oracle::bus;
#define OK(call) SAME(call, 0)

enum { RST = 6 };
static Glass *glass;
static Chip *finger;
extern "C" {
esp_err_t gpio_set_level(gpio_num_t pin, uint32_t level) { if (pin == RST && !level) { if (glass) panel_reset(glass); } if (pin == RST && finger) chip_set(finger, "reset", !level); return ESP_OK; }
int gpio_get_level(gpio_num_t) { return finger ? !chip_get(finger, "int_low") : 1; }
}

// ------------------------------------------------------------------ displays
/// esp_lcd's SPI port as esp_lcd_panel_io_spi.c clocks it: D/C on four lines, a 32-bit command on
/// quad SPI; I2C for the OLEDs (a control byte in front).
struct Io { esp_lcd_panel_io_t base; bool quad; bool i2c; };
static void cmd(Io *io, int c) {
    if (c < 0) return;
    if (io->quad) { uint8_t b[4] = {(uint8_t)(c >> 24), (uint8_t)(c >> 16), (uint8_t)(c >> 8), (uint8_t)c}; panel_write(glass, b, 32); return; }
    uint8_t b = c; panel_dc(glass, false); panel_write(glass, &b, 8); panel_dc(glass, true);
}
static esp_err_t tx(esp_lcd_panel_io_t *p, int c, const void *d, size_t n) { Io *io = (Io *)p; cmd(io, c); if (n) panel_write(glass, (const uint8_t *)d, n * 8); panel_deselect(glass); return ESP_OK; }
static esp_err_t rx(esp_lcd_panel_io_t *p, int c, void *d, size_t n) { cmd((Io *)p, c); panel_read(glass, (uint8_t *)d, n * 8); panel_deselect(glass); return ESP_OK; }
static esp_err_t cbs(esp_lcd_panel_io_t *, const esp_lcd_panel_io_callbacks_t *, void *) { return ESP_OK; }

typedef esp_err_t (*New)(const esp_lcd_panel_io_handle_t, const esp_lcd_panel_dev_config_t *, esp_lcd_panel_handle_t *);
struct Mount { bool x, y; };

static void display(const char *spec, New make, bool quad, bool bgr, bool invert, Mount m, void *vendor = nullptr, int step = 1) {
    oracle::begin((std::string(spec) + " (esp_lcd)").c_str());
    glass = panel_new(spec);
    Io io = {}; io.base.tx_param = tx; io.base.tx_color = tx; io.base.rx_param = rx; io.base.register_event_callbacks = cbs; io.quad = quad;
    esp_lcd_panel_dev_config_t cfg = {};
    cfg.reset_gpio_num = RST; cfg.rgb_ele_order = bgr ? LCD_RGB_ELEMENT_ORDER_BGR : LCD_RGB_ELEMENT_ORDER_RGB; cfg.bits_per_pixel = 16; cfg.vendor_config = vendor;
    esp_lcd_panel_handle_t p = nullptr;
    if (make(&io.base, &cfg, &p) != ESP_OK || !CHECK(p)) return;
    OK(esp_lcd_panel_reset(p)); OK(esp_lcd_panel_init(p)); OK(esp_lcd_panel_invert_color(p, invert)); OK(esp_lcd_panel_disp_on_off(p, true));
    uint32_t w, h; panel_frame(glass, &w, &h);
    // the quad-SPI AMOLED drivers leave waking up and the luminance to the application
    if (quad) { uint8_t bright = 0xff; tx(&io.base, 0x02 << 24 | 0x11 << 8, nullptr, 0); tx(&io.base, 0x02 << 24 | 0x51 << 8, &bright, 1); }
    std::vector<uint8_t> black(w * h * 2);
    for (int o = 0; o < 8; o++) {
        bool swap = o & 4, mx = o & 2, my = o & 1;
        if (swap && esp_lcd_panel_swap_xy(p, true) != ESP_OK) continue;
        if (!swap) esp_lcd_panel_swap_xy(p, false);
        if (esp_lcd_panel_mirror(p, mx, my) != ESP_OK) continue;   // not every controller can
        int lw = swap ? h : w, lh = swap ? w : h;
        OK(esp_lcd_panel_draw_bitmap(p, 0, 0, lw, lh, black.data()));
        struct { int x, y; uint16_t c; } dots[] = {{0, 0, 0xf800}, {lw - step, 0, 0x07e0}, {0, lh - step, 0x001f}, {lw / 3 / step * step, lh / 5 / step * step, 0xffe0}};
        for (auto &d : dots) { std::vector<uint8_t> px; for (int i = 0; i < step * step; i++) { px.push_back(d.c >> 8); px.push_back(d.c); } OK(esp_lcd_panel_draw_bitmap(p, d.x, d.y, d.x + step, d.y + step, px.data())); }
        const uint16_t *f = panel_frame(glass, &w, &h);
        for (auto &d : dots) {
            int c = swap ? d.y : d.x, r = swap ? d.x : d.y;
            if (mx) c = w - 1 - c;
            if (my) r = h - 1 - r;
            if (m.x) c = w - 1 - c;
            if (m.y) r = h - 1 - r;
            SAME_AT("swap " + std::to_string(swap) + " mirror " + std::to_string(mx) + std::to_string(my) + " (" + std::to_string(d.x) + "," + std::to_string(d.y) + ")", f[r * w + c], d.c);
        }
        int lit = 0; for (uint32_t i = 0; i < w * h; i++) lit += f[i] != 0;
        SAME(lit, 4 * step * step);
    }
    esp_lcd_panel_swap_xy(p, false); esp_lcd_panel_mirror(p, false, false);
    OK(esp_lcd_panel_disp_on_off(p, false)); const uint16_t *f = panel_frame(glass, &w, &h); int lit = 0; for (uint32_t i = 0; i < w * h; i++) lit += f[i] != 0; SAME(lit, 0);
    finger = nullptr;
}

// ------------------------------------------------------------------ touch
struct TouchIo { esp_lcd_panel_io_t base; uint8_t addr; int reg_bytes; };
static esp_err_t ttx(esp_lcd_panel_io_t *p, int c, const void *d, size_t n) {
    TouchIo *io = (TouchIo *)p; std::vector<uint8_t> b;
    if (c >= 0) { if (io->reg_bytes > 1) b.push_back(c >> 8); b.push_back(c); }
    b.insert(b.end(), (const uint8_t *)d, (const uint8_t *)d + n);
    return bus.write(io->addr, b.data(), b.size()) ? ESP_OK : ESP_FAIL;
}
static esp_err_t trx(esp_lcd_panel_io_t *p, int c, void *d, size_t n) {
    TouchIo *io = (TouchIo *)p; uint8_t r[2] = {(uint8_t)(io->reg_bytes > 1 ? c >> 8 : c), (uint8_t)c};
    if (c < 0) return bus.read(io->addr, (uint8_t *)d, n) ? ESP_OK : ESP_FAIL;
    return bus.write_read(io->addr, r, io->reg_bytes, (uint8_t *)d, n) ? ESP_OK : ESP_FAIL;
}
typedef esp_err_t (*NewTouch)(const esp_lcd_panel_io_handle_t, const esp_lcd_touch_config_t *, esp_lcd_touch_handle_t *);
static void touch(const char *chip, uint8_t addr, int reg_bytes, NewTouch make, int w, int h, int fingers) {
    oracle::begin((std::string(chip) + " (esp_lcd_touch)").c_str());
    glass = nullptr;
    finger = bus.add(addr, chip, w, h);
    TouchIo io = {}; io.base.tx_param = ttx; io.base.rx_param = trx; io.addr = addr; io.reg_bytes = reg_bytes;
    for (int o = 0; o < 8; o++) {
        esp_lcd_touch_config_t cfg = {};
        cfg.x_max = w; cfg.y_max = h; cfg.rst_gpio_num = (gpio_num_t)RST; cfg.int_gpio_num = GPIO_NUM_NC;
        cfg.flags.swap_xy = o >> 2; cfg.flags.mirror_x = o >> 1; cfg.flags.mirror_y = o;
        esp_lcd_touch_handle_t t = nullptr;
        if (make(&io.base, &cfg, &t) != ESP_OK || !CHECK(t)) return;
        bus.ms(300);
        int at[][2] = {{0, 0}, {w - 1, 0}, {0, h - 1}, {w - 1, h - 1}, {w / 3, h / 5}};
        for (auto &a : at) {
            chip_touch(finger, 0, a[0], a[1], true); bus.ms(30);
            uint16_t x[5], y[5], s[5]; uint8_t n = 0;
            OK(esp_lcd_touch_read_data(t)); bool any = esp_lcd_touch_get_coordinates(t, x, y, s, &n, 5);
            CHECK(any); SAME(n, 1);
            // esp_lcd_touch.c mirrors x_max - x, not x_max - 1 - x
            int ex = a[0], ey = a[1];
            if (o & 2) ex = w - ex;
            if (o & 1) ey = h - ey;
            if (o & 4) std::swap(ex, ey);
            if (n) { SAME(x[0], ex); SAME(y[0], ey); }
            chip_touch(finger, 0, a[0], a[1], false); bus.ms(30);
            OK(esp_lcd_touch_read_data(t)); n = 9; any = esp_lcd_touch_get_coordinates(t, x, y, s, &n, 5); CHECK(!any); SAME(n, 0);
        }
        if (fingers > 1) {
            chip_touch(finger, 0, 10, 20, true); chip_touch(finger, 1, w - 30, h - 40, true); bus.ms(30);
            uint16_t x[5], y[5], s[5]; uint8_t n = 0;
            // a chip that holds its report until it is read has the first finger alone in it
            OK(esp_lcd_touch_read_data(t)); bus.ms(30); OK(esp_lcd_touch_read_data(t)); esp_lcd_touch_get_coordinates(t, x, y, s, &n, 5); SAME(n, 2);
            chip_touch(finger, 0, 10, 20, false); chip_touch(finger, 1, w - 30, h - 40, false); bus.ms(30); esp_lcd_touch_read_data(t);
        }
        esp_lcd_touch_del(t);
    }
}

static esp_err_t gt1151(const esp_lcd_panel_io_handle_t i, const esp_lcd_touch_config_t *c, esp_lcd_touch_handle_t *t) { return esp_lcd_touch_new_i2c_gt1151(i, c, t); }
static esp_err_t ili(const esp_lcd_panel_io_handle_t i, const esp_lcd_panel_dev_config_t *c, esp_lcd_panel_handle_t *p) { return esp_lcd_new_panel_ili9341(i, c, p); }

int main() {
    display("ST7789", esp_lcd_new_panel_st7789, false, false, true, {});
    display("ILI9341", ili, false, true, false, {});
    display("GC9A01", esp_lcd_new_panel_gc9a01, false, true, true, {true, false});
    display("GC9107", esp_lcd_new_panel_gc9107, false, false, false, {});
    display("ST7796", esp_lcd_new_panel_st7796_general, false, false, false, {});
    st77916_vendor_config_t v1 = {}; v1.flags.use_qspi_interface = 1; display("ST77916", esp_lcd_new_panel_st77916_spi, true, false, true, {}, &v1);
    co5300_vendor_config_t v2 = {}; v2.flags.use_qspi_interface = 1; display("CO5300", esp_lcd_new_panel_co5300_spi, true, false, false, {}, &v2, 2);
    sh8601_vendor_config_t v3 = {}; v3.flags.use_qspi_interface = 1; display("SH8601", esp_lcd_new_panel_sh8601, true, false, false, {}, &v3, 2);
    spd2010_vendor_config_t v4 = {}; v4.flags.use_qspi_interface = 1; display("SPD2010", esp_lcd_new_panel_spd2010, true, false, false, {}, &v4, 4);

    touch("gt911", 0x5d, 2, esp_lcd_touch_new_i2c_gt911, 480, 800, 2);
    touch("gt1151", 0x14, 2, gt1151, 480, 800, 2);
    touch("ft5x06", 0x38, 1, esp_lcd_touch_new_i2c_ft5x06, 480, 320, 2);
    touch("ft6336u", 0x38, 1, esp_lcd_touch_new_i2c_ft5x06, 320, 240, 2);
    touch("cst816s", 0x15, 1, esp_lcd_touch_new_i2c_cst816s, 240, 240, 1);
    touch("cst820", 0x15, 1, esp_lcd_touch_new_i2c_cst816s, 240, 320, 1);
    touch("tt21100", 0x24, 0, esp_lcd_touch_new_i2c_tt21100, 320, 240, 2);
    return oracle::finish("esp_lcd");
}
