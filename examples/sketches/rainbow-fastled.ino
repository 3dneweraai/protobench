// The rainbow of ../rainbow as an Arduino sketch: eight lights of any color
// on one wire, by the FastLED library.
//
//   6    DIN of the strip, through 470 Ω

#include <FastLED.h>

const int LIGHTS = 8, DATA = 6;

CRGB lights[LIGHTS];

void setup() {
  FastLED.addLeds<WS2812B, DATA, GRB>(lights, LIGHTS);
  // Of 255: all of them white at their brightest take half an ampere.
  FastLED.setBrightness(60);
}

void loop() {
  // Where in the circle of colors the first light is, of 256.
  static uint8_t first = 0;
  fill_rainbow(lights, LIGHTS, first++, 256 / LIGHTS);
  FastLED.show();
  delay(30);
}
