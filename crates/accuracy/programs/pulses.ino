// What an ultrasonic sensor asks of a board: pulseIn times an echo on pin 7,
// and an interrupt on pin 2 counts turns.
volatile unsigned int turns = 0;

void turned() {
  turns++;
  digitalWrite(4, turns & 1);
}

void setup() {
  pinMode(4, OUTPUT);
  pinMode(8, OUTPUT);
  pinMode(13, OUTPUT);
  attachInterrupt(digitalPinToInterrupt(2), turned, RISING);
}

void loop() {
  digitalWrite(8, HIGH);
  delayMicroseconds(10);
  digitalWrite(8, LOW);
  unsigned long wide = pulseIn(7, HIGH, 30000);
  digitalWrite(13, wide > 1000);
}
