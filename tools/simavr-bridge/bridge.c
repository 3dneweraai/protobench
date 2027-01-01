/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Runs an ATmega328P or an ATmega2560 in simavr for a client on stdin and
 * stdout.
 *
 * A program of its own, under the GPL because simavr is: Protobench starts it
 * and exchanges plain numbers with it, and links nothing from here.
 *
 * Little endian throughout. Once, at the start:
 *   "PBS4", the chip in 16 characters, zeros after its name, u32 clock in
 *   Hz, u32 supply in mV, u32 program size in bytes, the program
 * Then, any number of times:
 *   request: u64 cycle to run to, u8 levels on each of the ports,
 *            u8 the serial port a byte comes in on, from 1, or zero, u8 that
 *            byte, u8 the analog input a voltage comes to, or zero: 1 to 16
 *            for ADC0 to ADC15, 17 for AIN0, 18 for AIN1; u16 that voltage in
 *            mV
 *   reply:   u64 cycle reached, u8 the DDR of each of the ports, u8 the PORT
 *            of each, u8 status, u8 the byte a serial port sent, or zero
 *
 * The ports are always the eleven of an ATmega2560, A to H and J to L. Those
 * a chip has not are zero.
 *
 * Bit 0 of the status says simavr crashed or finished, and the three bits after
 * it which serial port sent a byte, from 1, or zero.
 *
 * It stops after the first instruction that changes a DDR or a PORT, that
 * gives a serial port a byte to send, or that ends at or after the cycle
 * asked for. That last one may end past it.
 *
 * simavr has no wave on TXD and reads none on RXD: it tells of a byte when
 * UDRn is written, and takes one whole.
 *
 * On the chip's I2C bus there is a memory of four bytes at address 0x52, for
 * the tests of the two-wire interface. A START points it at its first byte.
 * It takes the bytes written to it, one after the other, and refuses a fifth;
 * read, it gives them back in the same order, and around.
 *
 * On the SPI there is a slave, which simavr only knows byte by byte: it
 * answers 0x5a to the first byte, and to each of the others five times its
 * last answer, plus the byte it was sent with it, plus one.
 *
 * AVCC is the supply, and AREF has nothing on it. simavr 1.6 then measures
 * against 3.3 V, where the chip has nothing to measure against.
 *
 * A reset by the watchdog starts the program again inside simavr, and the
 * EEPROM keeps what it had.
 */
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <simavr/avr_acomp.h>
#include <simavr/avr_adc.h>
#include <simavr/avr_ioport.h>
#include <simavr/avr_uart.h>
#include <simavr/avr_twi.h>
#include <simavr/avr_spi.h>
#include <simavr/sim_avr.h>

/* The ports, by their letters, where PINx is, with DDRx and PORTx after it,
 * and the pins there are. The same for both chips, but that one has only
 * three of them, and there port C has a pin less. */
enum { PORTS = 11, SERIALS = 4 };
static const char letters[PORTS] = "ABCDEFGHJKL";
static const uint16_t places[PORTS] = {0x20,  0x23,  0x26,  0x29,  0x2c, 0x2f,
                                       0x32, 0x100, 0x103, 0x106, 0x109};
static uint8_t has[PORTS] = {0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x3f, 0xff, 0xff, 0xff, 0xff};

/* stdout belongs to the protocol. */
static void log_to_stderr(avr_t *avr, const int level, const char *format, va_list args) {
    (void)avr;
    if (level <= LOG_WARNING) vfprintf(stderr, format, args);
}

static int take(void *into, size_t size) { return fread(into, 1, size, stdin) == size; }

/* The levels outside, as the client last gave them. simavr would read an output
 * back as it was written, even if something stronger holds the pin. */
static uint8_t pins[PORTS];

static uint8_t read_pins(avr_t *avr, avr_io_addr_t address, void *param) {
    (void)avr, (void)address;
    return *(uint8_t *)param;
}

/* Asleep, simavr would wait for the clock on the wall to catch up. */
static void sleep_at_once(avr_t *avr, avr_cycle_count_t cycles) { (void)avr, (void)cycles; }

/* Going to sleep, simavr goes on to the next thing it has to do, however far.
 * This gives it one to do at the cycle asked for. */
static avr_cycle_count_t no_further(avr_t *avr, avr_cycle_count_t when, void *param) {
    (void)avr, (void)when, (void)param;
    return 0;
}

/* Gives simavr that thing to do just before the cycle `until`.
 *
 * Or sooner, when it sleeps: a reset by the watchdog is only made the next
 * time simavr is run, and asleep it would first go on to the next thing it
 * has to do, however far. So there is one two cycles after the first of
 * the others, which may be the watchdog's. */
static void stop_before(avr_t *avr, uint64_t until) {
    avr_cycle_count_t when = until - 1;
    if (avr->state == cpu_Sleeping)
        for (avr_cycle_timer_slot_p other = avr->cycle_timers.timer; other; other = other->next)
            if (other->timer != no_further) {
                if (other->when + 2 < when) when = other->when + 2;
                break;
            }
    avr_cycle_timer_register(avr, when > avr->cycle ? when - avr->cycle : 1, no_further, NULL);
}

