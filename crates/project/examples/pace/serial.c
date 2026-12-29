// Says the same line over and over on the serial port, at 115200 baud and
// with no rest: as busy as that wire gets.
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o serial.elf serial.c
// avr-objcopy -O ihex serial.elf serial.hex

#include <avr/io.h>

int main(void) {
    // Twice the speed and a divisor of 17, as the Arduino core sets it.
    UCSR0A = 1 << U2X0;
    UBRR0 = 16;
    UCSR0C = 1 << UCSZ01 | 1 << UCSZ00;
    UCSR0B = 1 << TXEN0;
    for (;;) {
        for (const char *at = "The quick brown fox jumps over the lazy dog.\n"; *at; at++) {
            while (!(UCSR0A & 1 << UDRE0));
            UDR0 = *at;
        }
    }
}
