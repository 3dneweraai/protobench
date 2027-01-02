// A lamp that a remote control turns on and off and makes brighter or dimmer.
// The receiver pulls its output low while the light of the remote is on, and
// what a button sends is told by how long it takes from one flash to the next:
// 13.5 ms begin a word, and then 2.25 ms are a 1 and 1.125 ms a 0, the lowest
// of its 32 bits first. 11.25 ms say that the button is still held.
//
//   D2   OUT of the receiver
//   D9   lamp, through its resistor
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o remote.elf remote.c
// avr-objcopy -O ihex remote.elf remote.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

// What the buttons send: >||, + and -.
#define PLAY 0x43
#define MORE 0x15
#define LESS 0x07

// Timer 2 counts each 64 microseconds.
#define TICKS(us) ((us) / 64)

// How bright the lamp is, in eighths.
#define MOST 8

static unsigned char is_on, bright = MOST / 2;
static unsigned long word;
// How many bits of a word are still to come, and the button of the last one.
static unsigned char left, button;

static void shine(void) {
    OCR1AL = bright * 32 - 1;
    // Off is the pin low by itself: the timer would still blink it.
    if (is_on) {
        TCCR1A |= 1 << COM1A1;
    } else {
        TCCR1A &= ~(1 << COM1A1);
    }
}

// The button was pressed, or is still held.
static void hear(unsigned char is_held) {
    if (button == PLAY && !is_held) is_on = !is_on;
    if (button == MORE && is_on && bright < MOST) bright++;
    if (button == LESS && is_on && bright > 1) bright--;
    shine();
}

// A flash began.
ISR(INT0_vect) {
    unsigned char since = TCNT2;
    TCNT2 = 0;
    if (TIFR2 & 1 << TOV2) {
        // It went around: whatever came before is over, and a word begins.
        TIFR2 = 1 << TOV2;
        left = 0;
        return;
    }
    if (since > TICKS(12400)) {
        left = 32;
    } else if (since > TICKS(9000)) {
        if (!left) hear(1);
    } else if (left) {
        word = word >> 1 | (since > TICKS(1700) ? 0x80000000 : 0);
        if (--left) return;
        unsigned char sent = word >> 16, check = word >> 24;
        button = sent == (unsigned char)~check ? sent : 0;
        hear(0);
    }
}

int main(void) {
    DDRB = 1 << PB1;
    // Timer 1 makes D9 high for OCR1A of each 256 counts, 977 times a second.
    TCCR1A = 1 << WGM10;
    TCCR1B = 1 << WGM12 | 1 << CS11 | 1 << CS10;
    TCCR2B = 1 << CS22 | 1 << CS21 | 1 << CS20;
    EICRA = 1 << ISC01;
    EIMSK = 1 << INT0;
    sei();
    for (;;) sleep_mode();
}