/* A reset inside simavr forgets what it had to do, that one too. */
static int forgot;
static void (*reset_of_the_chip)(avr_t *avr);

static void reset(avr_t *avr) {
    forgot = 1;
    if (reset_of_the_chip) reset_of_the_chip(avr);
}

/* The byte a serial port was given to send, or -1, and which port. */
static int sent = -1, sender;

static void serial_sent(struct avr_irq_t *irq, uint32_t value, void *param) {
    (void)irq;
    sent = value & 0xff;
    sender = (int)(intptr_t)param;
}

/* The memory on the I2C bus. simavr tells of a bus in messages, not in levels
 * on the two wires: a START with the address, a byte written, a byte asked
 * for, a STOP. An acknowledge is a message back. */
static struct {
    avr_irq_t *back;
    uint8_t bytes[4], at, called;
} memory = {.bytes = {0x3c, 0xa5, 0x0f, 0xf0}};

static void memory_hears(avr_irq_t *irq, uint32_t value, void *param) {
    (void)irq, (void)param;
    avr_twi_msg_irq_t message;
    message.u.v = value;
    const uint8_t what = message.u.twi.msg, address = message.u.twi.addr;
    if (what & TWI_COND_STOP) memory.called = 0;
    if (what & TWI_COND_START) {
        memory.called = address >> 1 == 0x52;
        memory.at = 0;
        if (memory.called) avr_raise_irq(memory.back, avr_twi_irq_msg(TWI_COND_ACK, address, 1));
    }
    if (!memory.called) return;
    if (what & TWI_COND_WRITE) {
        const int fits = memory.at < 4;
        if (fits) memory.bytes[memory.at++] = message.u.twi.data;
        avr_raise_irq(memory.back, avr_twi_irq_msg(TWI_COND_ACK, address, fits));
    }
    if (what & TWI_COND_READ)
        avr_raise_irq(memory.back, avr_twi_irq_msg(TWI_COND_READ, address, memory.bytes[memory.at++ & 3]));
}

/* The slave on the SPI. `param` is where simavr takes the byte that comes in. */
static uint8_t spi_answer = 0x5a;

static void spi_sent(struct avr_irq_t *irq, uint32_t value, void *param) {
    (void)irq;
    uint8_t answer = spi_answer;
    spi_answer = (uint8_t)(answer * 5 + value + 1);
    avr_raise_irq(param, answer);
}

