// A second serial port, made by hand on pin 3 with every bit timed by
// counting cycles.
#include <SoftwareSerial.h>

SoftwareSerial second(2, 3);
int count = 0;

void setup() { second.begin(19200); }

void loop() {
  second.print("line ");
  second.println(count++);
  delay(5);
}
