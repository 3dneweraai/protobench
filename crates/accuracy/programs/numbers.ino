// Sums of every kind, and all of them written: what the compiler does with
// each type, and what print does with each base.
unsigned long seed = 12345;

long any() {
  seed = seed * 1103515245UL + 12345UL;
  return long(seed >> 1);
}

void setup() { Serial.begin(115200); }

void loop() {
  long a = any(), b = any() % 1000 + 1;
  float x = a / 1000.0f, y = b / 7.0f;
  Serial.print(a / b);
  Serial.print(' ');
  Serial.print(a % b, HEX);
  Serial.print(' ');
  Serial.print(int8_t(a) * int16_t(b), BIN);
  Serial.print(' ');
  Serial.print(x / y, 4);
  Serial.print(' ');
  Serial.print(sin(x) * sqrt(y), 6);
  Serial.print(' ');
  Serial.print(uint32_t(uint64_t(a) * uint64_t(b) >> 20));
  Serial.println(String(" ") + a + "/" + b);
}
