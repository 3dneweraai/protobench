// The volume knob of ../volume as an Arduino sketch: the Encoder library
// follows the knob, each click takes the level one up or one down, from 0 to
// 4, and pressing it takes it to nothing.
//
//   2    CLK of the encoder
//   3    DT
//   4    SW, its button, to ground: read with the pin's own pull-up
//   8 to 11   LEDs

#include <Encoder.h>

const int CLK = 2, DT = 3, SW = 4, FIRST_LED = 8;

// It counts four for each click. In this order, clockwise is up.
Encoder knob(DT, CLK);

void setup() {
  Serial.begin(9600);
  pinMode(SW, INPUT_PULLUP);
  for (int n = 0; n < 4; n++) pinMode(FIRST_LED + n, OUTPUT);
}

void loop() {
  static int level = 0, shown = -1;
  static long before = 0;
  long clicks = knob.read() / 4;
  // No further than its ends, however far the knob goes.
  level = constrain(level + clicks - before, 0, 4);
  before = clicks;
  if (digitalRead(SW) == LOW) level = 0;
  if (level != shown) {
    shown = level;
    for (int n = 0; n < 4; n++) digitalWrite(FIRST_LED + n, n < level);
    Serial.println(level);
  }
}
