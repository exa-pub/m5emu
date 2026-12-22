#pragma once
#include "freertos/FreeRTOS.h"
typedef void *SemaphoreHandle_t;
#define xSemaphoreCreateMutex() ((SemaphoreHandle_t)1)
#define xSemaphoreTake(s, t) pdTRUE
#define xSemaphoreGive(s) pdTRUE
#define vSemaphoreDelete(s) ((void)(s))
