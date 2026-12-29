// The weather station of ../weather as an Arduino sketch: the DHT library
// asks the sensor, and the serial port tells how warm and how damp it is.
//
//   2    DATA of the sensor, a DHT11, with 10 kΩ to 5 V
//   8    LED: on when the air is damper than 60%

#include <DHT.h>

const int DATA = 2, LED = 8;

DHT sensor(DATA, DHT11);

void setup() {
  Serial.begin(9600);
  pinMode(LED, OUTPUT);
  sensor.begin();
}

void loop() {
  // The sensor wants a second to itself after power comes, and one between
  // two answers.
  delay(2000);
  float damp = sensor.readHumidity();
  float warm = sensor.readTemperature();
  if (isnan(damp) || isnan(warm)) {
    Serial.println("The sensor does not answer.");
    return;
  }
  Serial.print(warm, 1);
  Serial.print(" C, ");
  Serial.print(damp, 1);
  Serial.println(" %");
  digitalWrite(LED, damp > 60);
}
