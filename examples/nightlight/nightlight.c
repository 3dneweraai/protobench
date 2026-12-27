// A light that turns on when someone walks by, and off a while after. A relay
// joins the lamp: in a house it would be one of 220 V.
//
//   2   motion sensor
//   3   relay, through a transistor
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o nightlight.elf nightlight.c
// avr-objcopy -O ihex nightlight.elf nightlight.hex

#include <avr/io.h>
#include <util/delay.h>

// How long it stays on after the last movement, in tenths of a second.
#define STAY 30

int main(void) {
    DDRD = 1 << PD3;
    unsigned char left = 0;

    for (;;) {
        if (PIND & 1 << PD2) left = STAY;
        if (left) {
            PORTD |= 1 << PD3;
            left--;
        } else {
            PORTD &= ~(1 << PD3);
        }
        _delay_ms(100);
    }
}
