// A turntable: each press of the button takes it a quarter of a turn on, to
// show the next side of what is on it.
//
//   2        button to ground
//   8 to 11  IN1 to IN4 of the board of a 28BYJ-48
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o turntable.elf turntable.c
// avr-objcopy -O ihex turntable.elf turntable.hex

#include <avr/io.h>
#include <util/delay.h>

// Two coils side by side pull at a time, and the next step lets go of one and
// takes the one after the other.
static const unsigned char COILS[4] = {0x3, 0x6, 0xC, 0x9};

// Its gears make 2038 steps of a turn, not the 2048 that everybody writes. By
// quarters of that, and not by 512 each time, it is still in its place after a
// hundred turns.
#define TURN 2038UL

int main(void) {
    unsigned long at = 0, quarters = 0;
    DDRB = 0x0F;
    PORTD = 1 << PD2;

    for (;;) {
        while (PIND & 1 << PD2);
        quarters++;
        while (at < quarters * TURN / 4) {
            at++;
            PORTB = COILS[at & 3];
            _delay_ms(3);
        }
        // Once it stands still nothing has to hold it, and the coils stay cold.
        _delay_ms(50);
        PORTB = 0;
        while (!(PIND & 1 << PD2));
        _delay_ms(20);
    }
}
