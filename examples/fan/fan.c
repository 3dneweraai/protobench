// A fan that turns on by itself when it is warm, and a knob that says where it
// blows.
//
//   A0   potentiometer
//   A1   NTC to 5 V, with 10 kΩ to ground: the warmer, the higher
//   3    motor, through a transistor
//   9    servo
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o fan.elf fan.c
// avr-objcopy -O ihex fan.elf fan.hex

#include <avr/io.h>
#include <util/delay.h>

// 30 °C and 28 °C at A1: two of them, so it does not turn on and off at the
// edge.
#define WARM 566
#define COOL 545

static unsigned read(unsigned char pin) {
    ADMUX = 1 << REFS0 | pin;
    ADCSRA |= 1 << ADSC;
    while (ADCSRA & 1 << ADSC);
    return ADC;
}

int main(void) {
    DDRD = 1 << PD3;
    DDRB = 1 << PB1;
    ADCSRA = 1 << ADEN | 7;

    for (;;) {
        // A pulse of 0.5 to 2.5 ms every 20 says where the servo goes.
        unsigned pulse = 50 + read(0) / 5;
        PORTB |= 1 << PB1;
        for (unsigned n = 0; n < pulse; n++) _delay_us(9.6);
        PORTB &= ~(1 << PB1);

        unsigned warmth = read(1);
        if (warmth > WARM) PORTD |= 1 << PD3;
        if (warmth < COOL) PORTD &= ~(1 << PD3);
        _delay_ms(18);
    }
}
