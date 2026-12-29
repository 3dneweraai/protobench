// The thermometer of ../thermometer as an Arduino sketch: how warm it is, in
// numbers and as a bar, on a display of two lines that takes two wires, by
// the LiquidCrystal I2C library.
//
//   A0   NTC to 5 V, with 10 kΩ to ground: the warmer, the higher
//   A4   SDA of the display
//   A5   SCL of the display

#include <LiquidCrystal_I2C.h>

const int WARMTH = A0;

// Its address, and how many characters it has.
LiquidCrystal_I2C lcd(0x27, 16, 2);

// A character of its own: each row is five dots.
byte thermometer[8] = {0x04, 0x0a, 0x0a, 0x0a, 0x0e, 0x1f, 0x1f, 0x0e};

// From what the NTC lets through: 10 kΩ at 25 °C, with a B of 3950 K.
float celsius() {
  int raw = constrain(analogRead(WARMTH), 1, 1022);
  float ohms = 10000.0 * (1023 - raw) / raw;
  return 1 / (1 / 298.15 + log(ohms / 10000) / 3950) - 273.15;
}

void setup() {
  lcd.init();
  lcd.backlight();
  lcd.createChar(0, thermometer);
}

void loop() {
  float warm = celsius();
  lcd.setCursor(0, 0);
  lcd.write(byte(0));
  lcd.print(' ');
  lcd.print(warm, 1);
  // The display has its own table of characters: 0xDF is the degree sign.
  lcd.print("\xDF" "C   ");
  // A bar from 0 to 40 °C. 0xFF is a place all dark.
  int full = constrain(warm * 16 / 40, 0, 16);
  lcd.setCursor(0, 1);
  for (int n = 0; n < 16; n++) lcd.write(n < full ? 0xff : ' ');
  delay(200);
}
