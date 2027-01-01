// What the chip does with its pins, one thing at a time: a letter on the
// serial port says which.
#include <Adafruit_NeoPixel.h>
#include <SPI.h>
#include <Wire.h>

const int LED = 25, SENSOR = 34, BUTTON = 27, PIXELS = 13, WOKEN = 4;
Adafruit_NeoPixel pixels(3, PIXELS, NEO_GRB + NEO_KHZ800);
volatile int presses = 0;
volatile unsigned long pressedAt = 0;

void IRAM_ATTR pressed() {
  presses++;
  pressedAt = micros();
  digitalWrite(WOKEN, !digitalRead(WOKEN));
}

void setup() {
  Serial.begin(115200);
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(WOKEN, OUTPUT);
  attachInterrupt(digitalPinToInterrupt(BUTTON), pressed, FALLING);
  Wire.begin(21, 22);
  pixels.begin();
  Serial.println("ready");
}

void loop() {
  if (!Serial.available()) return;
  switch (Serial.read()) {
    case 'p':  // A quarter of the time up, 1 kHz.
      ledcAttach(LED, 1000, 10);
      ledcWrite(LED, 256);
      Serial.println("pwm");
      break;
    case 'f':  // Fades in 20 ms.
      ledcFade(LED, 0, 1023, 20);
      Serial.println("fade");
      break;
    case 'a':
      Serial.printf("adc %d %lu mV\n", analogRead(SENSOR), (unsigned long)analogReadMilliVolts(SENSOR));
      break;
    case 'b':
      Serial.printf("presses %d at %lu\n", presses, pressedAt);
      break;
    case 'i': {  // Writes a register of 0x50 and reads two back.
      Wire.beginTransmission(0x50);
      Wire.write(0x12);
      Wire.write(0xa5);
      int wrote = Wire.endTransmission();
      Wire.beginTransmission(0x50);
      Wire.write(0x12);
      Wire.endTransmission(false);
      int got = Wire.requestFrom(0x50, 2);
      Serial.printf("i2c %d %d", wrote, got);
      while (Wire.available()) Serial.printf(" %02x", Wire.read());
      Serial.println();
      break;
    }
    case 's': {  // Out on 23, in on 19, clock on 18.
      SPI.begin(18, 19, 23, -1);
      SPI.beginTransaction(SPISettings(1000000, MSBFIRST, SPI_MODE0));
      int a = SPI.transfer(0x9f), b = SPI.transfer(0x00);
      SPI.endTransaction();
      Serial.printf("spi %02x %02x\n", a, b);
      break;
    }
    case 'n':
      pixels.setPixelColor(0, pixels.Color(255, 0, 0));
      pixels.setPixelColor(1, pixels.Color(0, 128, 0));
      pixels.setPixelColor(2, pixels.Color(1, 2, 3));
      pixels.show();
      Serial.println("pixels");
      break;
    case 'd':  // Nothing to do for a while: the processor waits.
      delay(40);
      Serial.println("slept");
      break;
    case 't':
      Serial.printf("t %lu %lu\n", millis(), micros());
      break;
  }
}
