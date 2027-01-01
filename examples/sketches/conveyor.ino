// A conveyor belt with the AccelStepper library: each press of the button
// takes what is on it 12 cm on, slowly at first and slowly at the end.

#include <AccelStepper.h>

const int BUTTON = 2;
const int ENABLE = 5;
// 200 steps make a turn, and three turns take 12 cm of belt.
const long STEPS = 600;

// STEP of the A4988 is on pin 3, and DIR on 4.
AccelStepper motor(AccelStepper::DRIVER, 3, 4);

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  // The driver holds the motor while ENABLE is low.
  motor.setEnablePin(ENABLE);
  motor.setPinsInverted(false, false, true);
  motor.disableOutputs();
  motor.setMaxSpeed(1000);
  motor.setAcceleration(3000);
}

void loop() {
  if (digitalRead(BUTTON) == HIGH) return;
  motor.enableOutputs();
  delay(2);
  motor.move(STEPS);
  motor.runToPosition();
  // It stays where it is by itself, and motor and driver stay cool.
  delay(50);
  motor.disableOutputs();
  while (digitalRead(BUTTON) == LOW) {}
  delay(20);
}
