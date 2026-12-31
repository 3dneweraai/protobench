// No Arduino core: timers 1, 3, 4 and 5 go back to zero at a match and turn
// their three outputs over, each at a rate of its own, and the program sleeps.
#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

ISR(TIMER5_COMPC_vect) {
  PINA = 1;
}

int main(void) {
  DDRA = 1;
  DDRB = _BV(PB5) | _BV(PB6) | _BV(PB7);
  DDRE = _BV(PE3) | _BV(PE4) | _BV(PE5);
  DDRH = _BV(PH3) | _BV(PH4) | _BV(PH5);
  DDRL = _BV(PL3) | _BV(PL4) | _BV(PL5);
  TCCR1A = TCCR3A = TCCR4A = TCCR5A = _BV(COM1A0) | _BV(COM1B0) | _BV(COM1C0);
  OCR1A = 999, OCR1B = 300, OCR1C = 700;
  OCR3A = 1999, OCR3B = 500, OCR3C = 1500;
  OCR4A = 2999, OCR4B = 1000, OCR4C = 2000;
  OCR5A = 499, OCR5B = 100, OCR5C = 400;
  TIMSK5 = _BV(OCIE5C);
  TCCR1B = _BV(WGM12) | _BV(CS10);
  TCCR3B = _BV(WGM32) | _BV(CS10);
  TCCR4B = _BV(WGM42) | _BV(CS11);
  TCCR5B = _BV(WGM52) | _BV(CS11) | _BV(CS10);
  sei();
  for (;;) sleep_mode();
}
