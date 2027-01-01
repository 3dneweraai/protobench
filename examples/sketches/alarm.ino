// The alarm clock of ../alarm as an Arduino sketch: RTClib talks to the clock,
// and LiquidCrystal I2C to the display, both on the same two wires.
//
//   2    SQW of the clock: low from when the alarm goes off
//   4    button to ground: enough of it
//   8    buzzer
//   A4   SDA of the clock and of the display
//   A5   SCL of the clock and of the display

#include <LiquidCrystal_I2C.h>
#include <RTClib.h>

const int SQW = 2, BUTTON = 4, BUZZER = 8;

LiquidCrystal_I2C lcd(0x27, 16, 2);
RTC_DS3231 rtc;

void setup() {
  pinMode(SQW, INPUT_PULLUP);
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(BUZZER, OUTPUT);
  lcd.init();
  lcd.backlight();
  rtc.begin();
  // SQW tells of the alarm, and makes no square wave.
  rtc.writeSqwPinMode(DS3231_OFF);
  rtc.setAlarm1(DateTime(2027, 1, 1, 7, 0, 0), DS3231_A1_Hour);
}

void loop() {
  DateTime now = rtc.now();
  bool rang = rtc.alarmFired(1);
  if (rang && digitalRead(BUTTON) == LOW) {
    rtc.clearAlarm(1);
    rang = false;
  }
  digitalWrite(BUZZER, digitalRead(SQW) == LOW);

  lcd.setCursor(4, 0);
  lcd.print(now.timestamp(DateTime::TIMESTAMP_TIME));
  lcd.setCursor(1, 1);
  if (rtc.lostPower()) {
    // With no battery it forgot the time. A program of yours could set it
    // here, with rtc.adjust().
    lcd.print("Set the clock ");
  } else if (rang) {
    lcd.print(" Good morning! ");
  } else {
    lcd.print("  ");
    lcd.print(now.timestamp(DateTime::TIMESTAMP_DATE));
    lcd.print("  ");
  }
  delay(50);
}
