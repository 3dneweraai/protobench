// The tray of ../level as an Arduino sketch: the library of Adafruit talks to
// the motion sensor, and Servo holds the tray.
//
//   9    signal of the servo that holds the tray
//   A4   SDA of the sensor
//   A5   SCL of the sensor

#include <Adafruit_MPU6050.h>
#include <Servo.h>

const int TRAY = 9;
const unsigned long PERIOD = 20;

Adafruit_MPU6050 mpu;
Servo tray;
float angle = 0;
unsigned long last = 0;

void setup() {
  // Without the sensor there is nothing to follow, and the servo stays loose.
  while (!mpu.begin()) delay(100);
  tray.attach(TRAY, 500, 2500);
}

void loop() {
  if (millis() - last < PERIOD) return;
  last += PERIOD;

  sensors_event_t force, turning, warmth;
  mpu.getEvent(&force, &turning, &warmth);
  // Its weight says where down is, but any push throws it off. How fast it
  // turns says at once where it went, but adds up what it is out by.
  float down = atan2(force.acceleration.y, force.acceleration.z) * RAD_TO_DEG;
  float went = turning.gyro.x * RAD_TO_DEG * PERIOD / 1000;
  angle = 0.95 * (angle + went) + 0.05 * down;
  tray.write(constrain(round(90 - angle), 0, 180));
}
