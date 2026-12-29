// A board to talk with: it says where its knob is whenever it is turned, and
// turns its light on and off when told to. Type on, off or knob in the serial
// monitor, and end the line.
//
//   A0   potentiometer
//   9    LED
//   0    what is typed, from the USB cable
//   1    what it says, to the USB cable
//
// 9600 baud, 8 bits, no parity, 1 stop bit. Nothing here waits by counting:
// each byte that comes interrupts, each byte to say goes out when there is
// room for it, and a timer wakes the chip up to look at the knob.
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o talk.elf talk.c
// avr-objcopy -O ihex talk.elf talk.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>
#include <string.h>

// What is still to say, in a ring: `say` puts at `end`, and the interrupt
// takes from `first`.
static char saying[64];
static volatile unsigned char first, end;

// What was typed so far, and whether the line is over.
static char typed[16];
static volatile unsigned char length, whole;

static volatile unsigned char ticks;

// There is room for a byte.
ISR(USART_UDRE_vect) {
    if (first == end) {
        // Nothing left to say: it would ask again and again.
        UCSR0B &= ~(1 << UDRIE0);
        return;
    }
    UDR0 = saying[first];
    first = (first + 1) % sizeof saying;
}

// A byte came. While a line is being answered, what comes is lost.
ISR(USART_RX_vect) {
    char byte = UDR0;
    if (whole) return;
    if (byte == '\n' || byte == '\r') {
        whole = length > 0;
    } else if (length < sizeof typed - 1) {
        typed[length++] = byte;
    }
}

// Timer 2 went around: 16 ms have passed.
ISR(TIMER2_OVF_vect) {
    ticks++;
}

static void say(const char *text) {
    while (*text) {
        unsigned char next = (end + 1) % sizeof saying;
        // Full: the interrupt makes room.
        while (next == first);
        saying[end] = *text++;
        end = next;
        UCSR0B |= 1 << UDRIE0;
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

static unsigned read(unsigned char pin) {
    ADMUX = 1 << REFS0 | pin;
    ADCSRA |= 1 << ADSC;
    while (ADCSRA & 1 << ADSC);
    return ADC;
}

static void say_knob(unsigned knob) {
    say("The knob is at ");
    say_number(knob);
    say(" of 1023.\n");
}

int main(void) {
    DDRB = 1 << PB1;
    ADCSRA = 1 << ADEN | 7;

    // 16 MHz over 16 and over 9600, less one. Eight bits, no parity and one
    // stop bit is how the chip starts.
    UBRR0 = 103;
    UCSR0B = 1 << RXCIE0 | 1 << RXEN0 | 1 << TXEN0;

    // Timer 2 counts to 256 every 16 ms and says so.
    TCCR2B = 1 << CS22 | 1 << CS21 | 1 << CS20;
    TIMSK2 = 1 << TOIE2;
    sei();

    say("Hello. Type on, off or knob.\n");
    unsigned said = read(0);
    for (;;) {
        // Asleep until something interrupts.
        sleep_mode();

        if (whole) {
            typed[length] = 0;
            if (!strcmp(typed, "on")) {
                PORTB |= 1 << PB1;
                say("The light is on.\n");
            } else if (!strcmp(typed, "off")) {
                PORTB &= ~(1 << PB1);
                say("The light is off.\n");
            } else if (!strcmp(typed, "knob")) {
                say_knob(said = read(0));
            } else {
                say("What is \"");
                say(typed);
                say("\"?\n");
            }
            length = 0;
            whole = 0;
        }

        // Ten times a second or so, and only if it was turned for real: the
        // last bits of a reading never sit still.
        if (ticks >= 6) {
            ticks = 0;
            unsigned knob = read(0);
            unsigned apart = knob > said ? knob - said : said - knob;
            if (apart >= 16) say_knob(said = knob);
        }
    }
}
