// The safe of ../safe as an Arduino sketch: the Keypad library scans the
// keys, and 1 2 3 4 turns the green light on, anything else the red one. The
// star starts over.
//
//   9 8 7 6   rows of the keypad, from the top
//   5 4 3 2   its columns, from the left
//   12        green LED: it opened
//   11        red LED: wrong

#include <Keypad.h>

const int GREEN = 12, RED = 11;

char keys[4][4] = {
  {'1', '2', '3', 'A'},
  {'4', '5', '6', 'B'},
  {'7', '8', '9', 'C'},
  {'*', '0', '#', 'D'},
};
byte rows[4] = {9, 8, 7, 6};
byte columns[4] = {5, 4, 3, 2};
Keypad keypad(makeKeymap(keys), rows, columns, 4, 4);

String typed;

void setup() {
  Serial.begin(9600);
  pinMode(GREEN, OUTPUT);
  pinMode(RED, OUTPUT);
}

void loop() {
  // Once for each press, however long it is held.
  char key = keypad.getKey();
  if (!key) return;
  Serial.print(key);
  if (key == '*' || typed.length() == 4) {
    typed = "";
    digitalWrite(GREEN, LOW);
    digitalWrite(RED, LOW);
  }
  if (key != '*') typed += key;
  if (typed.length() == 4) digitalWrite(typed == "1234" ? GREEN : RED, HIGH);
}
