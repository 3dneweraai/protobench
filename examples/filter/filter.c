// A steady voltage out of a pin that only knows 0 V and 5 V. The pin goes on
// and off a thousand times a second, a resistor lets the capacitor take only
// a little of each, and what is on the capacitor is the average. It takes its
// time to get there: open the serial monitor on its plot to see it, or the
// oscilloscope on pins 9 and A1.
//
//   A0   potentiometer: how high it goes
//   A1   the capacitor
//   9    through 10 kΩ, the capacitor
//   1    what is asked and what is there, in mV, to the USB cable
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o filter.elf filter.c
// avr-objcopy -O ihex filter.elf filter.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

// Timer 1 counts this many half microseconds, a thousand times a second.
#define TURN 2000
// Half a volt, in mV.
#define LOW 500

static volatile unsigned char ticked;

// Timer 0 got to its top: 10 ms have passed.
ISR(TIMER0_COMPA_vect) {
    ticked = 1;
}

static void say(const char *text) {
    while (*text) {
        while (!(UCSR0A & 1 << UDRE0));
        UDR0 = *text++;
    }
}

static void say_number(unsigned number) {
    char digits[6];
    char *digit = digits + sizeof digits - 1;
    *digit = 0;
    do {
        *--digit = '0' + number % 10;
        number /= 10;
    } while (number);
    say(digit);
}

// What a pin is at, in mV.
static unsigned read(unsigned char pin) {
    ADMUX = 1 << REFS0 | pin;
    ADCSRA |= 1 << ADSC;
    while (ADCSRA & 1 << ADSC);
    return ADC * 5000UL / 1023;
}

int main(void) {
    DDRB = 1 << PB1;
    ADCSRA = 1 << ADEN | 7;

    // Timer 1 on pin 9: fast PWM up to ICR1, on for OCR1A of it. The chip
    // takes ICR1 only once the mode that uses it is set.
    TCCR1A = 1 << COM1A1 | 1 << WGM11;
    TCCR1B = 1 << WGM13 | 1 << WGM12;
    ICR1 = TURN - 1;
    TCCR1B |= 1 << CS11;

    // Timer 0 counts 156 steps of 64 µs and says so.
    OCR0A = 155;
    TCCR0A = 1 << WGM01;
    TCCR0B = 1 << CS02 | 1 << CS00;
    TIMSK0 = 1 << OCIE0A;

    // 115200 baud: 16 MHz / (8 × 17), two in a hundred more.
    UCSR0A = 1 << U2X0;
    UBRR0 = 16;
    UCSR0B = 1 << TXEN0;
    sei();

    unsigned char ticks = 0, up = 0;
    for (;;) {
        // Asleep until the timer interrupts.
        sleep_mode();
        if (!ticked) continue;
        ticked = 0;

        // Up for 0.6 s, and down for as long.
        if (++ticks == 60) {
            ticks = 0;
            up = !up;
        }
        unsigned asked = up ? read(0) : LOW;
        OCR1A = (unsigned long)asked * TURN / 5000 - (asked > 0);

        // Fifty times a second.
        if (ticks % 2) continue;
        say("asked:");
        say_number(asked);
        say(",there:");
        say_number(read(1));
        say("\r\n");
    }
}
