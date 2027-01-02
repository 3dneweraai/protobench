# Programs the engine is tested with

Each `.bin` is what the sketch beside it becomes: the whole flash of an
ESP32-C3, or of an ESP32 in `esp32`, from address 0 to the last byte that is not
`ff`. Nothing in them was changed after the build. The sketches of the two chips
are the same but for the pins they use.

| Program | What it is for |
| --- | --- |
| `blink` | starts, blinks and talks on the serial port |
| `first` | the same by the USB of an ESP32-C3 SuperMini, with a button: what a project on that board is tested with |
| `parts` | PWM, converter, interrupt of a pin, I²C, SPI and a strip of lights, one at a time |
| `connected` | joins a Wi-Fi network with a password, fetches a page over HTTP, and talks to a broker over MQTT |
| `serving` | on an ESP32-C3 SuperMini: the same, and serves a page with buttons and a form, as most sketches with Wi-Fi do |

## To make them again

With `arduino-cli` 1.6.1, the core `esp32:esp32` 4.0.0, and the libraries
Adafruit NeoPixel 1.16.0 and PubSubClient 2.8, each sketch in a folder of its
own name:

```sh
arduino-cli core install esp32:esp32@4.0.0 \
  --additional-urls https://espressif.github.io/arduino-esp32/package_esp32_index.json
arduino-cli lib install "Adafruit NeoPixel@1.16.0" "PubSubClient@2.8"
arduino-cli compile -b esp32:esp32:esp32c3 --output-dir out blink
```

For those in `esp32`, the board is `esp32:esp32:esp32`, and for `first` and
`serving` it is `esp32:esp32:nologo_esp32c3_super_mini`.

The flash is `out/blink.ino.merged.bin`, without the `ff` at its end. To run one
by hand:

```sh
cargo run --release -p protobench-engine-esp --bin esp -- \
  crates/engine-esp/programs/blink.bin --for 3000 --pins
```

## Whose code is in them

The sketches are ours, under the licenses of this repository. The rest of each
program comes from the core and the libraries above, and keeps its licenses:

| What | License | Source |
| --- | --- | --- |
| Arduino core for the ESP32, 4.0.0 | LGPL-2.1-or-later | <https://github.com/espressif/arduino-esp32/tree/4.0.0> |
| ESP-IDF 6.1.1 (commit `051e4c4eb20`), its drivers and its bootloader | Apache-2.0 | <https://github.com/espressif/esp-idf/tree/v6.1.1> |
| The library of the radio, which comes built | Apache-2.0 | <https://github.com/espressif/esp32-wifi-lib> |
| FreeRTOS | MIT | in ESP-IDF, `components/freertos` |
| lwIP | BSD-3-Clause | in ESP-IDF, `components/lwip` |
| wpa_supplicant | BSD-3-Clause | in ESP-IDF, `components/wpa_supplicant` |
| Mbed TLS | Apache-2.0 | in ESP-IDF, `components/mbedtls` |
| The C library | BSD | in ESP-IDF, `components/esp_libc` |
| TLSF allocator | BSD-3-Clause | <https://github.com/espressif/tlsf> |
| Adafruit NeoPixel 1.16.0 (`parts`) | LGPL-3.0-or-later | <https://github.com/adafruit/Adafruit_NeoPixel/tree/1.16.0> |
| PubSubClient 2.8 (`connected`, `serving`) | MIT | <https://github.com/knolleary/pubsubclient/tree/v2.8> |

The parts under the LGPL can be changed and the program built again with the
commands above: nothing in it is ours alone. The notices of what ESP-IDF
includes are in its
[COPYRIGHT.rst](https://github.com/espressif/esp-idf/blob/v6.1.1/docs/en/COPYRIGHT.rst).
They are here to test with, and are in nothing that is released.
