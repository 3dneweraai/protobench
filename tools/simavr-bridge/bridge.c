/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Runs an ATmega328P in simavr for a client on stdin and stdout.
 *
 * A program of its own, under the GPL because simavr is: Protobench starts it
 * and exchanges plain numbers with it, and links nothing from here.
 *
 * Little endian throughout. Once, at the start:
 *   "PBS1", u32 clock in Hz, u32 program size in bytes, the program
 * Then, any number of times:
 *   request: u64 cycle to run to, u8 levels on port B, 7 zero bytes
 *   reply:   u64 cycle reached, u8 DDRB, u8 PORTB, u8 status, 5 zero bytes
 *
 * It stops after the first instruction that changes DDRB or PORTB, or that ends
 * at or after the cycle asked for. That last one may end past it.
 */
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <simavr/sim_avr.h>

enum { PINB_AT = 0x23, DDRB_AT = 0x24, PORTB_AT = 0x25 };

/* stdout belongs to the protocol. */
static void log_to_stderr(avr_t *avr, const int level, const char *format, va_list args) {
    (void)avr;
    if (level <= LOG_WARNING) vfprintf(stderr, format, args);
}

static int take(void *into, size_t size) { return fread(into, 1, size, stdin) == size; }

/* The levels outside, as the client last gave them. simavr would read an output
 * back as it was written, even if something stronger holds the pin. */
static uint8_t pins;

static uint8_t read_pins(avr_t *avr, avr_io_addr_t address, void *param) {
    (void)avr, (void)address, (void)param;
    return pins;
}

int main(void) {
    char magic[4];
    uint32_t hertz, size;
    if (!take(magic, 4) || memcmp(magic, "PBS1", 4) || !take(&hertz, 4) || !take(&size, 4)) return 2;

    avr_global_logger_set(log_to_stderr);
    avr_t *avr = avr_make_mcu_by_name("atmega328p");
    if (!avr) return 3;
    avr_init(avr);
    avr->frequency = hertz;
    if (size > avr->flashend + 1) return 2;
    uint8_t *program = malloc(size + 1);
    if (!program || !take(program, size)) return 2;
    memset(avr->flash, 0xff, avr->flashend + 1);
    avr_loadcode(avr, program, size, 0);
    avr->codeend = avr->flashend;
    avr->pc = 0;
    avr->io[AVR_DATA_TO_IO(PINB_AT)].r.c = read_pins;

    struct { uint64_t until; uint8_t pins; uint8_t zero[7]; } request;
    struct { uint64_t cycle; uint8_t ddr, port, status, zero[5]; } reply;
    while (take(&request, sizeof request)) {
        pins = request.pins;
        uint8_t ddr = avr->data[DDRB_AT], port = avr->data[PORTB_AT];
        int state = avr->state;
        while (avr->cycle < request.until && state != cpu_Done && state != cpu_Crashed) {
            state = avr_run(avr);
            if (avr->data[DDRB_AT] != ddr || avr->data[PORTB_AT] != port) break;
        }
        memset(&reply, 0, sizeof reply);
        reply.cycle = avr->cycle;
        reply.ddr = avr->data[DDRB_AT];
        reply.port = avr->data[PORTB_AT];
        reply.status = state == cpu_Done || state == cpu_Crashed;
        if (fwrite(&reply, sizeof reply, 1, stdout) != 1 || fflush(stdout)) return 4;
    }
    return 0;
}
