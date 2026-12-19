/* A station that uploads to the world's sink (10.0.2.101) without end and prints, every half
 * second, the bytes sent in it and the access point's RSSI (esp_wifi_sta_get_ap_info). For the
 * proofs of a station's rate control: walked away from the access point while it uploads, it
 * should keep going at a lower rate, as on the hardware. */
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

static const char *TAG = "upload";
static EventGroupHandle_t s_ev;
static volatile int s_sent;

static void on_wifi(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_START) esp_wifi_connect();
    else if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) {
        ESP_LOGI(TAG, "disconnected, reason %d", ((wifi_event_sta_disconnected_t *)data)->reason);
        xEventGroupClearBits(s_ev, 1);
        esp_wifi_connect();
    }
    else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
        /* the PHY mode the station associated in, and whether the access point offers 802.11ax */
        static const char *const modes[] = { "LR", "11b", "11g", "11a", "HT20", "HT40", "HE20", "VHT20" };
        wifi_phy_mode_t mode = WIFI_PHY_MODE_11B;
        wifi_ap_record_t ap = { 0 };
        esp_wifi_sta_get_negotiated_phymode(&mode);
        esp_wifi_sta_get_ap_info(&ap);
        ESP_LOGI(TAG, "got ip; phy mode %s, channel %d, access point 11ax %d", (unsigned)mode < 8 ? modes[mode] : "?", ap.primary, ap.phy_11ax);
        xEventGroupSetBits(s_ev, 1);
    }
}

static void report(void *arg)
{
    for (int64_t t0 = esp_timer_get_time();;) {
        vTaskDelay(pdMS_TO_TICKS(500));
        int n = s_sent; s_sent = 0;
        wifi_ap_record_t ap;
        int rssi = esp_wifi_sta_get_ap_info(&ap) == ESP_OK ? ap.rssi : 0;
        ESP_LOGI(TAG, "t=%d ms: %d bytes, %d kbit/s, rssi %d", (int)((esp_timer_get_time() - t0) / 1000), n, n * 16 / 1000, rssi);
    }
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
    xTaskCreate(report, "report", 3072, NULL, 5, NULL);
    static char buf[1460];
    for (;;) {
        xEventGroupWaitBits(s_ev, 1, pdFALSE, pdTRUE, portMAX_DELAY);
        struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(5001) };
        inet_aton("10.0.2.101", &a.sin_addr);
        int s = socket(AF_INET, SOCK_STREAM, 0);
        if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) { close(s); vTaskDelay(pdMS_TO_TICKS(500)); continue; }
        ESP_LOGI(TAG, "connected to the sink");
        int r;
        while ((r = send(s, buf, sizeof buf, 0)) > 0) s_sent += r;
        ESP_LOGI(TAG, "send failed (%d), errno %d", r, errno);
        close(s);
    }
}
