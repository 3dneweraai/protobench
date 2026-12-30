// A crossing that never waits: every light has a time of its own, by millis,
// and a fourth one blinks at a pace no other has.
enum State { GREEN, YELLOW, RED } state = GREEN;
const int PINS[] = {4, 5, 6};
const unsigned long LASTS[] = {300, 70, 230};
unsigned long since = 0, blinked = 0;
bool lit = false;

void show() {
  for (int n = 0; n < 3; n++) digitalWrite(PINS[n], n == state);
}

void setup() {
  for (int pin : PINS) pinMode(pin, OUTPUT);
  pinMode(7, OUTPUT);
  show();
}

void loop() {
  unsigned long now = millis();
  if (now - since >= LASTS[state]) {
    since = now;
    state = State((state + 1) % 3);
    show();
  }
  if (now - blinked >= 37) {
    blinked = now;
    digitalWrite(7, lit = !lit);
  }
}
