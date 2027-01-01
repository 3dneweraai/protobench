// Seven hundred and fifty functions, none like another, and a table.
#include <Arduino.h>
#include <avr/pgmspace.h>

const byte table[] __attribute__((section(".fini7"))) = {
    3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9, 3};

template <unsigned N>
__attribute__((noinline)) unsigned long mix(unsigned long x) {
  x = (x ^ (N * 2654435761UL)) + (x << 5);
  x = (x + (N * 40503UL + 1)) ^ (x >> 7);
  x = (x ^ (N * 69069UL + 5)) + (x << 3);
  x = (x + (N * 1566083941UL)) ^ (x >> 11);
  PORTA = x;
  return x;
}

typedef unsigned long (*Mix)(unsigned long);

template <unsigned N>
struct All {
  static unsigned long called(unsigned long x) {
    return mix<N>(All<N - 1>::called(x));
  }
};

template <>
struct All<0> {
  static unsigned long called(unsigned long x) { return x; }
};

template <unsigned N>
__attribute__((noinline)) unsigned long some(unsigned long x) {
  return mix<N>(mix<N + 1>(mix<N + 2>(mix<N + 3>(mix<N + 4>(
      mix<N + 5>(mix<N + 6>(mix<N + 7>(mix<N + 8>(mix<N + 9>(x))))))))));
}

template <unsigned N>
struct Tens {
  static unsigned long called(unsigned long x) {
    return Tens<N - 1>::called(some<N * 10>(x));
  }
};

template <>
struct Tens<0> {
  static unsigned long called(unsigned long x) { return some<0>(x); }
};
