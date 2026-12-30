// Feels what is wired to the pins of an Uno, for Protobench to compare with
// the project. It decides nothing: the computer asks for one step at a time,
// and a pin it was not given leave for is not touched.
//
// What keeps the circuit safe is here, and not only in who asks:
//
//   - Every pin is let go of when a step is over, when nothing is asked for a
//     while, and when the board starts.
//   - A pin gives current only through its pull-up, 0.25 mA at most, but for
//     `h`, which is for the pins the computer worked out to be fit for it.
//   - A pin is held low only after it is seen to have no way to 5V. It is
//     asked with four pulses of one cycle, 62 ns each: with a way to 5V it is
//     up again by the time it is looked at.
//   - A pin that is held low, or driven high, and is seen to be anything else
//     is let go of at once: something stronger is on it, such as a button to
//     5V that was pressed just then.
//   - Pins 0 and 1 are the cable, and are never touched.
//
// Each line, both ways, ends in `*`, the sum of the bytes before it in two
// digits of hexadecimal, and a new line. Numbers are in hexadecimal. A set of
// pins has bit 0 for pin 0 and bit 14 for A0.
//
//   ?                    who it is: `protobench 1`, and what its converter
//                        reads of the 1.1 V of the chip, which tells how much
//                        its 5V is
//   m pull low high      which pins may be pulled up, held low and driven high
//   r                    lets go of all: which have a way to 5V
//   p nn                 pulls one up: which have a way to 5V, how long it
//                        took to go up in halves of a microsecond, ffff for
//                        never, which are high, and the six analog inputs
//   s nn                 holds one low and pulls the others up: the same
//                        with 0 for the time, or no more than which have a
//                        way to 5V when it was not held, or had to be let go
//   h nn                 drives one high, for three seconds at most: the same
//
// What is wrong with a line is answered with `!` and a word.
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o selftest.elf selftest.c
// avr-objcopy -O ihex selftest.elf selftest.hex

#include <avr/io.h>
#include <util/atomic.h>
#include <util/delay.h>

typedef unsigned char byte;
typedef unsigned long pins;

#define COUNT 20
// All but those of the cable.
#define ALL 0xffffcUL
#define SETTLE_MS 10
// Tenths of a second.
#define PATIENCE 2
#define SHINE 30

static pins may_pull, may_low, may_high;
// The pin that is driven, as a set of one, and whether it is up or down. None
// once something was stronger than it.
static pins held;
static byte is_up;
static byte sum;

// Ports D, B and C, as the pins are numbered.
static void ddr(pins set) {
    DDRD = (DDRD & 3) | (byte)(set & 0xfc);
    DDRB = (set >> 8) & 0x3f;
    DDRC = (set >> 14) & 0x3f;
}

static void port(pins set) {
    PORTD = (PORTD & 3) | (byte)(set & 0xfc);
    PORTB = (set >> 8) & 0x3f;
    PORTC = (set >> 14) & 0x3f;
}

static pins levels(void) {
    byte d = PIND, b = PINB & 0x3f, c = PINC & 0x3f;
    return ((pins)(d & 0xfc)) | (pins)b << 8 | (pins)c << 14;
}

static void let_go(void) {
    // Never from held low to pulled up, nor the other way, by way of driven.
    held = 0;
    ddr(0);
    port(0);
}

// Lets go of a pin that is not as it is driven.
static void guard(void) {
    if (!held) return;
    byte is_high = (levels() & held) != 0;
    if (is_high != is_up) let_go();
}

// Drives a pin, with the pull-ups of others, for as long as they need to rest.
// Answers whether nothing was stronger.
static byte drive(pins one, byte up, pins others) {
    is_up = up;
    port(up ? one : others & ~one);
    ddr(one);
    // An input is seen two cycles late.
    _delay_us(1);
    held = one;
    for (unsigned left = SETTLE_MS * 100; left && held; left--) {
        _delay_us(10);
        guard();
    }
    return held != 0;
}

// The sum starts again after each line.
static void put(char c) {
    while (!(UCSR0A & 1 << UDRE0)) guard();
    UDR0 = c;
    sum += c;
}

static void put_text(const char *text) {
    while (*text) put(*text++);
}

static void put_digits(pins number, byte digits) {
    while (digits--) {
        byte digit = (number >> (4 * digits)) & 15;
        put(digit < 10 ? '0' + digit : 'a' + digit - 10);
    }
}

static void put_more(pins number, byte digits) {
    put(' ');
    put_digits(number, digits);
}

static void put_end(void) {
    byte all = sum;
    put('*');
    put_digits(all, 2);
    put('\n');
    sum = 0;
}

static unsigned convert(byte input) {
    ADMUX = 1 << REFS0 | input;
    // What it held of the last input is gone after the first.
    for (byte turn = 0; turn < 2; turn++) {
        ADCSRA |= 1 << ADSC;
        while (ADCSRA & 1 << ADSC) guard();
    }
    return ADC;
}

static void put_seen(void) {
    put_more(levels(), 5);
    for (byte input = 0; input < 6; input++) put_more(convert(input), 3);
}

