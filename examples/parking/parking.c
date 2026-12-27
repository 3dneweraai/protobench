// A parking sensor. It measures how far the wall is, shows it as a digit, in
// tens of centimeters, turns from green to red and beeps faster as it comes
// closer.
//
//   2, 3      distance sensor: trigger, echo
//   4         buzzer
//   5 to 11   segments G F A B E D C of the digit
//   12, 13    red and green of the RGB LED
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o parking.elf parking.c
// avr-objcopy -O ihex parking.elf parking.hex

#include <avr/io.h>
#include <util/delay.h>

#define TRIGGER (1 << PD2)
#define ECHO (1 << PD3)
#define BUZZER (1 << PD4)

// Which segments each digit lights, A in the lowest bit.
static const unsigned char digits[] = {
    0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f,
};
#define DASH 0x40

// Where each segment is: G F A are on port D, and B E D C on port B.
static void show(unsigned char segments) {
    unsigned char d = 0, b = 0;
    if (segments & 1 << 6) d |= 1 << PD5;
    if (segments & 1 << 5) d |= 1 << PD6;
    if (segments & 1 << 0) d |= 1 << PD7;
    if (segments & 1 << 1) b |= 1 << PB0;
    if (segments & 1 << 4) b |= 1 << PB1;
    if (segments & 1 << 3) b |= 1 << PB2;
    if (segments & 1 << 2) b |= 1 << PB3;
    PORTD = (PORTD & 0x1f) | d;
    PORTB = (PORTB & 0x30) | b;
}

// In centimeters. Nothing in front reads as very far.
static unsigned measure(void) {
    PORTD |= TRIGGER;
    _delay_us(10);
    PORTD &= ~TRIGGER;
    for (unsigned wait = 0; !(PIND & ECHO); wait++) {
        if (wait > 200) return 999;
        _delay_us(10);
    }
    unsigned steps = 0;
    while (PIND & ECHO && steps < 4000) {
        _delay_us(10);
        steps++;
    }
    // There and back, sound takes 58 microseconds a centimeter, and a step is
    // half a microsecond over ten.
    return steps * 10 / 55;
}

int main(void) {
    DDRD = 0xff & ~ECHO & ~0x03;
    DDRB = 0x3f;

    for (unsigned char turn = 0;; turn++) {
        unsigned cm = measure();
        show(cm < 100 ? digits[cm / 10] : DASH);

        unsigned char lights = 0;
        if (cm < 50) lights |= 1 << PB4; // red, and with green it is yellow
        if (cm >= 20) lights |= 1 << PB5;
        PORTB = (PORTB & 0x0f) | lights;

        // One beep every so many turns, and no pause at all when it is close.
        unsigned char every = cm < 10 ? 1 : cm < 20 ? 2 : cm < 50 ? 5 : 0;
        if (every && turn % every == 0) PORTD |= BUZZER;
        else PORTD &= ~BUZZER;
        _delay_ms(60);
    }
}
