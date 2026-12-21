// LovyanGFX's panel and touch classes, with the settings M5GFX and the vendors give their boards,
// against the display and touch models: the picture on the glass in every rotation, colours,
// inversion, reading back, fingers in the library's screen coordinates.
// include: LovyanGFX/src
// sources: LovyanGFX/src/lgfx/v1/LGFXBase.cpp LovyanGFX/src/lgfx/v1/lgfx_fonts.cpp LovyanGFX/src/lgfx/v1/lgfx_v1.cpp
// sources: LovyanGFX/src/lgfx/v1/lgfx_v1_panel.cpp LovyanGFX/src/lgfx/v1/lgfx_v1_touch.cpp
// sources: LovyanGFX/src/lgfx/utility/lgfx_miniz.c LovyanGFX/src/lgfx/utility/lgfx_pngle.c LovyanGFX/src/lgfx/utility/lgfx_qoi.c
// sources: LovyanGFX/src/lgfx/utility/lgfx_qrcode.c LovyanGFX/src/lgfx/utility/lgfx_tjpgd.c
// flags: -DLGFX_LINUX_FB -DLGFX_USE_V1 -ffunction-sections -fdata-sections -Wl,--gc-sections
#include "oracle.hpp"
#include <functional>
#include <LovyanGFX.hpp>
#include <lgfx/v1/panel/Panel_CO5300.hpp>
#include <lgfx/v1/panel/Panel_GC9A01.hpp>
#include <lgfx/v1/panel/Panel_GDEW0154D67.hpp>
#include <lgfx/v1/panel/Panel_GDEW0154M09.hpp>
#include <lgfx/v1/panel/Panel_ILI9341.hpp>
#include <lgfx/v1/panel/Panel_ILI9342.hpp>
#include <lgfx/v1/panel/Panel_JD9853.hpp>
#include <lgfx/v1/panel/Panel_SSD1306.hpp>
#include <lgfx/v1/panel/Panel_SSD1677.hpp>
#include <lgfx/v1/panel/Panel_ST7735.hpp>
#include <lgfx/v1/panel/Panel_ST7789.hpp>
#include <lgfx/v1/panel/Panel_ST7796.hpp>
#include <lgfx/v1/panel/Panel_ST77916.hpp>
#include <lgfx/v1/touch/Touch_CSTxxx.hpp>
#include <lgfx/v1/touch/Touch_FT5x06.hpp>
#include <lgfx/v1/touch/Touch_GT911.hpp>
#include <lgfx/v1/touch/Touch_TT21xxx.hpp>
#include <lgfx/v1/touch/Touch_XPT2046.hpp>
using oracle::bus;

