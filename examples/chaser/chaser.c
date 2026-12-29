// Eight LEDs out of three pins: a light that runs from end to end and back.
// Each picture goes out as a byte on the SPI bus to a 74HC595, a shift
// register, which keeps it on its eight outputs until the next one.
//
//   11   DS: the bits, one after the other (MOSI)
//   13   SHCP: a tick for each bit (SCK)
//   10   STCP: shows the eight of them at once
//
// MR goes to 5 V and OE to ground. The LED of the board is on pin 13 too:
// every tick of the clock goes through it, too short to see. Each LED has
// 470 ohms: with the eight lit that is 50 mA, under the 70 mA the register
// can give in all.
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o chaser.elf chaser.c
// avr-objcopy -O ihex chaser.elf chaser.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

static volatile unsigned char ticked;

// Timer 1 got to its top: 80 ms have passed.
ISR(TIMER1_COMPA_vect) {
    ticked = 1;
}

// Sends a byte, its highest bit first, and has the register show it: the
// first bit out ends on Q7, and the last on Q0.
static void show(unsigned char lights) {
    SPDR = lights;
    while (!(SPSR & 1 << SPIF));
    PORTB |= 1 << PB2;
    PORTB &= ~(1 << PB2);
}

int main(void) {
    // The three pins are outputs. Pin 10 is also the SS of the bus: as an
    // output, nothing from outside takes the chip out of being its master.
    DDRB = 1 << PB2 | 1 << PB3 | 1 << PB5;
    // The SPI, as the master: the highest bit first, the clock low between
    // bytes, at 4 MHz. A byte takes 4 millionths of a second.
    SPCR = 1 << SPE | 1 << MSTR;

    // Timer 1 counts 1250 steps of 64 µs and says so.
    OCR1A = 1249;
    TCCR1B = 1 << WGM12 | 1 << CS12 | 1 << CS10;
    TIMSK1 = 1 << OCIE1A;
    sei();

    unsigned char at = 0;
    signed char way = 1;
    show(1);
    for (;;) {
        // Asleep until the timer interrupts.
        sleep_mode();
        if (!ticked) continue;
        ticked = 0;

        at += way;
        if (at == 0 || at == 7) way = -way;
        show(1 << at);
    }
}
