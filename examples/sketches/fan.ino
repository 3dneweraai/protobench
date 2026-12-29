// The fan of ../fan as an Arduino sketch: it turns on by itself when it is
// warm, and a knob says where it blows, by a servo that the Servo library
// drives.
//
//   A0   potentiometer
//   A1   NTC to 5 V, with 10 kΩ to ground: the warmer, the higher
//   3    motor, through a transistor
//   9    servo

#include <Servo.h>

const int KNOB = A0, WARMTH = A1, MOTOR = 3, SERVO = 9;
// 30 °C and 28 °C at A1: two of them, so it does not turn on and off at the
// edge.
const int WARM = 566, COOL = 545;

Servo vane;

void setup() {
  pinMode(MOTOR, OUTPUT);
  // How long its pulses are at 0° and at 180°, in µs. Without them the library
  // goes from 544 to 2400, and this servo does not turn all the way.
  vane.attach(SERVO, 500, 2500);
}

void loop() {
  vane.write(map(analogRead(KNOB), 0, 1023, 0, 180));
  int warmth = analogRead(WARMTH);
  if (warmth > WARM) digitalWrite(MOTOR, HIGH);
  if (warmth < COOL) digitalWrite(MOTOR, LOW);
  delay(20);
}