// ------------------------------------------------------------------ the platform layer
enum { CS = 5, RST = 6, INT = 7, BUSY = 8 };
static Glass *glass;
static Chip *finger;
namespace lgfx { inline namespace v1 {
unsigned long millis() { return bus.now / 1000000; }
unsigned long micros() { return bus.now / 1000; }
void delay(unsigned long ms) { bus.ms(ms); if (glass) panel_advance(glass, bus.now); }
void delayMicroseconds(unsigned int us) { bus.pass(us * 1000ull); if (glass) panel_advance(glass, bus.now); }
void gpio_hi(uint32_t pin) { if (glass && pin == CS) panel_deselect(glass); if (glass && pin == RST) panel_reset(glass); }
void gpio_lo(uint32_t) {}
bool gpio_in(uint32_t pin) { if (pin == BUSY && glass) return panel_busy(glass) == 1; return pin == INT && finger ? !chip_get(finger, "int_low") : true; }
void pinMode(int_fast16_t, pin_mode_t) {}
void lgfxPinMode(int_fast16_t, pin_mode_t) {}
namespace spi {
cpp::result<void, error_t> init(int, int, int, int) { return {}; }
void release(int) {}
void beginTransaction(int, uint32_t, int) {}
void endTransaction(int) {}
void writeBytes(int, const uint8_t *, size_t) {}
void readBytes(int, uint8_t *, size_t) {}
}
namespace i2c {
using R = cpp::result<void, error_t>;
static R r(bool ok) { if (ok) return {}; return cpp::fail(error_t::connection_lost); }
static int cur;
R init(int, int, int) { return {}; }
R release(int) { return {}; }
R restart(int, int a, uint32_t, bool read) { cur = a; bus.pass(22500); Chip *c = bus.at(a); return r(c && chip_start(c, read)); }
R beginTransaction(int p, int a, uint32_t f, bool read) { return restart(p, a, f, read); }
R endTransaction(int) { if (Chip *c = bus.at(cur)) chip_stop(c); return {}; }
R writeBytes(int, const uint8_t *d, size_t n) { bool ok = true; for (size_t i = 0; i < n; i++) { bus.pass(22500); ok = chip_write(bus.at(cur), d[i]) && ok; } return r(ok); }
R readBytes(int, uint8_t *d, size_t n, bool) { for (size_t i = 0; i < n; i++) { bus.pass(22500); d[i] = chip_read(bus.at(cur)); } return {}; }
R transactionWrite(int, int a, const uint8_t *d, uint8_t n, uint32_t) { return r(bus.write(a, d, n)); }
R transactionRead(int, int a, uint8_t *d, uint8_t n, uint32_t) { return r(bus.read(a, d, n)); }
R transactionWriteRead(int, int a, const uint8_t *w, uint8_t wn, uint8_t *d, size_t n, uint32_t) { return r(bus.write_read(a, w, wn, d, n)); }
cpp::result<uint8_t, error_t> readRegister8(int, int a, uint8_t reg, uint32_t) { uint8_t v; if (bus.read_reg(a, reg, &v, 1)) return v; return cpp::fail(error_t::connection_lost); }
R writeRegister8(int, int a, uint8_t reg, uint8_t d, uint8_t mask, uint32_t) { uint8_t v = 0; if (mask) bus.read_reg(a, reg, &v, 1); v = (v & mask) | d; return r(bus.write_reg(a, reg, &v, 1)); }
}
}}

/// A 4-line serial bus into the display model.
struct Wire : lgfx::IBus {
    bool quad = false;
    lgfx::bus_type_t busType() const override { return lgfx::bus_type_t::bus_spi; }
    bool init() override { return true; }
    void release() override {}
    void beginTransaction() override {}
    void endTransaction() override {}
    void wait() override {}
    bool busy() const override { return false; }
    void initDMA() override {}
    void addDMAQueue(const uint8_t *d, uint32_t n) override { writeBytes(d, n, true, true); }
    void execDMAQueue() override {}
    std::vector<uint8_t> dma;
    uint8_t *getDMABuffer(uint32_t n) override { dma.resize(n); return dma.data(); }
    void flush() override {}
    bool writeCommand(uint32_t d, uint_fast8_t bits) override { panel_dc(glass, false); panel_write(glass, (uint8_t *)&d, bits); panel_dc(glass, true); return true; }
    void writeData(uint32_t d, uint_fast8_t bits) override { panel_write(glass, (uint8_t *)&d, bits); }
    void writeDataRepeat(uint32_t d, uint_fast8_t bits, uint32_t n) override { while (n--) panel_write(glass, (uint8_t *)&d, bits); }
    void writePixels(lgfx::pixelcopy_t *p, uint32_t n) override { std::vector<uint8_t> b(n * p->dst_bits / 8 + 16); p->fp_copy(b.data(), 0, n, p); panel_write(glass, b.data(), n * p->dst_bits); }
    void writeBytes(const uint8_t *d, uint32_t n, bool dc, bool) override { panel_dc(glass, dc); panel_write(glass, d, n * 8); panel_dc(glass, true); }
    void beginRead() override { panel_dc(glass, true); }
    void endRead() override {}
    uint32_t readData(uint_fast8_t bits) override { uint8_t b[8] = {}; panel_read(glass, b, bits); uint32_t v; memcpy(&v, b, 4); return v; }
    bool readBytes(uint8_t *d, uint32_t n, bool) override { panel_read(glass, d, n * 8); return true; }
    void readPixels(void *dst, lgfx::pixelcopy_t *p, uint32_t n) override {
        uint32_t bytes = p->src_bits / 8, at = 0; uint8_t buf[24]; p->src_data = buf;
        for (uint32_t len; n; n -= len) { len = n < 4 ? n : 4; readBytes(buf, len * bytes, true); p->src_x = 0; at = p->fp_copy(dst, at, at + len, p); }
    }
};

