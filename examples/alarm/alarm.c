// An alarm clock: the time and the date on a display, and a buzzer at seven in
// the morning, until a button is pressed. The clock is a DS3231, which goes on
// counting with the board off; it and the display are on the same two wires,
// each with an address of its own.
//
//   D2   SQW of the clock: low from when the alarm goes off
//   D4   button to ground: enough of it
//   D8   buzzer
//   A4   SDA of the clock and of the display
//   A5   SCL of the clock and of the display
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o alarm.elf alarm.c
// avr-objcopy -O ihex alarm.elf alarm.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

// The adapter of the display, a PCF8574, with its three jumpers open, and the
// clock, which has no other.
#define DISPLAY 0x27
#define CLOCK 0x68
// The pins of the adapter: three lines of the display and the light behind it.
// The other four are the upper half of the data.
#define RS 0x01
#define E 0x04
#define LIGHT 0x08

static volatile unsigned ticks;

// Timer 0 went around: 1.024 ms have passed.
ISR(TIMER0_OVF_vect) { ticks++; }

// The bus is done with what it was told. The flag stays up, which is what
// keeps the bus waiting for the next thing; it only stops interrupting.
ISR(TWI_vect) { TWCR = 1 << TWEN; }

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

// Tells the bus what to do next, and sleeps until it is done.
static void bus(unsigned char what) {
    TWCR = what | 1 << TWINT | 1 << TWEN | 1 << TWIE;
    cli();
    while (!(TWCR & 1 << TWINT)) {
        sleep_enable();
        sei();
        sleep_cpu();
        sleep_disable();
        cli();
    }
    sei();
}

static void send(unsigned char byte) {
    TWDR = byte;
    bus(0);
}

static void stop(void) {
    TWCR = 1 << TWINT | 1 << TWSTO | 1 << TWEN;
    while (TWCR & 1 << TWSTO);
}

// Half a byte to the display: it takes what is on its four data lines when E
// falls. If nobody answers, the bytes go nowhere and the program goes on.
static void half(unsigned char half, unsigned char select) {
    unsigned char pins = half << 4 | select | LIGHT;
    bus(1 << TWSTA);
    send(DISPLAY << 1);
    send(pins | E);
    send(pins);
    stop();
}

// The display needs 37 µs for each of these. Sending the next one takes
// longer than that.
static void command(unsigned char byte) {
    half(byte >> 4, 0);
    half(byte & 15, 0);
}

static void write(unsigned char byte) {
    half(byte >> 4, RS);
    half(byte & 15, RS);
}

static void print(const char *text) {
    while (*text) write(*text++);
}

static void begin(void) {
    // It starts taking whole bytes, and may have been left taking halves:
    // three times this, with these waits, gets it listening either way. Then
    // halves it is.
    wait(50);
    half(3, 0);
    wait(6);
    half(3, 0);
    wait(6);
    half(3, 0);
    wait(2);
    half(2, 0);
    // Two lines; on, with no cursor; clear, which takes 1.52 ms; left to right.
    command(0x28);
    command(0x0c);
    command(0x01);
    wait(3);
    command(0x06);
}

// Writes registers of the clock, one after the other from this one on.
static void set(unsigned char from, const unsigned char *bytes, unsigned char count) {
    bus(1 << TWSTA);
    send(CLOCK << 1);
    send(from);
    while (count--) send(*bytes++);
    stop();
}

// Reads them. The clock answers with the time as it was when it was asked: a
// second that passes half way does not mix two times. If nobody answers there is
// nothing to read, and it says so.
static unsigned char get(unsigned char from, unsigned char *bytes, unsigned char count) {
    bus(1 << TWSTA);
    send(CLOCK << 1);
    send(from);
    bus(1 << TWSTA);
    send(CLOCK << 1 | 1);
    if ((TWSR & 0xf8) != 0x40) {
        stop();
        return 0;
    }
    while (count--) {
        // The last one is refused, which is how the clock knows it is over.
        bus(count ? 1 << TWEA : 0);
        *bytes++ = TWDR;
    }
    stop();
    return 1;
}

// Its numbers have a decimal digit in each half.
static void digits(unsigned char byte) {
    write('0' + (byte >> 4));
    write('0' + (byte & 15));
}

#define STATUS 0x0f
// Bits of it: the clock had stopped, and the first alarm went off.
#define STOPPED 0x80
#define RANG 0x01

static void show(const unsigned char *now, unsigned char status) {
    command(0x80 | 4);
    digits(now[2] & 0x3f);
    write(':');
    digits(now[1]);
    write(':');
    digits(now[0]);
    command(0x80 | 0x40 | 1);
    if (status & STOPPED) {
        // With no battery it forgot the time, and says so.
        print("Set the clock ");
    } else if (status & RANG) {
        print(" Good morning! ");
    } else {
        print("  20");
        digits(now[6]);
        write('-');
        digits(now[5] & 0x1f);
        write('-');
        digits(now[4]);
        print("  ");
    }
}

int main(void) {
    DDRB = 1 << PB0;
    PORTD = 1 << PD2 | 1 << PD4;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    // The bus at 100 kHz: 16 MHz / (16 + 2 × 72).
    TWBR = 72;
    sei();
    begin();

    // The first alarm, at 07:00:00 of any day, and SQW to tell of it.
    static const unsigned char alarm[4] = {0x00, 0x00, 0x07, 0x80};
    static const unsigned char control = 0x05;
    set(0x07, alarm, 4);
    set(0x0e, &control, 1);

    unsigned char shown = 0xff, told = 0xff;
    for (;;) {
        unsigned char now[7], status;
        if (!get(0, now, 7) || !get(STATUS, &status, 1)) {
            PORTB &= ~(1 << PB0);
            command(0x80 | 0x40 | 1);
            print("   No clock   ");
            shown = 0xff;
            wait(50);
            continue;
        }
        if (!(PIND & 1 << PD4) && status & RANG) {
            // Written as a zero, a flag goes out; the others are left alone.
            status &= ~RANG;
            set(STATUS, &status, 1);
        }
        if (PIND & 1 << PD2) {
            PORTB &= ~(1 << PB0);
        } else {
            PORTB |= 1 << PB0;
        }
        if (now[0] != shown || status != told) {
            shown = now[0];
            told = status;
            show(now, status);
        }
        wait(50);
    }
}
