// The parking sensor of ../parking as an Arduino sketch: NewPing measures how
// far the wall is, a digit shows it in tens of centimeters, and a light and a
// buzzer say when it is close.
//
//   2, 3      distance sensor: trigger, echo
//   4         buzzer
//   5 to 11   segments C D E G F A B of the digit
//   12, 13    red and green of the RGB LED

#include <NewPing.h>

const int TRIGGER = 2, ECHO = 3, BUZZER = 4, RED = 12, GREEN = 13;
// Where each segment is, from A to G.
const int SEGMENTS[] = {10, 11, 5, 6, 7, 9, 8};
// Which of them each digit lights, A in the lowest bit.
const byte DIGITS[] = {0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f};
const byte DASH = 0x40;

// It waits for no echo from farther than 200 cm.
NewPing sonar(TRIGGER, ECHO, 200);

void show(byte lit) {
  for (int n = 0; n < 7; n++) digitalWrite(SEGMENTS[n], bitRead(lit, n));
}

void setup() {
  for (int pin : SEGMENTS) pinMode(pin, OUTPUT);
  pinMode(BUZZER, OUTPUT);
  pinMode(RED, OUTPUT);
  pinMode(GREEN, OUTPUT);
}

void loop() {
  static unsigned int turn = 0;
  unsigned int cm = sonar.ping_cm();
  // Nothing in front reads as 0: that is far.
  if (cm == 0) cm = 999;
  show(cm < 100 ? DIGITS[cm / 10] : DASH);
  // Both at once are yellow.
  digitalWrite(RED, cm < 50);
  digitalWrite(GREEN, cm >= 20);
  // One beep every so many turns, and no pause at all when it is close.
  int every = cm < 10 ? 1 : cm < 20 ? 2 : cm < 50 ? 5 : 0;
  digitalWrite(BUZZER, every && turn++ % every == 0);
  delay(60);
}