// ------------------------------------------------------------------ displays
struct Setup { int w, h, mw, mh, ox, oy, rot; bool invert, rgb, readable; const char *turned = ""; };
// `turned`: the bare controller's specification has its RAM on the glass as it is, where the
// modules the library's table is written for need its SS (sources) or GS (gates) in B6h

template <class P> static void display(const char *spec, Setup s, bool deep = true) {
    oracle::begin((std::string(spec) + " (LovyanGFX)").c_str());
    glass = panel_new(spec);
    Wire wire; P panel; lgfx::LGFX_Device lcd;
    auto cfg = panel.config();
    cfg.pin_cs = CS; cfg.pin_rst = RST; cfg.pin_busy = -1;
    cfg.panel_width = s.w; cfg.panel_height = s.h; cfg.memory_width = s.mw; cfg.memory_height = s.mh; cfg.offset_x = s.ox; cfg.offset_y = s.oy; cfg.offset_rotation = s.rot;
    cfg.invert = s.invert; cfg.rgb_order = s.rgb; cfg.readable = s.readable; cfg.bus_shared = false;
    panel.config(cfg); panel.setBus(&wire); lcd.setPanel(&panel);
    CHECK(lcd.init());
    for (int depth : {16, 24}) {
        if (depth == 24 && !deep) continue;
        lcd.setColorDepth(depth);
        for (int r = 0; r < 8; r++) {
            lcd.setRotation(r);
            lcd.fillScreen(0x000000u);
            int w = lcd.width(), h = lcd.height();
            struct { int x, y; uint32_t rgb; uint16_t want; } dots[] = {
                {0, 0, 0xff0000u, 0xf800}, {w - 1, 0, 0x00ff00u, 0x07e0}, {0, h - 1, 0x0000ffu, 0x001f}, {w - 1, h - 1, 0xffffffu, 0xffff}, {w / 3, h / 5, 0xff00ffu, 0xf81f}};
            for (auto &d : dots) lcd.drawPixel(d.x, d.y, d.rgb);
            // an image, not a fill: the pixels in the order the window is written
            uint16_t img[12]; for (int i = 0; i < 12; i++) img[i] = __builtin_bswap16(0x0841 * (i + 1));
            lcd.pushImage(w / 2, h / 2, 4, 3, (lgfx::swap565_t *)img);
            uint32_t gw, gh; const uint16_t *f = panel_frame(glass, &gw, &gh);
            std::string at = "rotation " + std::to_string(r) + " depth " + std::to_string(depth);
            // the library's rotations (Panel_FrameBufferBase::drawPixelPreclipped): clockwise
            // quarter turns, 4..7 of the flipped picture; offset_rotation is in the glass
            auto on_glass = [&](int x, int y) {
                if ((1u << r) & 0b10010110) y = h - 1 - y;
                if (r & 2) x = w - 1 - x;
                if (r & 1) std::swap(x, y);
                if (*s.turned == 'x') x = gw - 1 - x;
                if (*s.turned == 'y') y = gh - 1 - y;
                return f[y * gw + x];
            };
            for (auto &d : dots) SAME_AT(at + " (" + std::to_string(d.x) + "," + std::to_string(d.y) + ")", on_glass(d.x, d.y), d.want);
            for (int i = 0; i < 12; i++) SAME_AT(at + " image", on_glass(w / 2 + i % 4, h / 2 + i / 4), 0x0841 * (i + 1));
            int lit = 0; for (uint32_t i = 0; i < gw * gh; i++) lit += f[i] != 0;
            SAME_AT(at + " pixels lit", lit, 17);
            if (s.readable) for (auto &d : dots) SAME_AT(at + " read back", lcd.readPixel(d.x, d.y), d.want);
        }
    }
    lcd.setRotation(0); lcd.fillScreen(0xff0000u);
    uint32_t gw, gh;
    lcd.invertDisplay(true); SAME(panel_frame(glass, &gw, &gh)[0], 0x07ff); lcd.invertDisplay(false); SAME(panel_frame(glass, &gw, &gh)[0], 0xf800);
    lcd.sleep(); SAME(panel_frame(glass, &gw, &gh)[0], 0); lcd.wakeup(); lgfx::delay(200); SAME(panel_frame(glass, &gw, &gh)[0], 0xf800);
}

