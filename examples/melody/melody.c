// Plays the start of the Ode to Joy on a buzzer with no oscillator of its
// own, a passive one, over and over.
//
// A note is how often the voltage on the buzzer goes up and down: 440 times
// a second is the A that orchestras tune to. Timer 1 does it by itself: it
// counts ticks of half a millionth of a second, and each time it reaches
// what it was told it turns pin 9 over and starts again. The program only
// tells it how far to count for each note, and for how long.
//
//   9    the buzzer, through 100 Ω: its coil is 16 Ω, too little for a pin
//        by itself
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o melody.elf melody.c
// avr-objcopy -O ihex melody.elf melody.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

// How far timer 1 counts for a note given in tenths of a hertz. It counts
// 2 million ticks a second and turns the pin over twice for each time the
// note goes up: a million ticks for a note of 1 Hz.
#define NOTE(tenths) ((unsigned)(10000000UL / (tenths)) - 1)
#define C4 NOTE(2616)
#define D4 NOTE(2937)
#define E4 NOTE(3296)
#define F4 NOTE(3492)
#define G4 NOTE(3920)

// Each note, and how many beats it lasts: a beat is about 400 ms.
static const struct {
    unsigned counts;
    unsigned char beats;
} tune[] = {
    {E4, 1}, {E4, 1}, {F4, 1}, {G4, 1}, {G4, 1}, {F4, 1}, {E4, 1}, {D4, 1},
    {C4, 1}, {C4, 1}, {D4, 1}, {E4, 1}, {E4, 2}, {D4, 1}, {D4, 2},
};

static volatile unsigned left;

// Timer 0 went around: 1.024 ms have passed.
ISR(TIMER0_OVF_vect) {
    if (left) left--;
}

// Sleeps for about so many milliseconds. Timer 1 goes on by itself.
static void wait(unsigned ms) {
    cli();
    left = ms;
    while (left) {
        sleep_enable();
        // Nothing interrupts between these two: it cannot miss the tick.
        sei();
        sleep_cpu();
        sleep_disable();
        cli();
    }
    sei();
}

int main(void) {
    DDRB = 1 << PB1;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    // Timer 1 counts 2 million ticks a second, up to OCR1A and over again.
    TCCR1B = 1 << WGM12 | 1 << CS11;
    sei();

    for (;;) {
        for (unsigned char n = 0; n < sizeof tune / sizeof tune[0]; n++) {
            OCR1A = tune[n].counts;
            TCNT1 = 0;
            // Each time it gets there, pin 9 turns over.
            TCCR1A = 1 << COM1A0;
            wait(tune[n].beats * 400 - 50);
            // A short rest, with the pin let down, tells two notes apart.
            TCCR1A = 0;
            PORTB &= ~(1 << PB1);
            wait(50);
        }
        wait(1000);
    }
}
