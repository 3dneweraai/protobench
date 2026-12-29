// A rainbow that goes around a strip of eight lights, WS2812, the ones
// sold as NeoPixel.
//
// One wire tells all of them. A bit is the wire high and then low, 1.25 µs
// in all: high for 0.4 µs it is a 0, high for 0.8 µs it is a 1. Each light
// keeps the first 24 bits that come, 8 for its green, 8 for its red and 8
// for its blue, and passes the rest on to the next. The wire low for 50 µs
// shows what was sent, and what comes after is for the first light again.
//
// At 16 MHz a tick of the clock is 62.5 ns: a bit is 20 of them, far too
// few for C to be trusted with. So the bits go out in assembly, with every
// tick counted, and with interrupts off, for one of them would stretch a
// bit and the lights would take it for the end.
//
//   6    the wire of the strip, through 470 Ω, which keeps the first light
//        safe from a wire that rings
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o rainbow.elf rainbow.c
// avr-objcopy -O ihex rainbow.elf rainbow.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

#define LIGHTS 8

static volatile unsigned char ticks;

// Timer 0 went around: 16.384 ms have passed.
ISR(TIMER0_OVF_vect) { ticks++; }

// Sends bytes down pin 6, the top bit of each first: 20 ticks a bit, high
// for 5 of them for a 0 and for 13 for a 1. It reads one byte past the
// last, and sends none of it.
static void show(const unsigned char *bytes, unsigned char count) {
    unsigned char high = PORTD | 1 << PD6, low = PORTD & ~(1 << PD6);
    unsigned char next, bit = 8, byte = *bytes++;
    unsigned char kept = SREG;
    cli();
    __asm__ volatile(
        //                               tick  what it does
        "    mov  %[next], %[low]  \n" //      before the first
        "0:  out  %[port], %[high] \n" //  0   up
        "    sbrc %[byte], 7       \n" //  1   for a 1,
        "    mov  %[next], %[high] \n" //  2     it stays up
        "    rjmp .+0              \n" //  3
        "    out  %[port], %[next] \n" //  5   down, for a 0
        "    mov  %[next], %[low]  \n" //  6
        "    dec  %[bit]           \n" //  7
        "    breq 1f               \n" //  8   the byte is over
        "    lsl  %[byte]          \n" //  9   the next bit to the top
        "    rjmp .+0              \n" // 10
        "    nop                   \n" // 12
        "    out  %[port], %[low]  \n" // 13   down, for a 1
        "    rjmp .+0              \n" // 14
        "    rjmp .+0              \n" // 16
        "    rjmp 0b               \n" // 18
        "1:  ldi  %[bit], 8        \n" // 10
        "    ld   %[byte], %a[at]+ \n" // 11   the next byte
        "    out  %[port], %[low]  \n" // 13   down, for a 1
        "    nop                   \n" // 14
        "    dec  %[count]         \n" // 15
        "    rjmp .+0              \n" // 16
        "    brne 0b               \n" // 18
        // `next` is written before the others are read: it shares a register
        // with none of them.
        : [at] "+e"(bytes), [byte] "+r"(byte), [bit] "+d"(bit), [next] "=&r"(next),
          [count] "+r"(count)
        : [port] "I"(_SFR_IO_ADDR(PORTD)), [high] "r"(high), [low] "r"(low));
    SREG = kept;
}

// A color of the rainbow, from 0 to 239 and around: red, green, blue and
// red again, one fading as the next comes. As green, red and blue. The
// three add up to 120 of 255: bright enough, on a third of the current.
static void color(unsigned char hue, unsigned char *grb) {
    unsigned char step = hue % 80, up = step + step / 2, down = 120 - up;
    unsigned char red = 0, green = 0, blue = 0;
    switch (hue / 80) {
    case 0: red = down, green = up; break;
    case 1: green = down, blue = up; break;
    default: blue = down, red = up; break;
    }
    grb[0] = green, grb[1] = red, grb[2] = blue;
}

int main(void) {
    DDRD = 1 << PD6;
    // Timer 0 counts to 256 every 16.384 ms and says so.
    TCCR0B = 1 << CS02 | 1 << CS00;
    TIMSK0 = 1 << TOIE0;
    sei();

    unsigned char turn = 0;
    for (;;) {
        // The whole rainbow along the strip, a little further each time.
        unsigned char grb[LIGHTS * 3];
        for (unsigned char light = 0; light < LIGHTS; light++) {
            color((light * 30 + turn) % 240, &grb[light * 3]);
        }
        show(grb, sizeof grb);
        turn = (turn + 2) % 240;

        // Two ticks to the next: 30 pictures a second, and the wire rests
        // far longer than the 50 µs that show them.
        cli();
        while (ticks < 2) {
            sleep_enable();
            // Nothing interrupts between these two: it cannot miss a tick.
            sei();
            sleep_cpu();
            sleep_disable();
            cli();
        }
        ticks = 0;
        sei();
    }
}
