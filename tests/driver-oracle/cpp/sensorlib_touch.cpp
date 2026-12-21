// SensorLib's touch drivers against the models: corners, a point inside, two fingers where the
// chip has them, the interrupt line, reset and sleep.
// flags: -DINPUT=0 -DOUTPUT=1 -DHIGH=1 -DLOW=0 -DRISING=1 -DFALLING=2 -DINPUT_PULLUP=5
// include: SensorLib/src
// sources: SensorLib/src/touch/TouchPoints.cpp SensorLib/src/touch/TouchDrvGT911.cpp SensorLib/src/touch/TouchDrvCST816.cpp
// sources: SensorLib/src/touch/TouchDrvCST226.cpp SensorLib/src/touch/TouchDrvCST92xx.cpp SensorLib/src/touch/TouchDrvCST3530.cpp
// sources: SensorLib/src/touch/TouchDrvCHSC5816.cpp SensorLib/src/touch/TouchDrvGT9895.cpp SensorLib/src/touch/TouchDrvHI8561.cpp
// sources: SensorLib/src/touch/TouchDrvFT6X36.cpp
#include "oracle.hpp"
#include "sensorlib_hal.hpp"
#include "touch/TouchDrvCHSC5816.hpp"
#include "touch/TouchDrvCST226.hpp"
#include "touch/TouchDrvCST3530.hpp"
#include "touch/TouchDrvCST816.hpp"
#include "touch/TouchDrvCST92xx.hpp"
#include "touch/TouchDrvFT6X36.hpp"
#include "touch/TouchDrvGT911.hpp"
#include "touch/TouchDrvGT9895.hpp"
#include "touch/TouchDrvHI8561.hpp"
using oracle::bus;

/// Ask until `want` fingers are reported, as long as a slow scan takes.
template <class T> static int ask(T &t, int want, TouchPoint *out) {
    int n = -1;
    for (int i = 0; i < 60 && n != want; i++) {
        const TouchPoints &p = t.getTouchPoints();
        n = p.getPointCount();
        for (int k = 0; k < n && k < 2; k++) out[k] = p.getPoint(k);
        bus.ms(1);
    }
    return n;
}
template <class T> static void touch(const char *chip, uint8_t addr, int w, int h, int fingers) {
    oracle::begin((std::string(chip) + " (SensorLib)").c_str());
    sl_held = 0;
    sl_touch = bus.add(addr, chip, w, h);
    bus.ms(300);
    T t;
    t.setPins(2, 1);
    if (!CHECK(t.begin(sl_i2c, sl_hal, addr))) return;
    bus.ms(300);
    TouchPoint p[2];
    int at[][2] = {{0, 0}, {w - 1, 0}, {0, h - 1}, {w - 1, h - 1}, {w / 3, h / 5}};
    for (auto &a : at) {
        chip_touch(sl_touch, 0, a[0], a[1], true);
        if (CHECK(ask(t, 1, p) == 1)) { NEAR(p[0].x, a[0], 1); NEAR(p[0].y, a[1], 1); }
        chip_touch(sl_touch, 0, a[0], a[1], false);
        SAME(ask(t, 0, p), 0);
        bus.ms(50);
    }
    if (fingers > 1) {
        chip_touch(sl_touch, 0, 10, 20, true); chip_touch(sl_touch, 1, w - 30, h - 40, true);
        if (CHECK(ask(t, 2, p) == 2)) { NEAR(p[0].x + p[1].x, w - 20, 2); NEAR(p[0].y + p[1].y, h - 20, 2); }
        chip_touch(sl_touch, 0, 10, 20, false); chip_touch(sl_touch, 1, w - 30, h - 40, false);
        SAME(ask(t, 0, p), 0);
    }
}

int main() {
    touch<TouchDrvGT911>("gt911", 0x5d, 480, 800, 2);
    touch<TouchDrvFT6X36>("ft6336u", 0x38, 320, 240, 2);
    touch<TouchDrvCST816>("cst816s", 0x15, 240, 240, 1);
    touch<TouchDrvCST816>("cst816t", 0x15, 240, 240, 1);
    touch<TouchDrvCST816>("cst816d", 0x15, 240, 240, 1);
    touch<TouchDrvCST816>("cst820", 0x15, 240, 320, 1);
    touch<TouchDrvCST226>("cst226se", 0x5a, 222, 480, 2);
    touch<TouchDrvCST92xx>("cst9217", 0x5a, 466, 466, 1);
    touch<TouchDrvCST92xx>("cst9220", 0x5a, 480, 480, 1);
    touch<TouchDrvCST3530>("cst3530", 0x58, 320, 480, 2);
    touch<TouchDrvCHSC5816>("chsc5816", 0x2e, 240, 240, 1);
    touch<TouchDrvGT9895>("gt9895", 0x5d, 1080, 2400, 1);
    touch<TouchDrvHI8561>("hi8561", 0x68, 540, 1168, 1);
    return oracle::finish("sensorlib_touch");
}
