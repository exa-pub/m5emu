// SensorLib's custom bus and platform callbacks on the emulated bus and clock.
#pragma once
#include "oracle.hpp"
#include "platform/SensorCommCustom.hpp"
#include "platform/SensorCommCustomHal.hpp"
/// The chip whose INT line the touch drivers poll as pin 1; pin 2 is its reset (active low).
inline Chip *sl_touch = nullptr;
inline uint8_t sl_held = 0;
static void sl_release() { if (Chip *c = sl_held ? oracle::bus.at(sl_held) : nullptr) chip_stop(c); sl_held = 0; }
static bool sl_i2c(uint8_t addr, uint8_t reg, uint8_t *buf, size_t len, bool with_reg, bool write) {
    using oracle::bus;
    // the library's writeThenRead arrives as two calls: the stop waits for what comes next, so that
    // a read of the same chip follows with a repeated start as on its own buses
    if (sl_held && (write || with_reg || sl_held != addr)) sl_release();
    if (write) { if (with_reg) return bus.write_reg(addr, reg, buf, len); bool ok = bus.write(addr, buf, len, true); if (ok) sl_held = addr; return ok; }
    sl_held = 0;
    return with_reg ? bus.read_reg(addr, reg, buf, len) : bus.read(addr, buf, len);
}
static uint32_t sl_hal(SensorCommCustomHal::Operation op, void *a, void *b) {
    using oracle::bus;
    sl_release();
    switch (op) {
    case SensorCommCustomHal::OP_MILLIS: bus.pass(1000); return (uint32_t)(bus.now / 1000000);
    case SensorCommCustomHal::OP_DELAY: bus.ms((uintptr_t)a); return 0;
    case SensorCommCustomHal::OP_DELAYMICROSECONDS: bus.pass((uintptr_t)a * 1000); return 0;
    case SensorCommCustomHal::OP_DIGITALREAD: return (uintptr_t)a == 1 && sl_touch ? !chip_get(sl_touch, "int_low") : 1;
    case SensorCommCustomHal::OP_DIGITALWRITE: if ((uintptr_t)a == 2 && sl_touch) chip_set(sl_touch, "reset", (uintptr_t)b == 0); return 0;
    default: return 0;
    }
}
