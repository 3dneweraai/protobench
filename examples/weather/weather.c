// A weather station: how warm and how damp the air is, said on the serial
// port every two seconds, with a light that comes on when the air is damp.
//
// The sensor, a DHT11, talks on one wire, and by time alone. The program
// holds the wire low to ask. The sensor then holds it low and lets it go 40
// times, and how long it leaves it up each time is a bit: 27 µs for a 0 and
// 70 µs for a 1. So the program looks at the wire 40 µs after it goes up:
// still up, it is a 1.
//
//   2    DATA of the sensor, with 10 kΩ to 5 V
//   8    LED: on when the air is damper than 60%
//   1    what it says, to the USB cable, at 9600 baud
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o weather.elf weather.c
// avr-objcopy -O ihex weather.elf weather.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>
#include <util/delay.h>

#define DATA (1 << PD2)
#define LED (1 << PB0)

static volatile unsigned ticks;

// Timer 0 went around: 1.024 ms have passed.
ISR(TIMER0_OVF_vect) { ticks++; }

// Sleeps for so many ticks, or one less: the first may be about to end.
static void wait(unsigned count) {
    cli();
    unsigned until = ticks + count;
    while ((int)(ticks - until) < 0) {
        sleep_enable();
        // Nothing interrupts between these two: it cannot miss the tick.
        sei();
        sleep_cpu();
        sleep_disable();
        cli();
    }
    sei();
}

static void say(const char *text) {
    while (*text) {
        while (!(UCSR0A & 1 << UDRE0));
        UDR0 = *text++;
    }
}

static void say_number(unsigned char number) {
    char digits[4];
    char *digit = digits + sizeof digits - 1;
    *digit = 0;
    do {
        *--digit = '0' + number % 10;
        number /= 10;
    } while (number);
    say(digit);
}

// Waits until the wire is up, or down. It gives up after about a
// millisecond: nothing the sensor does takes that long.
static unsigned char wait_for(unsigned char up) {
    for (unsigned char tries = 250; tries; tries--) {
        unsigned char is_up = (PIND & DATA) != 0;
        if (is_up == up) return 1;
        _delay_us(2);
    }
    return 0;
}

// The 40 bits of an answer, with nothing else going on: a tick of the timer
// in the middle of a bit would be taken for a longer one.
static unsigned char listen(unsigned char bytes[5]) {
    // It says it heard: low for 80 µs, then up for 80 µs.
    if (!wait_for(0) || !wait_for(1) || !wait_for(0)) return 0;
    for (unsigned char n = 0; n < 5; n++) {
        unsigned char byte = 0;
        for (unsigned char bit = 0; bit < 8; bit++) {
            if (!wait_for(1)) return 0;
            _delay_us(40);
            byte <<= 1;
            if (PIND & DATA) {
                byte |= 1;
                if (!wait_for(0)) return 0;
            }
        }
        bytes[n] = byte;
    }
    // The fifth is the sum of the other four.
    return (unsigned char)(bytes[0] + bytes[1] + bytes[2] + bytes[3]) == bytes[4];
}

// Asks the sensor, and takes its five bytes. Says whether they came whole.
static unsigned char ask(unsigned char bytes[5]) {
    // The question: the wire held low for 20 ms, and let go. The pin never
    // pushes it up: the resistor does that.
    DDRD |= DATA;
    wait(20);
    cli();
    DDRD &= ~DATA;
    unsigned char whole = listen(bytes);
    sei();
    return whole;
}

int main(void) {
    DDRB = LED;
    // 9600 baud: 16 MHz / (16 × 104).
    UBRR0 = 103;
    UCSR0B = 1 << TXEN0;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    sei();
    // The sensor wants a second to itself after power comes.
    wait(1100);

    for (;;) {
        // Humidity, its tenths, degrees, their tenths, and the sum.
        unsigned char bytes[5];
        if (ask(bytes)) {
            say_number(bytes[2]);
            say(" C, ");
            say_number(bytes[0]);
            say(" %\r\n");
            if (bytes[0] > 60) {
                PORTB |= LED;
            } else {
                PORTB &= ~LED;
            }
        } else {
            say("The sensor does not answer.\r\n");
        }
        wait(2000);
    }
}
