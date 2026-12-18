/* WiFi and BLE together: a station that downloads from the network while NimBLE scans.
 * Prints each download's size and time, and the number of advertising reports seen. */
#include <string.h>
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "freertos/event_groups.h"
#include "esp_log.h"
#include "esp_wifi.h"
#include "esp_event.h"
#include "esp_timer.h"
#include "nvs_flash.h"
#include "lwip/sockets.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "host/ble_hs.h"

static const char *TAG = "coex";
static EventGroupHandle_t s_ev;
static volatile int s_reports;

static void on_wifi(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_START) esp_wifi_connect();
    else if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) { ESP_LOGI(TAG, "disconnected"); esp_wifi_connect(); }
    else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) { ESP_LOGI(TAG, "got ip"); xEventGroupSetBits(s_ev, 1); }
}

static int on_gap(struct ble_gap_event *event, void *arg)
{
    if (event->type == BLE_GAP_EVENT_DISC) s_reports++;
    return 0;
}

static void scan(void)
{
    struct ble_gap_disc_params p = { .itvl = 160, .window = 80, .passive = 1, .filter_duplicates = 0 };
    int rc = ble_gap_disc(BLE_OWN_ADDR_PUBLIC, BLE_HS_FOREVER, &p, on_gap, NULL);
    ESP_LOGI(TAG, "scan start rc=%d", rc);
}

static void on_sync(void) { ESP_LOGI(TAG, "ble synced"); xEventGroupSetBits(s_ev, 2); }
static void host_task(void *param) { nimble_port_run(); nimble_port_freertos_deinit(); }

static int download(int bytes)
{
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(80) };
    inet_aton("10.0.2.103", &a.sin_addr);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct timeval tv = { .tv_sec = 5 };
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
    if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) { close(s); return -1; }
    char req[64], buf[1460];
    int n = snprintf(req, sizeof req, "GET /%d HTTP/1.0\r\n\r\n", bytes);
    send(s, req, n, 0);
    int got = 0, r;
    while ((r = recv(s, buf, sizeof buf, 0)) > 0) got += r;
    close(s);
    return got;
}

void app_main(void)
{
    ESP_ERROR_CHECK(nvs_flash_init());
    s_ev = xEventGroupCreate();
    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    esp_netif_create_default_wifi_sta();
    wifi_init_config_t cfg = WIFI_INIT_CONFIG_DEFAULT();
    ESP_ERROR_CHECK(esp_wifi_init(&cfg));
    esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_wifi, NULL);
    esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_wifi, NULL);
    wifi_config_t wc = { .sta = { .ssid = "M5EMU", .password = "m5emu-wifi" } };
    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
    ESP_ERROR_CHECK(esp_wifi_set_config(WIFI_IF_STA, &wc));
    ESP_ERROR_CHECK(esp_wifi_start());
    xEventGroupWaitBits(s_ev, 1, pdFALSE, pdTRUE, portMAX_DELAY);

    int64_t t = esp_timer_get_time();
    int got = download(100000);
    ESP_LOGI(TAG, "wifi alone: %d bytes in %d ms", got, (int)((esp_timer_get_time() - t) / 1000));

    ESP_ERROR_CHECK(nimble_port_init());
    ble_hs_cfg.sync_cb = on_sync;
    nimble_port_freertos_init(host_task);
    xEventGroupWaitBits(s_ev, 2, pdFALSE, pdTRUE, portMAX_DELAY);
    scan();
    for (int i = 0; i < 5; i++) {
        vTaskDelay(pdMS_TO_TICKS(500));
        t = esp_timer_get_time();
        got = download(100000);
        ESP_LOGI(TAG, "with scan: %d bytes in %d ms, %d advertising reports", got, (int)((esp_timer_get_time() - t) / 1000), s_reports);
    }
    ESP_LOGI(TAG, "done");
}