/// One-bit glass: an OLED, or e-paper with its BUSY pin, whose picture changes with a refresh.
/// `gates_up`: the driver is for a glass whose first gate is at the bottom, ours has it at the top.
template <class P> static void mono(const char *spec, int w, int h, int rot, bool paper, bool gates_up = false) {
    oracle::begin((std::string(spec) + " (LovyanGFX)").c_str());
    glass = panel_new(spec);
    Wire wire; P panel; lgfx::LGFX_Device lcd;
    auto cfg = panel.config();
    cfg.pin_cs = CS; cfg.pin_rst = RST; cfg.pin_busy = paper ? BUSY : -1; cfg.panel_width = w; cfg.panel_height = h; cfg.offset_rotation = rot; cfg.bus_shared = false;
    panel.config(cfg); panel.setBus(&wire); lcd.setPanel(&panel);
    CHECK(lcd.init());
    uint32_t back = paper ? 0xffffffu : 0, ink = paper ? 0 : 0xffffffu;
    for (int r = 0; r < 4; r++) {
        lcd.setRotation(r); lcd.setEpdMode(lgfx::epd_quality);
        lcd.startWrite(); lcd.fillScreen(back);
        int W = lcd.width(), H = lcd.height();
        int dots[][2] = {{0, 0}, {W - 1, 0}, {0, H - 1}, {W / 3, H / 5}, {W / 3 + 1, H / 5}, {W / 2, H / 2 + 3}};
        for (auto &d : dots) lcd.drawPixel(d[0], d[1], ink);
        lcd.endWrite(); lcd.display(); lcd.waitDisplay(); lgfx::delay(3000);
        uint32_t gw, gh; const uint16_t *f = panel_frame(glass, &gw, &gh);
        int n = 0; for (uint32_t i = 0; i < gw * gh; i++) n += f[i] == (paper ? 0 : 0xffff);
        std::string at = "rotation " + std::to_string(r);
        SAME_AT(at + " pixels", n, 6);
        for (auto &d : dots) { int x = d[0], y = d[1]; if (r == 1 || r == 2) y = H - 1 - y; if (r & 2) x = W - 1 - x; if (r & 1) std::swap(x, y); if (gates_up) y = gh - 1 - y; SAME_AT(at, f[y * gw + x], paper ? 0 : 0xffff); }
    }
}

// ------------------------------------------------------------------ touch
/// The library looks at the INT pin when it is asked, and the GT911 only pulses it: ask as often
/// as a program that draws nothing would, for 60 ms, until it sees `want` fingers.
template <class T> static int poll(T &t, lgfx::touch_point_t *p, int want) {
    int n = -1;
    for (int i = 0; i < 60 && n != want; i++) { n = t.getTouchRaw(p, 5); bus.ms(1); }
    return n;
}
template <class T> static void touch(const char *chip, uint8_t addr, int w, int h, int = 0) {
    oracle::begin((std::string(chip) + " (LovyanGFX)").c_str());
    glass = nullptr;
    finger = bus.add(addr, chip, w, h);
    T t;
    auto cfg = t.config();
    cfg.x_min = 0; cfg.x_max = w - 1; cfg.y_min = 0; cfg.y_max = h - 1; cfg.pin_int = INT; cfg.i2c_addr = addr; cfg.i2c_port = 0; cfg.freq = 400000; cfg.bus_shared = false;
    t.config(cfg);
    bus.ms(300);
    if (!CHECK(t.init())) return;
    lgfx::touch_point_t p[5] = {};
    SAME(t.getTouchRaw(p, 5), 0);
    int at[][2] = {{0, 0}, {w - 1, 0}, {0, h - 1}, {w - 1, h - 1}, {w / 3, h / 5}};
    for (auto &a : at) {
        chip_touch(finger, 0, a[0], a[1], true); int n = poll(t, p, 1);
        SAME(n, 1);
        if (n) { SAME(p[0].x, a[0]); SAME(p[0].y, a[1]); }
        chip_touch(finger, 0, a[0], a[1], false);
        SAME(poll(t, p, 0), 0);
        bus.ms(30);
    }
}
template <class T> static void two_fingers(const char *chip, uint8_t addr, int w, int h) {
    oracle::begin((std::string(chip) + " two fingers (LovyanGFX)").c_str());
    finger = bus.add(addr, chip, w, h);
    T t; auto cfg = t.config(); cfg.x_max = w - 1; cfg.y_max = h - 1; cfg.pin_int = INT; cfg.i2c_addr = addr; t.config(cfg); bus.ms(300); t.init();
    lgfx::touch_point_t p[5]; t.getTouchRaw(p, 5);
    chip_touch(finger, 0, 10, 20, true); chip_touch(finger, 1, w - 30, h - 40, true);
    SAME(poll(t, p, 2), 2); SAME(p[0].x, 10); SAME(p[0].y, 20); SAME(p[1].x, w - 30); SAME(p[1].y, h - 40);
    chip_touch(finger, 0, 10, 20, false);
    SAME(poll(t, p, 1), 1); SAME(p[0].x, w - 30);
}

