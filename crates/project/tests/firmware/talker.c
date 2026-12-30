// Speaks on every bus the analyzer reads, over and over, for its tests.
//
//   1          "ok\n" at 115200 baud
//   2          1-Wire: a reset, 0xCC and 0x44, to nobody
//   4          a serial line made by hand, at 9600 baud: 0xF0 and 0xF0, and
//              then 0x55 with no stop bit
//   9          a servo: 1.5 ms, and after five of them 1 ms, every 20 ms
//   10 to 13   SPI in each of its four modes, 0xA5 and 0x0F
//   A4, A5     I²C at 100 kHz: 0x08 to 0x27, and then 0x3C is asked for
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o talker.elf talker.c
// avr-objcopy -O ihex talker.elf talker.hex

#include <avr/io.h>
#include <util/delay.h>

static void say(char byte) {
    while (!(UCSR0A & 1 << UDRE0));
    UDR0 = byte;
}

// One bit on 1-Wire: held low for short is a 1.
static void slot(unsigned char one) {
    DDRD |= 1 << PD2;
    if (one) {
        _delay_us(6);
        DDRD &= ~(1 << PD2);
        _delay_us(64);
    } else {
        _delay_us(60);
        DDRD &= ~(1 << PD2);
        _delay_us(10);
    }
}

static void wire(unsigned char byte) {
    for (unsigned char n = 0; n < 8; n++) slot(byte >> n & 1);
}

static void level(unsigned char high) {
    if (high) PORTD |= 1 << PD4;
    else PORTD &= ~(1 << PD4);
    _delay_us(103);
}

static void by_hand(unsigned char byte, unsigned char stop) {
    level(0);
    for (unsigned char n = 0; n < 8; n++) level(byte >> n & 1);
    level(stop);
    level(1);
    level(1);
}

static void spi(unsigned char byte) {
    SPDR = byte;
    while (!(SPSR & 1 << SPIF));
}

static void twi(unsigned char how) {
    TWCR = 1 << TWINT | 1 << TWEN | how;
    while (!(TWCR & 1 << TWINT));
}

static void stop(void) {
    TWCR = 1 << TWINT | 1 << TWEN | 1 << TWSTO;
    while (TWCR & 1 << TWSTO);
}

int main(void) {
    PORTB = 1 << PB2;
    DDRB = 1 << PB1 | 1 << PB2 | 1 << PB3 | 1 << PB5;
    PORTD = 1 << PD4;
    DDRD = 1 << PD4;

    // 16 MHz by 8 by 17: 117647, two in a hundred over 115200.
    UCSR0A = 1 << U2X0;
    UBRR0 = 16;
    UCSR0B = 1 << TXEN0;

    // Half a microsecond a step, 40000 a turn. ICR1 takes nothing until the
    // timer is in a mode that turns there.
    OCR1A = 2999;
    TCCR1A = 1 << COM1A1 | 1 << WGM11;
    TCCR1B = 1 << WGM13 | 1 << WGM12;
    ICR1 = 39999;
    TCCR1B |= 1 << CS11;

    TWBR = 72;

    for (unsigned char turn = 0;; turn++) {
        if (turn == 5) OCR1A = 1999;

        say('o');
        say('k');
        say('\n');

        DDRD |= 1 << PD2;
        _delay_us(500);
        DDRD &= ~(1 << PD2);
        _delay_us(500);
        wire(0xCC);
        wire(0x44);

        for (unsigned char mode = 0; mode < 4; mode++) {
            // The clock goes to where it rests before anybody is selected.
            SPCR = 1 << SPE | 1 << MSTR | mode << CPHA | 1 << SPR0;
            _delay_us(2);
            PORTB &= ~(1 << PB2);
            spi(0xA5);
            spi(0x0F);
            PORTB |= 1 << PB2;
            _delay_us(2);
        }

        twi(1 << TWSTA);
        TWDR = 0x27 << 1;
        twi(0);
        TWDR = 0x08;
        twi(0);
        stop();
        twi(1 << TWSTA);
        TWDR = 0x3C << 1;
        twi(0);
        stop();

        by_hand(0xF0, 1);
        by_hand(0xF0, 1);
        by_hand(0x55, 0);

        // One round for each turn of the servo.
        while (!(TIFR1 & 1 << TOV1));
        TIFR1 = 1 << TOV1;
    }
}
