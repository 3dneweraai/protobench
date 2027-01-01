// Reads the eight inputs the Uno has not, against the supply and against the
// two voltages of the chip, and says what it read.
void setup() {
  Serial.begin(115200);
}

void loop() {
  const byte references[] = {DEFAULT, INTERNAL1V1, INTERNAL2V56};
  for (byte reference : references) {
    analogReference(reference);
    for (byte pin = A8; pin <= A15; pin++) {
      Serial.print(analogRead(pin) >> 1);
      Serial.print(pin == A15 ? '\n' : ' ');
    }
  }
}