int main() {
    // M5GFX's board data (src/board_detect/m5/generated/*_board_data.hpp, M5GFX.cpp)
    display<lgfx::Panel_ILI9342>("ILI9342C", {320, 240, 320, 240, 0, 0, 0, true, false, true});           // Core2, CoreS3
    display<lgfx::Panel_ST7789>("ST7789V2", {135, 240, 240, 320, 52, 40, 0, true, false, true});          // StickC Plus
    display<lgfx::Panel_ST7735S>("ST7735S", {80, 160, 132, 162, 26, 1, 2, true, false, true});            // StickC
    display<lgfx::Panel_ST7735S>("ST7735S-128x128", {128, 128, 132, 132, 2, 1, 2, true, false, true});    // AtomS3
    display<lgfx::Panel_GC9107>("GC9107-128x128", {128, 128, 128, 160, 0, 32, 0, false, false, false});   // AtomS3
    display<lgfx::Panel_GC9A01>("GC9A01", {240, 240, 240, 240, 0, 0, 0, true, false, false});             // Dial
    display<lgfx::Panel_JD9853>("JD9853-240x240", {240, 240, 240, 320, 0, 0, 2, false, true, false});     // Chain Captain
    // the library's own defaults for the bare controllers
    display<lgfx::Panel_ILI9341>("ILI9341", {240, 320, 240, 320, 0, 0, 0, false, false, true, "y"});
    display<lgfx::Panel_ST7789>("ST7789", {240, 320, 240, 320, 0, 0, 0, true, true, true});
    display<lgfx::Panel_ST7796>("ST7796", {320, 480, 320, 480, 0, 0, 0, false, true, true, "x"});

    mono<lgfx::Panel_SSD1306>("SSD1306-SPI", 128, 64, 2, false);   // the usual module is mounted half a turn round
    mono<lgfx::Panel_GDEW0154D67>("SSD1681", 200, 200, 0, true);    // CoreInk's successor glass
    mono<lgfx::Panel_GDEW0154M09>("GDEW0154M09", 200, 200, 0, true);   // CoreInk
    mono<lgfx::Panel_SSD1677>("SSD1677", 800, 480, 0, true, true);   // "Gates are reversed on this panel" (Panel_SSD1677.inl, _set_ram_area)

    touch<lgfx::Touch_FT5x06>("ft6336u", 0x38, 320, 240);
    two_fingers<lgfx::Touch_FT5x06>("ft6336u", 0x38, 320, 240);
    touch<lgfx::Touch_FT5x06>("ft5x06", 0x38, 480, 320);
    touch<lgfx::Touch_GT911>("gt911", 0x5d, 480, 800);
    two_fingers<lgfx::Touch_GT911>("gt911", 0x5d, 480, 800);
    touch<lgfx::Touch_CST816S>("cst816s", 0x15, 240, 240);
    touch<lgfx::Touch_CST816S>("cst820", 0x15, 240, 320);
    touch<lgfx::Touch_CST226>("cst226se", 0x5a, 222, 480);
    touch<lgfx::Touch_TT21xxx>("tt21100", 0x24, 320, 240);
    return oracle::finish("lgfx");
}
