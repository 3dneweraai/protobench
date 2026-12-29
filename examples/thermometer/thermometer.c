// A thermometer: how warm it is, in numbers and as a bar, on a display of two
// lines that takes two wires. The display has an adapter on its back that
// hears I²C, and the chip has a part that speaks it by itself: the program
// hands it a byte and sleeps until it says the byte went.
//
//   A0   NTC to 5 V, with 10 kΩ to ground: the warmer, the higher
//   A4   SDA of the display
//   A5   SCL of the display
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o thermometer.elf thermometer.c -lm
// avr-objcopy -O ihex thermometer.elf thermometer.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>
#include <math.h>

// The adapter, a PCF8574, with its three jumpers open.
#define ADDRESS 0x27
// Its pins: three lines of the display and the light behind it. The other
// four are the upper half of the data.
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

// Half a byte to the display: it takes what is on its four data lines when E
// falls. One talk on the bus: START, who, E up, E down, STOP. If nobody
// answers, the bytes go nowhere and the program goes on.
static void half(unsigned char half, unsigned char select) {
    unsigned char pins = half << 4 | select | LIGHT;
    bus(1 << TWSTA);
    send(ADDRESS << 1);
    send(pins | E);
    send(pins);
    TWCR = 1 << TWINT | 1 << TWSTO | 1 << TWEN;
    while (TWCR & 1 << TWSTO);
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

// A character of its own, of the eight the display lets a program draw: each
// row is five dots.
static void draw(unsigned char which, const unsigned char rows[8]) {
    command(0x40 | which << 3);
    for (unsigned char row = 0; row < 8; row++) write(rows[row]);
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

    static const unsigned char thermometer[8] = {0x04, 0x0a, 0x0a, 0x0a, 0x0e, 0x1f, 0x1f, 0x0e};
    draw(0, thermometer);
    // A place of the bar with one to four of its five columns full.
    for (unsigned char full = 1; full < 5; full++) {
        unsigned char columns = 0x1f << (5 - full) & 0x1f;
        const unsigned char rows[8] = {columns, columns, columns, columns, columns, columns, columns, 0};
        draw(full, rows);
    }
}

static unsigned read(unsigned char pin) {
    ADMUX = 1 << REFS0 | pin;
    ADCSRA |= 1 << ADSC;
    while (ADCSRA & 1 << ADSC);
    return ADC;
}

// Tenths of a degree, from what the NTC lets through: 10 kΩ at 25 °C, with a
// B of 3950 K.
static int warmth(void) {
    unsigned raw = read(0);
    if (raw < 1) raw = 1;
    if (raw > 1022) raw = 1022;
    float ohms = 10000.0 * (1023 - raw) / raw;
    float kelvin = 1 / (1 / 298.15 + log(ohms / 10000) / 3950);
    return lround((kelvin - 273.15) * 10);
}

static void show(int tenths) {
    // First line: the drawing, and the number with its sign, as "-12.5°C".
    char number[6] = "     ";
    unsigned left = tenths < 0 ? -tenths : tenths;
    number[5] = '0' + left % 10;
    left /= 10;
    signed char at = 3;
    do {
        number[at--] = '0' + left % 10;
        left /= 10;
    } while (left);
    if (tenths < 0) number[at] = '-';
    number[4] = '.';
    command(0x80 | 3);
    write(0);
    for (unsigned char n = 0; n < 6; n++) write(number[n]);
    // The display has its own table of characters: 0xDF is the degree sign.
    write(0xdf);
    write('C');

    // Second line: a bar from 0 to 40 °C, each column of dots half a degree.
    int columns = tenths / 5;
    if (columns < 0) columns = 0;
    if (columns > 80) columns = 80;
    command(0x80 | 0x40);
    for (unsigned char place = 0; place < 16; place++) {
        int full = columns - place * 5;
        // 0xFF is a place all dark.
        write(full >= 5 ? 0xff : full <= 0 ? ' ' : full);
    }
}

int main(void) {
    ADCSRA = 1 << ADEN | 7;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    // The bus at 100 kHz: 16 MHz / (16 + 2 × 72).
    TWBR = 72;
    sei();
    begin();

    int shown = -32768;
    for (;;) {
        int tenths = warmth();
        if (tenths != shown) show(shown = tenths);
        wait(200);
    }
}
