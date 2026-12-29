// The melody of ../melody as an Arduino sketch: tone() gives a passive buzzer
// each note.
//
//   9    the buzzer, through 100 Ω: its coil is 16 Ω, too little for a pin
//        by itself

const int BUZZER = 9;
// Hertz, whole ones: tone() takes no others.
const int C4 = 262, D4 = 294, E4 = 330, F4 = 349, G4 = 392;

// The start of the Ode to Joy, and how many beats each note lasts.
const int NOTES[] = {E4, E4, F4, G4, G4, F4, E4, D4, C4, C4, D4, E4, E4, D4, D4};
const int BEATS[] = {1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 1, 2};
const int BEAT = 400;

void setup() {}

void loop() {
  for (int n = 0; n < 15; n++) {
    // It goes on by itself while the program waits. A short rest tells two
    // notes apart.
    tone(BUZZER, NOTES[n], BEATS[n] * BEAT - 50);
    delay(BEATS[n] * BEAT);
  }
  delay(1000);
}
