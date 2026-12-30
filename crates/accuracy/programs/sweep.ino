// The Sweep example of the Servo library, in larger steps.
//
// The library starts the count at zero without setting what it is compared
// with, which is zero too, and the chip minds no match right after a write to
// the count (15.7.2): the first pulse waits for a whole turn of the timer. In
// simavr 1.6 it does not, so here there is something to wait for.
#include <Servo.h>

Servo servo;

void setup() {
  OCR1A = 16;
  servo.attach(9);
}

void loop() {
  for (int angle = 0; angle <= 180; angle += 15) {
    servo.write(angle);
    delay(40);
  }
  for (int angle = 180; angle >= 0; angle -= 15) {
    servo.write(angle);
    delay(40);
  }
}