// Lets go of all, puts them low for a cycle, four times over, and says which
// came back up: those have a way to 5V. Each starts the step from low. What a
// large resistor keeps behind it is shared out a little more at each turn.
static pins feel(void) {
    let_go();
    byte rest = DDRD & 3;
    byte d = (may_low & 0xfc) | rest;
    byte b = (may_low >> 8) & 0x3f, c = (may_low >> 14) & 0x3f;
    for (byte turn = 0; turn < 4; turn++) {
        ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
            DDRD = d;
            DDRD = rest;
            DDRB = b;
            DDRB = 0;
            DDRC = c;
            DDRC = 0;
        }
        _delay_us(10);
    }
    return levels() & may_low;
}

static void pull(byte n) {
    pins up = feel(), one = 1UL << n;
    unsigned took = 0xffff;
    TCNT1 = 0;
    TIFR1 = 1 << OCF1A;
    OCR1A = SETTLE_MS * 2000U;
    port(one);
    while (!(TIFR1 & 1 << OCF1A)) {
        if (levels() & one) {
            took = TCNT1;
            break;
        }
    }
    _delay_ms(SETTLE_MS);
    put('p');
    put_more(n, 2);
    put_more(up, 5);
    put_more(took, 4);
    put_seen();
    put_end();
}

// Drives one, and tells what the others make of it.
static void push(byte n, byte up, pins others) {
    pins before = feel(), one = 1UL << n;
    // High, it may well have a way to 5V.
    byte is_held = (up || !(before & one)) && drive(one, up, others);
    put(up ? 'h' : 's');
    put_more(n, 2);
    put_more(before, 5);
    if (is_held) {
        put_more(0, 4);
        put_seen();
    }
    put_end();
}

static char line[32];
static byte length;

// Reads a number at `*at`, past the space before it. More than its digits, or
// none, is no number.
static byte number(byte *at, byte digits, pins *into) {
    *into = 0;
    if (line[(*at)++] != ' ') return 0;
    while (digits--) {
        char c = line[(*at)++];
        byte digit;
        if (c >= '0' && c <= '9') digit = c - '0';
        else if (c >= 'a' && c <= 'f') digit = c - 'a' + 10;
        else return 0;
        *into = *into << 4 | digit;
    }
    return 1;
}

static void wrong(const char *what) {
    put('!');
    put_text(what);
    put_end();
}

// The line, without its end, is whole and as it was sent.
static byte is_whole(void) {
    if (length < 4 || line[length - 3] != '*') return 0;
    byte all = 0;
    for (byte i = 0; i < length - 3; i++) all += line[i];
    pins said;
    byte at = length - 3;
    line[at] = ' ';
    byte is_right = number(&at, 2, &said) && said == all;
    length -= 3;
    line[length] = 0;
    return is_right;
}

// Does what the line asks, and answers for how long it may stay so, in tenths
// of a second.
static byte obey(void) {
    byte at = 1;
    pins n, set[3];
    if (!is_whole()) {
        let_go();
        wrong("sum");
        return PATIENCE;
    }
    switch (line[0]) {
    case '?':
        let_go();
        put_text("protobench 1");
        // The 1.1 V takes a while to be felt.
        ADMUX = 1 << REFS0 | 14;
        _delay_ms(5);
        put_more(convert(14), 3);
        put_end();
        return PATIENCE;
    case 'm':
        for (byte i = 0; i < 3; i++) {
            if (!number(&at, 5, &set[i])) {
                wrong("line");
                return PATIENCE;
            }
        }
        let_go();
        may_pull = set[0] & ALL;
        may_low = set[1] & ALL;
        may_high = set[2] & ALL;
        put('m');
        put_end();
        return PATIENCE;
    case 'r':
        n = feel();
        put('r');
        put_more(n, 5);
        put_end();
        return PATIENCE;
    case 'p':
    case 's':
    case 'h':
        if (!number(&at, 2, &n)) {
            wrong("line");
            return PATIENCE;
        }
        if (n >= COUNT
            || !((line[0] == 'p' ? may_pull : line[0] == 's' ? may_low : may_high) >> n & 1)) {
            wrong("pin");
            return PATIENCE;
        }
        if (line[0] == 'p') pull(n);
        else if (line[0] == 's') push(n, 0, may_pull);
        else {
            push(n, 1, 0);
            return SHINE;
        }
        return PATIENCE;
    default:
        wrong("line");
        return PATIENCE;
    }
}

int main(void) {
    byte left = 0;
    let_go();
    // 115200 bits a second, as the bootloader.
    UBRR0 = 16;
    UCSR0A = 1 << U2X0;
    UCSR0C = 3 << UCSZ00;
    UCSR0B = 1 << RXEN0 | 1 << TXEN0;
    ADCSRA = 1 << ADEN | 7;
    // Timer 1 counts halves of a microsecond.
    TCCR1B = 1 << CS11;
    for (;;) {
        // A tenth of a second, in four.
        TCNT1 = 0;
        TIFR1 = 1 << OCF1A;
        OCR1A = 50000U;
        byte quarters = 4;
        while (!(UCSR0A & 1 << RXC0)) {
            guard();
            if (!(TIFR1 & 1 << OCF1A)) continue;
            TIFR1 = 1 << OCF1A;
            TCNT1 = 0;
            if (--quarters) continue;
            quarters = 4;
            if (left && !--left) let_go();
        }
        char c = UDR0;
        if (c == '\n' || c == '\r') {
            if (length) left = obey();
            length = 0;
        } else if (length < sizeof line - 1) {
            line[length++] = c;
        } else {
            // No line is this long: what follows does not make it one.
            line[0] = 0;
        }
    }
}
