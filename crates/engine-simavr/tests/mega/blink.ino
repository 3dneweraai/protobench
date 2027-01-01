// The light of the board, and a pin on each port the Uno has not.
const byte pins[] = {LED_BUILTIN, 22, 30, 42, 49, 54, 62, 14};

void setup() {
  for (byte pin : pins) pinMode(pin, OUTPUT);
}

void loop() {
  static bool on;
  on = !on;
  for (byte pin : pins) {
    digitalWrite(pin, on);
    delay(7);
  }
}
