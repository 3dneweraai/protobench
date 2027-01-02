// A tray that stays level: a servo turns it back by as much as its base is
// tilted, as a motion sensor on the base tells. The sensor is an MPU6050, and
// what it feels of its weight says where down is, but any push throws it off;
// how fast it turns says at once where it went, but adds up what it is out by.
// Together they tell the angle.
//
//   D9   signal of the servo that holds the tray
//   A4   SDA of the sensor
//   A5   SCL of the sensor
//
// avr-gcc -mmcu=atmega328p -DF_CPU=16000000UL -Os -o level.elf level.c -lm
// avr-objcopy -O ihex level.elf level.hex

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>
#include <math.h>

#define SENSOR 0x68
// Its registers: the first of what it feels, and what wakes it.
#define SAMPLES 0x3b
#define POWER 0x6b

// From one pulse of the servo to the next, in seconds, and in counts of
// timer 1, which are of half a microsecond.
#define PERIOD 0.02
#define COUNTS 40000

static volatile unsigned char began;

// Timer 1 went around: a pulse of the servo begins.
ISR(TIMER1_OVF_vect) { began = 1; }

// The bus is done with what it was told. The flag stays up, which is what
// keeps the bus waiting for the next thing; it only stops interrupting.
ISR(TWI_vect) { TWCR = 1 << TWEN; }

// Sleeps until the next pulse.
static void next(void) {
    cli();
    while (!began) {
        sleep_enable();
        // Nothing interrupts between these two: it cannot miss the pulse.
        sei();
        sleep_cpu();
        sleep_disable();
        cli();
    }
    began = 0;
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

static void set(unsigned char which, unsigned char byte) {
    bus(1 << TWSTA);
    send(SENSOR << 1);
    send(which);
    send(byte);
    stop();
}

// Reads the seven numbers of a sample: the force along X, Y and Z, how warm it
// is, and the turning about X, Y and Z. If nobody answers it says so.
static unsigned char feel(int *numbers) {
    bus(1 << TWSTA);
    send(SENSOR << 1);
    send(SAMPLES);
    bus(1 << TWSTA);
    send(SENSOR << 1 | 1);
    if ((TWSR & 0xf8) != 0x40) {
        stop();
        return 0;
    }
    for (unsigned char n = 0; n < 7; n++) {
        bus(1 << TWEA);
        unsigned high = TWDR;
        // The last one is refused, which is how the sensor knows it is over.
        bus(n < 6 ? 1 << TWEA : 0);
        numbers[n] = high << 8 | TWDR;
    }
    stop();
    return 1;
}

int main(void) {
    DDRB = 1 << PB1;
    // Timer 1 counts to 40,000 every 20 ms, and D9 is high until OCR1A. The
    // chip takes ICR1 only once it is what the timer counts to.
    TCCR1A = 1 << WGM11;
    TCCR1B = 1 << WGM13 | 1 << WGM12 | 1 << CS11;
    ICR1 = COUNTS - 1;
    TIMSK1 = 1 << TOIE1;
    // The bus at 400 kHz: 16 MHz / (16 + 2 × 12).
    TWBR = 12;
    sei();

    float angle = 0;
    // Not known yet, or not any more.
    unsigned char knows = 0;
    for (;;) {
        next();
        int felt[7];
        if (!feel(felt)) {
            // With no one to tell it, it lets the servo go.
            TCCR1A = 1 << WGM11;
            knows = 0;
            continue;
        }
        if (!felt[0] && !felt[1] && !felt[2]) {
            // Nothing weighs nothing: it is asleep, as it starts.
            set(POWER, 0);
            knows = 0;
            continue;
        }
        float down = atan2(felt[1], felt[2]) * (180 / M_PI);
        // 131 is one degree a second.
        if (knows) {
            angle = 0.95 * (angle + felt[4] / 131.0 * PERIOD) + 0.05 * down;
        } else {
            angle = down;
            knows = 1;
        }
        // The middle of the servo is 90°, and it goes that far to each side:
        // from 0.5 to 2.5 ms.
        float tray = 90 - angle;
        if (tray < 0) tray = 0;
        if (tray > 180) tray = 180;
        OCR1A = 1000 + tray * (4000 / 180.0);
        TCCR1A = 1 << COM1A1 | 1 << WGM11;
    }
}
