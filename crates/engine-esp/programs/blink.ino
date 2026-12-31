// The first program anybody writes, which also says what time it is.
void setup() {
  pinMode(2, OUTPUT);
  Serial.begin(115200);
  Serial.println("hello");
}

void loop() {
  digitalWrite(2, HIGH);
  delay(500);
  digitalWrite(2, LOW);
  delay(500);
  Serial.println(millis());
}
