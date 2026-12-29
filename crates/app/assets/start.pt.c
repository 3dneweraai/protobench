// O programa da placa. Mude e aperte Compilar.
//
// Este ainda não faz nada. Um pino é um bit de um registrador do chip:
// D0 a D7 são PD0 a PD7, D8 a D13 são PB0 a PB5, A0 a A5 são PC0 a PC5.
// DDRx faz de um pino uma saída, PORTx liga ou desliga, PINx lê.

#include <avr/io.h>
#include <util/delay.h>

int main(void) {
    // DDRB |= 1 << PB5; // D13, onde fica o LED da placa, vira saída

    for (;;) {
        // PORTB ^= 1 << PB5; // o LED troca de estado
        // _delay_ms(500);    // e fica assim por meio segundo
    }
}
