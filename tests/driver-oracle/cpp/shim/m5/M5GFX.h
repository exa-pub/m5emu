// What M5Unified's chip classes take from M5GFX: its delay.
#pragma once
#include "freertos/FreeRTOS.h"
namespace m5gfx { static inline void delay(unsigned long ms) { oracle_delay_us(ms * 1000); } static inline unsigned long millis() { return oracle_time_us() / 1000; } }
namespace lgfx = m5gfx;
