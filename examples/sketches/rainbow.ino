// The rainbow of ../rainbow as an Arduino sketch: eight lights of any color
// on one wire, by the Adafruit NeoPixel library.
//
//   6    DIN of the strip, through 470 Ω

#include <Adafruit_NeoPixel.h>

const int LIGHTS = 8, DATA = 6;

Adafruit_NeoPixel strip(LIGHTS, DATA, NEO_GRB + NEO_KHZ800);

void setup() {
  strip.begin();
  // Of 255: all of them white at their brightest take half an ampere.
  strip.setBrightness(60);
}

void loop() {
  // Where in the circle of colors the first light is, of 65536.
  static uint16_t first = 0;
  for (int n = 0; n < LIGHTS; n++) {
    uint16_t hue = first + n * (65536L / LIGHTS);
    strip.setPixelColor(n, strip.ColorHSV(hue));
  }
  strip.show();
  first += 256;
  delay(30);
}
