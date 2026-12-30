// Says back all it is told, at 9600 baud, with its letters turned.
void setup() {
  Serial.begin(9600);
  Serial.println("ready");
}

void loop() {
  while (Serial.available()) {
    char c = Serial.read();
    if (isUpperCase(c)) c = toLowerCase(c);
    else if (isLowerCase(c)) c = toUpperCase(c);
    Serial.write(c);
  }
}
