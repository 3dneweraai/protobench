// A strip of eight WS2812B: every bit is a pulse of a third of a microsecond
// or of two, timed by counting the cycles of each instruction.
#include <Adafruit_NeoPixel.h>

Adafruit_NeoPixel strip(8, 6, NEO_GRB + NEO_KHZ800);
uint16_t hue = 0;

void setup() { strip.begin(); }

void loop() {
  for (int n = 0; n < 8; n++) {
    strip.setPixelColor(n, strip.ColorHSV(hue + n * 8192, 255, 80));
  }
  strip.show();
  hue += 700;
  delay(15);
}
