// The running light of ../chaser as an Arduino sketch: eight LEDs out of
// three pins, by the SPI library and a 74HC595, a shift register.
//
//   11   DS: the bits, one after the other (MOSI)
//   13   SHCP: a tick for each bit (SCK)
//   10   STCP: shows the eight of them at once

#include <SPI.h>

const int SHOW = 10;

void show(byte lights) {
  SPI.transfer(lights);
  digitalWrite(SHOW, HIGH);
  digitalWrite(SHOW, LOW);
}

void setup() {
  pinMode(SHOW, OUTPUT);
  SPI.begin();
}

void loop() {
  // From end to end and back.
  for (int at = 0; at < 14; at++) {
    show(1 << (at < 8 ? at : 14 - at));
    delay(80);
  }
}
