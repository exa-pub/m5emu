// SensorLib's custom bus and platform callbacks on the emulated bus and clock.
#pragma once
#include "oracle.hpp"
#include "platform/SensorCommCustom.hpp"
#include "platform/SensorCommCustomHal.hpp"
/// The chip whose INT line the touch drivers poll as pin 1; pin 2 is its reset (active low).
inline Chip *sl_touch = nullptr;
static bool sl_i2c(uint8_t addr, uint8_t reg, uint8_t *buf, size_t len, bool with_reg, bool write) {
    using oracle::bus;
    if (write) return with_reg ? bus.write_reg(addr, reg, buf, len) : bus.write(addr, buf, len);
    return with_reg ? bus.read_reg(addr, reg, buf, len) : bus.read(addr, buf, len);
}
static uint32_t sl_hal(SensorCommCustomHal::Operation op, void *a, void *b) {
    using oracle::bus;
    switch (op) {
    case SensorCommCustomHal::OP_MILLIS: bus.pass(1000); return (uint32_t)(bus.now / 1000000);
    case SensorCommCustomHal::OP_DELAY: bus.ms((uintptr_t)a); return 0;
    case SensorCommCustomHal::OP_DELAYMICROSECONDS: bus.pass((uintptr_t)a * 1000); return 0;
    case SensorCommCustomHal::OP_DIGITALREAD: return (uintptr_t)a == 1 && sl_touch ? !chip_get(sl_touch, "int_low") : 1;
    case SensorCommCustomHal::OP_DIGITALWRITE: if ((uintptr_t)a == 2 && sl_touch) chip_set(sl_touch, "reset", (uintptr_t)b == 0); return 0;
    default: return 0;
    }
}
