// The few ESP-IDF declarations the reference drivers need, backed by the emulated clock.
#pragma once
#include <stdbool.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
void oracle_delay_us(uint32_t us);
uint64_t oracle_time_us(void);
typedef uint32_t TickType_t;
typedef int BaseType_t;
typedef unsigned UBaseType_t;
typedef void *TaskHandle_t;
typedef struct { int owner; } portMUX_TYPE;
#define portMUX_INITIALIZER_UNLOCKED {0}
#define portMUX_FREE_VAL 0
#define spinlock_initialize(m) ((void)(m))
#define portENTER_CRITICAL(m) ((void)(m))
#define portEXIT_CRITICAL(m) ((void)(m))
#define portTICK_PERIOD_MS 1
#define portMAX_DELAY 0xffffffffu
#define configTICK_RATE_HZ 1000
#define pdMS_TO_TICKS(ms) (ms)
#define pdTRUE 1
#define pdFALSE 0
#define pdPASS 1
static inline void vTaskDelay(TickType_t t) { oracle_delay_us(t * 1000); }
static inline TickType_t xTaskGetTickCount(void) { return (TickType_t)(oracle_time_us() / 1000); }
#ifdef __cplusplus
}
#endif
