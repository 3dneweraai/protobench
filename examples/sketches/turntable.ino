// A turntable with the Stepper library: each press of the button takes it a
// quarter of a turn on.

#include <Stepper.h>

const int BUTTON = 2;
// Steps of a whole turn, counted at what comes out of its gears.
const long TURN = 2038;

// IN1 to IN4 are on pins 8 to 11, and the library wants the two in the middle
// swapped: with 8, 9, 10, 11 the motor hums and stays where it is.
Stepper motor(TURN, 8, 10, 9, 11);

long at = 0;
long quarters = 0;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  motor.setSpeed(10);
}

void loop() {
  if (digitalRead(BUTTON) == HIGH) return;
  quarters++;
  long to = quarters * TURN / 4;
  // It waits here until the motor is there.
  motor.step(to - at);
  at = to;
  while (digitalRead(BUTTON) == LOW) {}
  delay(20);
}
