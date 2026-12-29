// The display of ../plotter as an Arduino sketch: how far a knob is turned,
// as a number and a bar, by the U8g2 library.
//
//   A0   potentiometer
//   A4   SDA of the display
//   A5   SCL of the display

#include <U8g2lib.h>
#include <Wire.h>

const int KNOB = A0;

// The "1" keeps an eighth of the picture in memory, 128 bytes, and draws it
// eight times over. "F" in its place keeps it whole, in 1024 of the 2048.
U8G2_SSD1306_128X64_NONAME_1_HW_I2C display(U8G2_R0, U8X8_PIN_NONE);

void setup() {
  display.begin();
}

void loop() {
  int percent = map(analogRead(KNOB), 0, 1023, 0, 100);
  display.firstPage();
  do {
    display.setFont(u8g2_font_ncenB14_tr);
    display.setCursor(0, 20);
    display.print(percent);
    display.print(" %");
    display.drawFrame(0, 40, 104, 16);
    display.drawBox(2, 42, percent, 12);
  } while (display.nextPage());
}
