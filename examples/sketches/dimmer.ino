// The dimmer of ../dimmer as an Arduino sketch: analogWrite() makes a light as
// bright as a knob says, and a button makes it breathe by itself, with
// millis() for a clock and no delay().
//
//   A0   potentiometer
//   2    button, to ground
//   9    LED

const int KNOB = A0, BUTTON = 2, LED = 9;

bool breathing = false;
int level = 0, way = 1;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(LED, OUTPUT);
}

void loop() {
  static unsigned long before = 0;
  static int was = HIGH;
  // Every 4 ms: two seconds each breath.
  if (millis() - before < 4) return;
  before += 4;

  static unsigned long pressed = 0;
  int is = digitalRead(BUTTON);
  // A button bounces: after a press, the next 50 ms are not another.
  if (was == HIGH && is == LOW && millis() - pressed > 50) {
    breathing = !breathing;
    pressed = millis();
  }
  was = is;

  if (breathing) {
    level += way;
    if (level <= 0 || level >= 255) way = -way;
  } else {
    level = analogRead(KNOB) / 4;
    way = level >= 255 ? -1 : 1;
  }
  analogWrite(LED, constrain(level, 0, 255));
}
