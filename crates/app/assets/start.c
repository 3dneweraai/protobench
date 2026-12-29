// The program of the board. Change it and press Build.
//
// This one does nothing yet. A pin is a bit of a register of the chip:
// D0 to D7 are PD0 to PD7, D8 to D13 are PB0 to PB5, A0 to A5 are PC0 to PC5.
// DDRx makes a pin an output, PORTx sets it, PINx reads it.

#include <avr/io.h>
#include <util/delay.h>

int main(void) {
    // DDRB |= 1 << PB5; // D13, where the LED of the board is, is an output

    for (;;) {
        // PORTB ^= 1 << PB5; // the LED turns over
        // _delay_ms(500);    // and stays so for half a second
    }
}
