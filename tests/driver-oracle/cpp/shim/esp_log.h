// Errors and warnings of the drivers go to the output, the rest nowhere.
#pragma once
#include <stdio.h>
#define ESP_LOGE(tag, fmt, ...) printf("  E %s: " fmt "\n", tag, ##__VA_ARGS__)
#define ESP_LOGW(tag, fmt, ...) printf("  W %s: " fmt "\n", tag, ##__VA_ARGS__)
#define ESP_LOGI(tag, fmt, ...) ((void)(tag))
#define ESP_LOGD(tag, fmt, ...) ((void)(tag))
#define ESP_LOGV(tag, fmt, ...) ((void)(tag))
#define ESP_EARLY_LOGE ESP_LOGE
#define ESP_LOG_BUFFER_HEX_LEVEL(...) ((void)0)
