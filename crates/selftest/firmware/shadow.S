; Goes along with a person's program, which does not know of it, and tells the
; levels of the pins over the cable. Protobench puts it after the program, in
; the free flash, and has two vectors of the program lead here: that of the
; reset, and that of the compare match A of a timer the program does not use.
;
; It uses that timer, the serial port, and GPIOR0 to GPIOR2, and leaves
; everything else as it was, RAM too, but for 6 bytes of the stack.
;
; Each 256 us it sends a byte, and at each third of them it looks at the pins. A
; frame is three bytes, and only the first has its highest bit set:
;
;   1 n2 n1 n0 D7 D6 D5 D4     n counts the frames, modulo 8
;   0 D3 D2 A4 A3 A2 A1 A0
;   0 A5 D13 D12 D11 D10 D9 D8
;
; It has no address of its own: every jump is relative but the last of
; `start`, whose operand Protobench fills with where the program begins.
; `tick` is the word after it.
;
; avr-gcc -mmcu=atmega328p -DTIMER=2 -nostdlib -Wl,-Ttext=0 -o shadow2.elf shadow.S
; avr-objcopy -O ihex shadow2.elf shadow2.hex
; and the same with 1.

#define __SFR_OFFSET 0
#include <avr/io.h>

; Counts of 4 us between two bytes.
#define EVERY 64

start:
    ldi r16, 0
    out GPIOR0, r16
    out GPIOR1, r16
    out GPIOR2, r16
    ; 115200 bits a second, eight bits, one stop.
    sts UBRR0H, r16
    ldi r16, 16
    sts UBRR0L, r16
    ldi r16, 1 << U2X0
    sts UCSR0A, r16
    ldi r16, 3 << UCSZ00
    sts UCSR0C, r16
    ldi r16, 1 << TXEN0
    sts UCSR0B, r16
#if TIMER == 2
    ldi r16, EVERY
    sts OCR2A, r16
    ldi r16, 1 << CS22
    sts TCCR2B, r16
    ldi r16, 1 << OCIE2A
    sts TIMSK2, r16
#else
    ldi r16, 0
    sts OCR1AH, r16
    ldi r16, EVERY
    sts OCR1AL, r16
    ldi r16, 1 << CS11 | 1 << CS10
    sts TCCR1B, r16
    ldi r16, 1 << OCIE1A
    sts TIMSK1, r16
#endif
    sei
    jmp 0

tick:
    push r24
    in r24, SREG
    push r24
    push r25
    push r26
    ; The core of Arduino sets a mode where the timer goes up and down, once.
    ldi r24, 0
#if TIMER == 2
    sts TCCR2A, r24
    lds r24, OCR2A
    subi r24, -EVERY
    sts OCR2A, r24
#else
    sts TCCR1A, r24
    lds r24, OCR1AL
    lds r25, OCR1AH
    subi r24, lo8(-EVERY)
    sbci r25, hi8(-EVERY)
    sts OCR1AH, r25
    sts OCR1AL, r24
#endif
    ; Which byte of the frame in the two lowest bits, and its count in bits 4
    ; to 6.
    in r25, GPIOR2
    sbrc r25, 0
    rjmp second
    sbrc r25, 1
    rjmp third

    in r24, PIND
    in r26, PINC
    in r25, PINB
    andi r25, 0x3f
    bst r26, 5
    bld r25, 6
    out GPIOR1, r25
    mov r25, r24
    andi r25, 0x0c
    lsl r25
    lsl r25
    lsl r25
    andi r26, 0x1f
    or r25, r26
    out GPIOR0, r25
    swap r24
    andi r24, 0x0f
    ori r24, 0x80
    in r25, GPIOR2
    or r24, r25
    inc r25
    rjmp send
second:
    in r24, GPIOR0
    inc r25
    rjmp send
third:
    in r24, GPIOR1
    subi r25, -0x0e
    andi r25, 0x70
send:
    out GPIOR2, r25
    sts UDR0, r24
    pop r26
    pop r25
    pop r24
    out SREG, r24
    pop r24
    reti
