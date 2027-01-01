// The first program on a board whose USB goes to the chip itself: two lights,
// a button, and an answer to what is typed.
const int LED = 3, BUTTON = 10;
bool wasPressed = false;

void setup() {
  pinMode(LED, OUTPUT);
  pinMode(LED_BUILTIN, OUTPUT);
  pinMode(BUTTON, INPUT_PULLUP);
  Serial.begin(115200);
  Serial.println("hello");
}

void loop() {
  bool on = millis() / 500 % 2;
  digitalWrite(LED, on);
  digitalWrite(LED_BUILTIN, on);
  bool isPressed = digitalRead(BUTTON) == LOW;
  if (isPressed && !wasPressed) Serial.println("pressed");
  wasPressed = isPressed;
  if (Serial.available()) {
    String said = Serial.readStringUntil('\n');
    Serial.println("you said " + said);
  }
  delay(5);
}
