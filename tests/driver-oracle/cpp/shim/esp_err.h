#pragma once
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <assert.h>
#include <stddef.h>
#include "esp_idf_version.h"
#define BIT(n) (1u << (n))
#define BIT64(n) (1ull << (n))
// newlib's <sys/cdefs.h> has it
#define __containerof(p, type, member) ((type *)((char *)(p) - offsetof(type, member)))
typedef int esp_err_t;
#define ESP_OK 0
#define ESP_FAIL -1
#define ESP_ERR_NO_MEM 0x101
#define ESP_ERR_INVALID_ARG 0x102
#define ESP_ERR_INVALID_STATE 0x103
#define ESP_ERR_INVALID_SIZE 0x104
#define ESP_ERR_NOT_FOUND 0x105
#define ESP_ERR_NOT_SUPPORTED 0x106
#define ESP_ERR_TIMEOUT 0x107
#define ESP_ERR_INVALID_RESPONSE 0x108
#define ESP_ERR_INVALID_CRC 0x109
#define ESP_ERR_INVALID_VERSION 0x10a
static inline const char *esp_err_to_name(esp_err_t e) { return e ? "error" : "ESP_OK"; }
#define ESP_ERROR_CHECK(x) do { if ((x) != ESP_OK) printf("FAIL ESP_ERROR_CHECK %s:%d\n", __FILE__, __LINE__); } while (0)
