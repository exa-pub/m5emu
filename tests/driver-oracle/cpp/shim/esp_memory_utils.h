#pragma once
#include <stdbool.h>
static inline bool esp_ptr_byte_accessible(const void *p) { return p; }
static inline bool esp_ptr_external_ram(const void *p) { (void)p; return false; }
