/* A NimBLE observer: scans without end and prints each advertiser the first time it is heard
 * (its address, RSSI and name), and every two seconds the number of reports so far. For the
 * proofs of a chip's BLE scanning on the world's air. */
#include <string.h>
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_log.h"
#include "nvs_flash.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "host/ble_hs.h"

static const char *TAG = "scan";
static volatile int s_reports;
static ble_addr_t s_seen[16];
static int s_nseen;

static void report(const ble_addr_t *addr, int8_t rssi, const uint8_t *data, uint8_t len)
{
    s_reports++;
    for (int i = 0; i < s_nseen; i++) if (ble_addr_cmp(&s_seen[i], addr) == 0) return;
    if (s_nseen < 16) s_seen[s_nseen++] = *addr;
    struct ble_hs_adv_fields f;
    char name[32] = "";
    if (ble_hs_adv_parse_fields(&f, data, len) == 0 && f.name_len > 0) {
        int n = f.name_len < sizeof name - 1 ? f.name_len : sizeof name - 1;
        memcpy(name, f.name, n);
        name[n] = 0;
    }
    ESP_LOGI(TAG, "heard %02x:%02x:%02x:%02x:%02x:%02x rssi %d name '%s'", addr->val[5], addr->val[4], addr->val[3], addr->val[2], addr->val[1], addr->val[0], rssi, name);
}

static int on_gap(struct ble_gap_event *event, void *arg)
{
    if (event->type == BLE_GAP_EVENT_DISC) report(&event->disc.addr, event->disc.rssi, event->disc.data, event->disc.length_data);
#if MYNEWT_VAL(BLE_EXT_ADV)
    else if (event->type == BLE_GAP_EVENT_EXT_DISC) report(&event->ext_disc.addr, event->ext_disc.rssi, event->ext_disc.data, event->ext_disc.length_data);
#endif
    return 0;
}

static void on_sync(void)
{
    struct ble_gap_disc_params p = { .itvl = 160, .window = 80, .passive = 1, .filter_duplicates = 0 };
    int rc = ble_gap_disc(BLE_OWN_ADDR_PUBLIC, BLE_HS_FOREVER, &p, on_gap, NULL);
    ESP_LOGI(TAG, "scan start rc=%d", rc);
}

static void host_task(void *param) { nimble_port_run(); nimble_port_freertos_deinit(); }

void app_main(void)
{
    ESP_ERROR_CHECK(nvs_flash_init());
    ESP_ERROR_CHECK(nimble_port_init());
    ble_hs_cfg.sync_cb = on_sync;
    nimble_port_freertos_init(host_task);
    for (;;) {
        vTaskDelay(pdMS_TO_TICKS(2000));
        ESP_LOGI(TAG, "%d reports from %d advertisers", s_reports, s_nseen);
    }
}
