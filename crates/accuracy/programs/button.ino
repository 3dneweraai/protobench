// A button on pin 2, to ground, that turns the light of pin 13 on and off.
// It waits for the contacts to stop bouncing.
int shown = HIGH, last = HIGH;
unsigned long since = 0;
bool light = false;

void setup() {
  pinMode(2, INPUT_PULLUP);
  pinMode(13, OUTPUT);
}

void loop() {
  int now = digitalRead(2);
  if (now != last) since = millis();
  last = now;
  if (millis() - since > 20 && now != shown) {
    shown = now;
    if (shown == LOW) digitalWrite(13, light = !light);
  }
}
