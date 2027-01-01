// More than 128 KB of program, all of it run: seven hundred and fifty functions, called
// one by one and through pointers, and a table at the very end of the flash
// that only ELPM reaches.
#include "mix.h"

const Mix pointers[] = {mix<1>, mix<123>, mix<299>, mix<402>, mix<748>};

void setup() {
  DDRA = 0xff;
  Serial.begin(115200);
}

void loop() {
  static unsigned long x = 1;
  x = Tens<74>::called(x);
  for (Mix each : pointers) x = each(x);
  const uint_farptr_t at = pgm_get_far_address(table);
  for (byte n = 0; n < sizeof table; n++) x = x * 31 + pgm_read_byte_far(at + n);
  Serial.println(x, HEX);
}
