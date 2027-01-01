// Fast PWM on timers 3, 4 and 5, whose three outputs each rise and fall by
// themselves; and their interrupts, which do the same to a pin with no timer:
// up when the count starts again, and down at the end of the second pulse.
ISR(TIMER3_OVF_vect) { digitalWrite(22, HIGH); }
ISR(TIMER3_COMPB_vect) { digitalWrite(22, LOW); }
ISR(TIMER4_OVF_vect) { digitalWrite(23, HIGH); }
ISR(TIMER4_COMPB_vect) { digitalWrite(23, LOW); }
ISR(TIMER5_OVF_vect) { digitalWrite(24, HIGH); }
ISR(TIMER5_COMPB_vect) { digitalWrite(24, LOW); }

// With the second pulse over, how long the next one is.
ISR(TIMER3_COMPC_vect) { OCR3B = OCR3B >= 350 ? 50 : OCR3B + 50; }

void setup() {
  const byte pins[] = {2, 3, 5, 6, 7, 8, 44, 45, 46, 22, 23, 24};
  for (byte pin : pins) pinMode(pin, OUTPUT);
  // The core left them counting.
  TCCR3A = TCCR3B = TCCR4A = TCCR4B = TCCR5A = TCCR5B = 0;
  TCNT3 = TCNT4 = TCNT5 = 0;
  OCR3A = 50;
  OCR3B = 200;
  OCR3C = 400;
  OCR4A = 199;
  OCR4B = 999;
  OCR4C = 1799;
  OCR5A = 100;
  OCR5B = 500;
  OCR5C = 900;
  TIFR3 = TIFR4 = TIFR5 = 0xff;
  TIMSK3 = _BV(TOIE3) | _BV(OCIE3B) | _BV(OCIE3C);
  TIMSK4 = _BV(TOIE4) | _BV(OCIE4B);
  TIMSK5 = _BV(TOIE5) | _BV(OCIE5B);
  // To 9 bits over 64, to ICR4 over 8, and to 10 bits over 8.
  TCCR3A = _BV(COM3A1) | _BV(COM3B1) | _BV(COM3C1) | _BV(WGM31);
  TCCR3B = _BV(WGM32) | _BV(CS31) | _BV(CS30);
  TCCR4A = _BV(COM4A1) | _BV(COM4B1) | _BV(COM4C1) | _BV(WGM41);
  // Only a mode that counts to ICR4 lets it be written.
  TCCR4B = _BV(WGM43) | _BV(WGM42);
  ICR4 = 1999;
  TCCR4B |= _BV(CS41);
  TCCR5A = _BV(COM5A1) | _BV(COM5B1) | _BV(COM5C1) | _BV(WGM51) | _BV(WGM50);
  TCCR5B = _BV(WGM52) | _BV(CS51);
}

void loop() {}
