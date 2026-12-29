// The plotter of ../plotter as an Arduino sketch: a display of 128 by 64 dots
// draws what a knob does, by the Adafruit SSD1306 and GFX libraries.
//
//   A0   potentiometer
//   A4   SDA of the display
//   A5   SCL of the display

#include <Wire.h>
#include <Adafruit_GFX.h>
#include <Adafruit_SSD1306.h>

const int KNOB = A0, WIDTH = 128, HEIGHT = 64;
// The lines above are for the number: the plot has the rest.
const int TOP = 16;

// The picture takes 1024 of the 2048 bytes of memory of the chip.
Adafruit_SSD1306 display(WIDTH, HEIGHT, &Wire, -1);
byte heights[WIDTH];

void setup() {
  Serial.begin(9600);
  // 3.3 V made from the 5 by the display itself, at address 0x3C.
  if (!display.begin(SSD1306_SWITCHCAPVCC, 0x3C)) {
    Serial.println(F("No memory for the display"));
    while (true) {}
  }
  display.setTextColor(SSD1306_WHITE);
}

void loop() {
  int knob = analogRead(KNOB);
  memmove(heights, heights + 1, WIDTH - 1);
  heights[WIDTH - 1] = map(knob, 0, 1023, 0, HEIGHT - TOP - 1);

  display.clearDisplay();
  display.setCursor(0, 0);
  display.print(F("Knob: "));
  display.print(knob);
  for (int x = 0; x < WIDTH; x++) display.drawPixel(x, HEIGHT - 1 - heights[x], SSD1306_WHITE);
  display.display();
}
