// A conveyor belt: each press of the button takes what is on it 12 cm on. It
// starts slowly and stops slowly, so that nothing on it falls.
//
//   2  button to ground
//   3  STEP of an A4988, which drives the motor of the belt
//   4  DIR
//   5  ENABLE, which is low while the driver holds the motor
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o conveyor.elf conveyor.c
// avr-objcopy -O ihex conveyor.elf conveyor.hex

#include <avr/io.h>
#include <util/delay.h>

// 200 steps make a turn, and a pulley of 20 teeth takes 4 cm of belt with it.
#define STEPS 600
// Steps it takes to get to its speed, and as many to stop.
#define RAMP 120
// Microseconds from a step to the next: 400 a second to start, 1,000 at most.
#define SLOW 2500
#define FAST 1000

static void wait(unsigned int microseconds) {
    for (; microseconds >= 10; microseconds -= 10) _delay_us(10);
}

static void step(unsigned int microseconds) {
    PORTD |= 1 << PD3;
    _delay_us(5);
    PORTD &= ~(1 << PD3);
    wait(microseconds);
}

int main(void) {
    // The driver lets go of the motor until there is something to do.
    PORTD = 1 << PD2 | 1 << PD4 | 1 << PD5;
    DDRD = 1 << PD3 | 1 << PD4 | 1 << PD5;

    for (;;) {
        while (PIND & 1 << PD2);
        PORTD &= ~(1 << PD5);
        _delay_ms(2);
        for (unsigned int n = 0; n < STEPS; n++) {
            unsigned int left = STEPS - 1 - n;
            unsigned int from = n < left ? n : left;
            unsigned int faster = from < RAMP ? from : RAMP;
            step(SLOW - faster * ((SLOW - FAST) / RAMP));
        }
        // It stays where it is by itself, and motor and driver stay cool.
        _delay_ms(50);
        PORTD |= 1 << PD5;
        while (!(PIND & 1 << PD2));
        _delay_ms(20);
    }
}
