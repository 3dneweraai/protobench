// The blink everyone starts with, as the Arduino IDE has it: it waits in
// delay(), which looks at the clock again and again.
//
// arduino-cli compile --fqbn arduino:avr:uno

void setup() { pinMode(LED_BUILTIN, OUTPUT); }

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  delay(500);
}
