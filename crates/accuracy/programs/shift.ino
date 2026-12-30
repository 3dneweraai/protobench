// A counter on a 74HC595: the bits by hand, on pins 11 to 13.
byte count = 0;

void setup() {
  for (int pin = 11; pin <= 13; pin++) pinMode(pin, OUTPUT);
}

void loop() {
  digitalWrite(12, LOW);
  shiftOut(11, 13, MSBFIRST, count++);
  digitalWrite(12, HIGH);
  delayMicroseconds(300);
}
