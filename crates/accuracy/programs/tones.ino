// A tune on pin 8, by tone, with a rest between the notes.
const int NOTES[] = {262, 440, 1000, 2093, 4186};

void setup() {}

void loop() {
  for (int note : NOTES) {
    tone(8, note, 60);
    delay(80);
  }
}
