#pragma once
#include <stdbool.h>
#include <stdint.h>
static inline bool esp_cpu_compare_and_set(volatile uint32_t *a, uint32_t o, uint32_t n) { if (*a != o) return false; *a = n; return true; }
