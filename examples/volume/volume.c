// A volume knob: each click of the encoder takes the level one up or one
// down, from 0 to 4, shown on four lights, and pressing it takes it to
// nothing. It says the level on the serial port too.
//
// An encoder does not say where it is, only that it moved. Its two wires,
// CLK and DT, go down and up one after the other, CLK first when it turns
// clockwise. So each change of either is a quarter of a click, and what the
// two were and what they are now says which way. A contact that bounces goes
// a quarter on and a quarter back, and adds up to nothing.
//
//   2    CLK of the encoder
//   3    DT
//   4    SW, its button, to ground: read with the pin's own pull-up
//   8 to 11   LEDs
//   1    what it says, to the USB cable, at 9600 baud
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o volume.elf volume.c
// avr-objcopy -O ihex volume.elf volume.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

#define SW (1 << PD4)

// Quarters of a click it went since the last whole one, clockwise.
static volatile signed char quarters;
static volatile unsigned char ticked;

// Which way a change is. The two wires as a number, DT then CLK, go
// 3, 2, 0, 1 and 3 again clockwise: here, what was, then what is.
static const signed char way[16] = {
    0, 1, -1, 0,
    -1, 0, 0, 1,
    1, 0, 0, -1,
    0, -1, 1, 0,
};

// CLK or DT changed.
ISR(PCINT2_vect) {
    static unsigned char was = 3;
    unsigned char is = PIND >> PD2 & 3;
    quarters += way[was << 2 | is];
    was = is;
}

// Timer 0 went around: 1.024 ms have passed.
ISR(TIMER0_OVF_vect) { ticked = 1; }

static void say(unsigned char level) {
    const char text[] = {'0' + level, '\r', '\n'};
    for (unsigned char n = 0; n < sizeof text; n++) {
        while (!(UCSR0A & 1 << UDRE0));
        UDR0 = text[n];
    }
}

int main(void) {
    DDRB = 0x0f;
    // The button has nothing to pull it up but the pin itself. The module
    // pulls CLK and DT up.
    PORTD = SW;
    // 9600 baud: 16 MHz / (16 × 104).
    UBRR0 = 103;
    UCSR0B = 1 << TXEN0;
    // Timer 0 counts to 256 every 1.024 ms and says so.
    TCCR0B = 1 << CS01 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    // A change of pin 2 or 3 interrupts.
    PCMSK2 = 1 << PCINT18 | 1 << PCINT19;
    PCICR = 1 << PCIE2;
    sei();

    unsigned char level = 0, shown = 0xff, held = 0;
    for (;;) {
        // Four quarters the same way are a click.
        cli();
        signed char went = quarters / 4;
        quarters -= went * 4;
        sei();
        // No further than its ends, however far the knob goes.
        signed char next = level + went;
        level = next < 0 ? 0 : next > 4 ? 4 : next;

        if (ticked) {
            ticked = 0;
            // Down for 20 ms in a row: it is pressed, and no bounce.
            if (PIND & SW) {
                held = 0;
            } else if (held < 20 && ++held == 20) {
                level = 0;
            }
        }

        if (level != shown) {
            shown = level;
            // As many lights as the level, from pin 8.
            PORTB = (1 << level) - 1;
            say(level);
        }

        cli();
        if (!ticked && quarters > -4 && quarters < 4) {
            sleep_enable();
            // Nothing interrupts between these two: it cannot miss one.
            sei();
            sleep_cpu();
            sleep_disable();
        }
        sei();
    }
}