int main(void) {
    char magic[4], name[17] = "";
    uint32_t hertz, supply, size;
    if (!take(magic, 4) || memcmp(magic, "PBS4", 4) || !take(name, 16) || !take(&hertz, 4) || !take(&supply, 4) || !take(&size, 4))
        return 2;

    avr_global_logger_set(log_to_stderr);
    avr_t *avr = avr_make_mcu_by_name(name);
    if (!avr) return 3;
    if (!strcmp(name, "atmega328p")) {
        memset(has, 0, sizeof has);
        has[1] = has[3] = 0xff;
        has[2] = 0x7f;
    }
    avr_init(avr);
    avr->frequency = hertz;
    avr->vcc = avr->avcc = supply;
    avr->aref = 0;
    reset_of_the_chip = avr->reset;
    avr->reset = reset;
    if (size > avr->flashend + 1) return 2;
    uint8_t *program = malloc(size + 1);
    if (!program || !take(program, size)) return 2;
    memset(avr->flash, 0xff, avr->flashend + 1);
    avr_loadcode(avr, program, size, 0);
    avr->codeend = avr->flashend;
    avr->pc = 0;
    for (int n = 0; n < PORTS; n++) {
        if (!has[n]) continue;
        avr->io[AVR_DATA_TO_IO(places[n])].r.c = read_pins;
        avr->io[AVR_DATA_TO_IO(places[n])].r.param = &pins[n];
    }
    avr->sleep = sleep_at_once;
    /* What tells the interrupts of a pin that it moved. */
    avr_irq_t *lines[PORTS];
    for (int n = 0; n < PORTS; n++)
        lines[n] = has[n] ? avr_io_getirq(avr, AVR_IOCTL_IOPORT_GETIRQ(letters[n]), 0) : NULL;
    /* simavr would print what a serial port sends, and wait on the clock on
     * the wall when a program looks for a byte that has not come. */
    avr_irq_t *serial[SERIALS];
    for (int n = 0; n < SERIALS; n++) {
        serial[n] = avr_io_getirq(avr, AVR_IOCTL_UART_GETIRQ('0' + n), 0);
        if (!serial[n]) continue;
        uint32_t flags = 0;
        avr_ioctl(avr, AVR_IOCTL_UART_GET_FLAGS('0' + n), &flags);
        flags &= ~(uint32_t)(AVR_UART_FLAG_STDIO | AVR_UART_FLAG_POLL_SLEEP);
        avr_ioctl(avr, AVR_IOCTL_UART_SET_FLAGS('0' + n), &flags);
        avr_irq_register_notify(serial[n] + UART_IRQ_OUTPUT, serial_sent, (void *)(intptr_t)n);
    }
    memory.back = avr_io_getirq(avr, AVR_IOCTL_TWI_GETIRQ(0), TWI_IRQ_INPUT);
    avr_irq_register_notify(avr_io_getirq(avr, AVR_IOCTL_TWI_GETIRQ(0), TWI_IRQ_OUTPUT), memory_hears, NULL);
    avr_irq_t *spi = avr_io_getirq(avr, AVR_IOCTL_SPI_GETIRQ(0), 0);
    if (!spi) return 3;
    avr_irq_register_notify(spi + SPI_IRQ_OUTPUT, spi_sent, spi + SPI_IRQ_INPUT);

    avr_irq_t *converter = avr_io_getirq(avr, AVR_IOCTL_ADC_GETIRQ, 0);
    avr_irq_t *comparator = avr_io_getirq(avr, AVR_IOCTL_ACOMP_GETIRQ, 0);
    /* simavr 1.6 has no comparator on an ATmega2560. */
    if (!converter) return 3;
    /* simavr 1.6 has room for the voltages of eight inputs, and on a chip with
     * sixteen reads those of the others from past the end of it. So all are
     * kept here, and simavr has the eight that MUX5 picks, in ADCSRB, under
     * the numbers of the first. */
    uint32_t voltages[16] = {0};
    int is_other = 0;
    if (!strcmp(name, "atmega2560"))
        for (avr_io_t *io = avr->io_port; io; io = io->next)
            if (io->kind && !strcmp(io->kind, "adc"))
                for (int n = 32; n < 40; n++) ((avr_adc_t *)io)->muxmode[n].src = n - 32;

    struct { uint64_t until; uint8_t pins[PORTS], comes, byte, analog, volts[2]; } request;
    struct { uint64_t cycle; uint8_t registers[2][PORTS], status, sent; } reply;
    uint8_t *data = avr->data;
    while (take(&request, sizeof request)) {
        for (int n = 0; n < PORTS; n++)
            for (int bit = 0; bit < 8 && has[n]; bit++)
                if ((pins[n] ^ request.pins[n]) >> bit & 1) avr_raise_irq(lines[n] + bit, request.pins[n] >> bit & 1);
        memcpy(pins, request.pins, sizeof pins);
        if (request.comes && request.comes <= SERIALS && serial[request.comes - 1])
            avr_raise_irq(serial[request.comes - 1] + UART_IRQ_INPUT, request.byte);
        const uint32_t volts = request.volts[0] | (uint32_t)request.volts[1] << 8;
        if (request.analog >= 1 && request.analog <= 16) {
            /* The comparator can be told to look at an input of the converter. */
            const int input = request.analog - 1;
            voltages[input] = volts;
            if (input >> 3 == is_other) avr_raise_irq(converter + ADC_IRQ_ADC0 + (input & 7), volts);
            if (comparator) avr_raise_irq(comparator + ACOMP_IRQ_ADC0 + request.analog - 1, volts);
        }
        if (comparator && request.analog == 17) avr_raise_irq(comparator + ACOMP_IRQ_AIN0, volts);
        if (comparator && request.analog == 18) avr_raise_irq(comparator + ACOMP_IRQ_AIN1, volts);
        sent = -1;
        memset(&reply, 0, sizeof reply);
        for (int n = 0; n < PORTS; n++)
            for (int m = 0; m < 2 && has[n]; m++) reply.registers[m][n] = data[places[n] + 1 + m];
        int state = avr->state, changed = 0;
        forgot = 1;
        while (avr->cycle < request.until && !changed && sent < 0 && state != cpu_Done && state != cpu_Crashed) {
            if (forgot || avr->state == cpu_Sleeping) stop_before(avr, request.until);
            forgot = 0;
            /* IN asks read_pins; SBIC and SBIS look at the register itself. */
            for (int n = 0; n < PORTS; n++)
                if (has[n]) data[places[n]] = pins[n];
            state = avr_run(avr);
            if (has[9] && (data[0x7b] >> 3 & 1) != is_other) {
                is_other ^= 1;
                for (int n = 0; n < 8; n++)
                    avr_raise_irq(converter + ADC_IRQ_ADC0 + n, voltages[8 * is_other + n]);
            }
            for (int n = 0; n < PORTS; n++)
                for (int m = 0; m < 2 && has[n]; m++) {
                    /* The bits of a pin the chip has not read as zero, whatever
                     * is written. */
                    const uint8_t now = data[places[n] + 1 + m] &= has[n];
                    changed |= now != reply.registers[m][n];
                    reply.registers[m][n] = now;
                }
        }
        reply.cycle = avr->cycle;
        reply.status = (state == cpu_Done || state == cpu_Crashed) | (sent < 0 ? 0 : sender + 1) << 1;
        reply.sent = sent < 0 ? 0 : sent;
        if (fwrite(&reply, sizeof reply, 1, stdout) != 1 || fflush(stdout)) return 4;
    }
    return 0;
}
