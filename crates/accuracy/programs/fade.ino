// The Fade example of the Arduino IDE: a light that breathes, by analogWrite.
// Pin 2 turns over at each step, so whoever looks knows which one it is at.
int brightness = 0, amount = 5;
bool step = false;

void setup() {
  pinMode(2, OUTPUT);
  pinMode(9, OUTPUT);
}

void loop() {
  analogWrite(9, brightness);
  digitalWrite(2, step = !step);
  brightness += amount;
  if (brightness <= 0 || brightness >= 255) amount = -amount;
  delay(30);
}
