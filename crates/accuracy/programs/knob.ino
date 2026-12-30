// A bar of lights that follows a knob on A0.
void setup() {
  for (int pin = 2; pin <= 9; pin++) pinMode(pin, OUTPUT);
}

void loop() {
  int lit = map(analogRead(A0), 0, 1023, 0, 8);
  for (int n = 0; n < 8; n++) digitalWrite(2 + n, n < lit);
}
