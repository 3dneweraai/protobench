// The light of the board is on while the touch sensor on pin 2 says so.
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o touch.elf touch.c
// avr-objcopy -O ihex touch.elf touch.hex

#include <avr/io.h>

int main(void) {
    DDRB = 1 << PB5;
    for (;;) {
        if (PIND & 1 << PD2) {
            PORTB |= 1 << PB5;
        } else {
            PORTB &= ~(1 << PB5);
        }
    }
}
