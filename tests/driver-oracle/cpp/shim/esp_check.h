#pragma once
#include "esp_err.h"
#include "esp_log.h"
#define ESP_RETURN_ON_ERROR(x, tag, fmt, ...) do { esp_err_t e_ = (x); if (e_ != ESP_OK) { ESP_LOGE(tag, fmt, ##__VA_ARGS__); return e_; } } while (0)
#define ESP_RETURN_ON_FALSE(a, err, tag, fmt, ...) do { if (!(a)) { ESP_LOGE(tag, fmt, ##__VA_ARGS__); return err; } } while (0)
#define ESP_GOTO_ON_ERROR(x, label, tag, fmt, ...) do { esp_err_t e_ = (x); if (e_ != ESP_OK) { ESP_LOGE(tag, fmt, ##__VA_ARGS__); ret = e_; goto label; } } while (0)
#define ESP_GOTO_ON_FALSE(a, err, label, tag, fmt, ...) do { if (!(a)) { ESP_LOGE(tag, fmt, ##__VA_ARGS__); ret = err; goto label; } } while (0)
