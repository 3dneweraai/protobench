// Sleeps twice, and starts anew after each: first for half a second, with the
// light of pin 3 kept on, and then until the button from pin 1 to ground is
// pressed. What it counts is kept meanwhile; all else is lost.
#include <esp_sleep.h>

const gpio_num_t LIGHT = GPIO_NUM_3;
const gpio_num_t BUTTON = GPIO_NUM_1;

RTC_DATA_ATTR int starts = 0;
int forgotten = 0;

void setup() {
  Serial.begin(115200);
  gpio_hold_dis(LIGHT);
  pinMode(LIGHT, OUTPUT);
  starts++;
  forgotten++;
  Serial.printf("start %d %d, woken by %d\n", starts, forgotten, (int)esp_sleep_get_wakeup_cause());
  delay(20);
  if (starts == 1) {
    digitalWrite(LIGHT, HIGH);
    gpio_hold_en(LIGHT);
    esp_sleep_enable_timer_wakeup(500000);
  } else if (starts == 2) {
    esp_sleep_enable_gpio_wakeup_on_hp_periph_powerdown(1ULL << BUTTON, ESP_GPIO_WAKEUP_GPIO_LOW);
  } else {
    Serial.printf("pins %d\n", (int)esp_sleep_get_gpio_wakeup_status());
    return;
  }
  Serial.println("good night");
  Serial.flush();
  esp_deep_sleep_start();
  Serial.println("never");
}

void loop() {
  delay(1000);
}
