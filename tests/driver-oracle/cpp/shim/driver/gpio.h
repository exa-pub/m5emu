#pragma once
#include "esp_err.h"
typedef int gpio_num_t;
#define GPIO_NUM_NC (-1)
typedef enum { GPIO_MODE_INPUT, GPIO_MODE_OUTPUT, GPIO_MODE_OUTPUT_OD } gpio_mode_t;
typedef enum { GPIO_INTR_DISABLE, GPIO_INTR_POSEDGE, GPIO_INTR_NEGEDGE } gpio_int_type_t;
typedef enum { GPIO_PULLUP_DISABLE, GPIO_PULLUP_ENABLE } gpio_pullup_t;
typedef enum { GPIO_PULLDOWN_DISABLE, GPIO_PULLDOWN_ENABLE } gpio_pulldown_t;
typedef void (*gpio_isr_t)(void *);
typedef struct { uint64_t pin_bit_mask; gpio_mode_t mode; gpio_pullup_t pull_up_en; gpio_pulldown_t pull_down_en; gpio_int_type_t intr_type; } gpio_config_t;
#ifdef __cplusplus
extern "C" {
#endif
/// The program's: pins a driver sets and reads.
esp_err_t gpio_set_level(gpio_num_t pin, uint32_t level);
int gpio_get_level(gpio_num_t pin);
static inline esp_err_t gpio_config(const gpio_config_t *c) { (void)c; return ESP_OK; }
static inline esp_err_t gpio_reset_pin(gpio_num_t p) { (void)p; return ESP_OK; }
static inline esp_err_t gpio_set_direction(gpio_num_t p, gpio_mode_t m) { (void)p; (void)m; return ESP_OK; }
static inline esp_err_t gpio_install_isr_service(int f) { (void)f; return ESP_OK; }
static inline esp_err_t gpio_isr_handler_add(gpio_num_t p, gpio_isr_t h, void *a) { (void)p; (void)h; (void)a; return ESP_OK; }
static inline esp_err_t gpio_isr_handler_remove(gpio_num_t p) { (void)p; return ESP_OK; }
static inline esp_err_t gpio_intr_disable(gpio_num_t p) { (void)p; return ESP_OK; }
static inline esp_err_t gpio_intr_enable(gpio_num_t p) { (void)p; return ESP_OK; }
static inline esp_err_t gpio_set_intr_type(gpio_num_t p, gpio_int_type_t t) { (void)p; (void)t; return ESP_OK; }
static inline esp_err_t gpio_pullup_en(gpio_num_t p) { (void)p; return ESP_OK; }
#ifdef __cplusplus
}
#endif
