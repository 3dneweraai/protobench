// A plotter: what a knob does, drawn as a line that runs across a small
// display of dots, with the voltage in numbers above it. The display shines
// by itself, and takes two wires: its chip, an SSD1306, hears I²C.
//
// It keeps no letters. A byte sent to it is eight dots, one above the other,
// so a letter is five bytes side by side, and the program brings its own.
//
//   A0   the knob, between ground and 5 V
//   A4   SDA of the display
//   A5   SCL of the display
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o plotter.elf plotter.c
// avr-objcopy -O ihex plotter.elf plotter.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

#define ADDRESS 0x3c
// What comes after the address says what the rest is.
#define COMMANDS 0x00
#define PICTURE 0x40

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

// One talk starts: who, and what the bytes after it are. If nobody answers,
// the bytes go nowhere and the program goes on.
static void talk(unsigned char what) {
    bus(1 << TWSTA);
    send(ADDRESS << 1);
    send(what);
}

static void done(void) {
    TWCR = 1 << TWINT | 1 << TWSTO | 1 << TWEN;
    while (TWCR & 1 << TWSTO);
}

static void commands(const unsigned char *list, unsigned char count) {
    talk(COMMANDS);
    while (count--) send(*list++);
    done();
}

// Where the next bytes of the picture go: from one column to another, and
// from one band of eight rows to another. They fill it column by column.
static void window(unsigned char left, unsigned char right, unsigned char top, unsigned char bottom) {
    const unsigned char list[6] = {0x21, left, right, 0x22, top, bottom};
    commands(list, 6);
}

static void begin(void) {
    static const unsigned char list[] = {
        0xae,       // off, while it is set up
        0xd5, 0x80, // its clock, as it comes
        0xa8, 0x3f, // 64 rows
        0xd3, 0x00, // none of them shifted
        0x40,       // the first row is the first
        0x8d, 0x14, // it makes its own high voltage
        0x20, 0x01, // bytes go down a column, then to the next
        0xa1, 0xc8, // the way up it is on its module
        0xda, 0x12, // how its rows are wired
        0x81, 0xcf, // bright
        0xd9, 0xf1, 0xdb, 0x40,
        0xa4, 0xa6, // what is in its memory, lit on dark
    };
    commands(list, sizeof list);
    // Its memory comes with whatever was in it: all dark first, then on.
    window(0, 127, 0, 7);
    talk(PICTURE);
    for (unsigned n = 0; n < 1024; n++) send(0);
    done();
    const unsigned char on = 0xaf;
    commands(&on, 1);
}

// Five columns of seven dots for each character it writes: the lowest bit is
// the top row.
static const unsigned char LETTERS[][5] = {
    {0x3e, 0x51, 0x49, 0x45, 0x3e}, {0x00, 0x42, 0x7f, 0x40, 0x00}, {0x42, 0x61, 0x51, 0x49, 0x46},
    {0x21, 0x41, 0x45, 0x4b, 0x31}, {0x18, 0x14, 0x12, 0x7f, 0x10}, {0x27, 0x45, 0x45, 0x45, 0x39},
    {0x3c, 0x4a, 0x49, 0x49, 0x30}, {0x01, 0x71, 0x09, 0x05, 0x03}, {0x36, 0x49, 0x49, 0x49, 0x36},
    {0x06, 0x49, 0x49, 0x29, 0x1e}, {0x00, 0x60, 0x60, 0x00, 0x00}, {0x1f, 0x20, 0x40, 0x20, 0x1f},
    {0x7e, 0x11, 0x11, 0x11, 0x7e}, {0x00, 0x00, 0x00, 0x00, 0x00},
};
enum { DOT = 10, V, A, SPACE };

// Writes on the top band, from a column on: each character and a column of
// nothing after it.
static void write(unsigned char column, const unsigned char *text, unsigned char count) {
    window(column, column + count * 6 - 1, 0, 0);
    talk(PICTURE);
    while (count--) {
        const unsigned char *letter = LETTERS[*text++];
        for (unsigned char n = 0; n < 5; n++) send(letter[n]);
        send(0);
    }
    done();
}

static unsigned read(unsigned char pin) {
    ADMUX = 1 << REFS0 | pin;
    ADCSRA |= 1 << ADSC;
    while (ADCSRA & 1 << ADSC);
    return ADC;
}

// The line is drawn on the 48 rows under the text: row 63 is 0 V, row 16 is 5 V.
static unsigned char row(unsigned raw) { return 63 - (unsigned long)raw * 47 / 1023; }

// One column of the line, from the row it was at to the row it is at, and
// three dark columns ahead of it, which wipe what the last pass left.
static void plot(unsigned char column, unsigned char from, unsigned char to) {
    unsigned char right = column < 124 ? column + 3 : 127;
    if (from > to) {
        unsigned char swap = from;
        from = to;
        to = swap;
    }
    window(column, right, 2, 7);
    talk(PICTURE);
    for (unsigned char band = 2; band < 8; band++) {
        unsigned char dots = 0;
        for (unsigned char bit = 0; bit < 8; bit++) {
            unsigned char at = band * 8 + bit;
            if (at >= from && at <= to) dots |= 1 << bit;
        }
        send(dots);
    }
    for (unsigned char n = (right - column) * 6; n; n--) send(0);
    done();
}

static void show(unsigned raw) {
    // In hundredths of a volt, as "A0 2.47 V".
    unsigned volts = ((unsigned long)raw * 500 + 511) / 1023;
    const unsigned char text[9] = {A, 0, SPACE, volts / 100, DOT, volts / 10 % 10, volts % 10, SPACE, V};
    write(0, text, 9);
}

int main(void) {
    ADCSRA = 1 << ADEN | 7;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    // The bus at 400 kHz, which this display takes: 16 MHz / (16 + 2 × 12).
    TWBR = 12;
    sei();
    // The display needs a moment after power comes.
    wait(20);
    begin();

    unsigned shown = 0xffff;
    unsigned char column = 0;
    unsigned char last = row(read(0));
    for (;;) {
        unsigned raw = read(0);
        unsigned char now = row(raw);
        plot(column, last, now);
        last = now;
        column = (column + 1) & 127;
        if (column % 8 == 1 && raw != shown) show(shown = raw);
        wait(10);
    }
}
