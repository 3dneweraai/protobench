# avr-gcc, for a computer that does not have it, what the simavr bridge needs
# to be built, and arduino-cli with what an Arduino sketch for the Uno needs:
#
#     docker build -t protobench-avr-tools tools/avr-tools
#
# `protobench mcp` compiles firmware in it when there is no avr-gcc, or no
# arduino-cli, to run. util-linux-extra has `enosys`, which a server that
# compiles with no container gives the compiler no socket with.
#
# The image of tools/mcp-host has every line of this file after its FROM, to
# be made by one `docker build`: change them there too, which a test asks for.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc libc6-dev make libsimavr-dev libelf-dev zlib1g-dev libzstd-dev \
    gcc-avr avr-libc binutils-avr util-linux-extra \
    && rm -rf /var/lib/apt/lists/*

# Sketches. arduino-cli (GPL-3.0) is a tool that is run, and it fetches the
# rest when this image is made: the Arduino core for AVR (LGPL-2.1), with its
# own avr-gcc, and the libraries below. None of it is in the repository of
# Protobench.
ARG ARDUINO_CLI=1.6.1
ARG ARDUINO_CLI_AMD64=dfc19ec8da960ac5ab8b527a8964ce1ba9252b29bf025971c496efc3294f24c4
ARG ARDUINO_CLI_ARM64=99d1399218d0ff6979356c922a90758829537ca69835dc0cd85244cf6bb985c6
ARG ARDUINO_AVR=1.8.8
ENV ARDUINO_DIRECTORIES_DATA=/opt/arduino/data \
    ARDUINO_DIRECTORIES_USER=/opt/arduino/user \
    ARDUINO_DIRECTORIES_DOWNLOADS=/opt/arduino/downloads \
    ARDUINO_UPDATER_ENABLE_NOTIFICATION=false
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && case "$(dpkg --print-architecture)" in \
        amd64) file=Linux_64bit sum=$ARDUINO_CLI_AMD64 ;; \
        arm64) file=Linux_ARM64 sum=$ARDUINO_CLI_ARM64 ;; \
        *) echo "no arduino-cli for this computer" >&2; exit 1 ;; \
    esac \
    && curl -fsSL -o /tmp/cli.tar.gz \
        "https://github.com/arduino/arduino-cli/releases/download/v$ARDUINO_CLI/arduino-cli_${ARDUINO_CLI}_$file.tar.gz" \
    && echo "$sum  /tmp/cli.tar.gz" | sha256sum -c - \
    && mkdir -p /opt/arduino \
    && tar -xzf /tmp/cli.tar.gz -C /opt/arduino arduino-cli \
    && /opt/arduino/arduino-cli core update-index \
    && /opt/arduino/arduino-cli core install "arduino:avr@$ARDUINO_AVR" \
    && echo '{"libraries":[]}' > /opt/arduino/data/library_index.json \
    && rm -rf /tmp/cli.tar.gz /opt/arduino/downloads /var/lib/apt/lists/* \
    && chmod -R a+rwX /opt/arduino

# The libraries a sketch may include, each at the version it is kept at. This
# list is the only place they are written down: the program reads it from here
# too, to tell which ones there are. In a line: its name and version as
# arduino-cli knows them, what a sketch includes, and its license.
#
# FastLED is not at its newest: 3.10.10 takes 40 s of a processor and 1 GB to
# compile, where 3.7.8 takes 3 s and 70 MB, for the same lights on this chip.
RUN printf '%s\n' \
    'Servo@1.3.0|Servo.h|LGPL-2.1-or-later' \
    'LiquidCrystal@1.0.7|LiquidCrystal.h|LGPL-2.1-or-later' \
    'LiquidCrystal I2C@1.1.2|LiquidCrystal_I2C.h|none stated by its author' \
    'Adafruit NeoPixel@1.16.0|Adafruit_NeoPixel.h|LGPL-3.0-or-later' \
    'FastLED@3.7.8|FastLED.h|MIT' \
    'DHT sensor library@1.4.7|DHT.h|MIT' \
    'Adafruit Unified Sensor@1.2.0|Adafruit_Sensor.h|Apache-2.0' \
    'Adafruit SSD1306@2.5.18|Adafruit_SSD1306.h|BSD-3-Clause' \
    'Adafruit GFX Library@2.0.1|Adafruit_GFX.h|BSD-2-Clause' \
    'Adafruit BusIO@1.17.4|Adafruit_I2CDevice.h|MIT' \
    'U8g2@2.36.19|U8g2lib.h|BSD-2-Clause' \
    'Keypad@3.1.1|Keypad.h|GPL-3.0, or LGPL-2.1 as its files say' \
    'Encoder@1.4.4|Encoder.h|MIT' \
    'NewPing@1.9.7|NewPing.h|its own: used as it is, not changed' \
    'Stepper@1.1.3|Stepper.h|LGPL-2.1-or-later' \
    'AccelStepper@1.64.0|AccelStepper.h|GPL-3.0' \
    'RTClib@2.1.4|RTClib.h|MIT' \
    'SD@1.3.0|SD.h|GPL-3.0' \
    'Adafruit ST7735 and ST7789 Library@1.12.0|Adafruit_ST7735.h|MIT' \
    'Adafruit ILI9341@1.7.1|Adafruit_ILI9341.h|BSD' \
    'Adafruit MPU6050@2.2.9|Adafruit_MPU6050.h|BSD-3-Clause' \
    'MPU6050@1.4.5|MPU6050.h|MIT' \
    'IRremote@4.7.1|IRremote.hpp|MIT' \
    > /opt/arduino/libraries \
    && cli=/opt/arduino/arduino-cli \
    && $cli lib update-index \
    && cut -d'|' -f1 /opt/arduino/libraries | while read -r library; do \
        $cli lib install --no-deps "$library" || exit 1; \
    done \
    && rm -rf /opt/arduino/user/libraries/*/examples /opt/arduino/downloads \
        /opt/arduino/data/library_index.json.sig \
    && echo '{"libraries":[]}' > /opt/arduino/data/library_index.json \
    # What does not change from one sketch to the next is compiled once, here:
    # the core, and the three largest libraries, which arduino-cli takes
    # compiled from the folder named after the chip: that of an Uno and a Nano,
    # and that of a Mega, for one told to be compiled is not looked into for any
    # other, and does not compile there. Each library is seen to compile for
    # both on the way, where a sketch will be, for that is written in what comes
    # out.
    && mkdir -p /work/sketch /opt/arduino/built && cd /work \
    && cut -d'|' -f2 /opt/arduino/libraries | while read -r header; do \
        printf '#include <Arduino.h>\n#include <%s>\nvoid setup() {}\nvoid loop() {}\n' "$header" \
            > sketch/sketch.ino \
        && $cli compile --fqbn arduino:avr:uno --quiet --jobs 4 --build-path build sketch \
        && $cli compile --fqbn arduino:avr:mega --quiet --jobs 4 --build-path mega sketch || exit 1; \
        for heavy in U8g2 FastLED Adafruit_GFX_Library; do \
            compiled=/opt/arduino/user/libraries/$heavy; \
            if [ -d "build/libraries/$heavy" ] && [ ! -d "$compiled/src/atmega328p" ]; then \
                for chip in build/atmega328p mega/atmega2560; do \
                    for_it="$compiled/src/${chip#*/}"; \
                    mkdir "$for_it" \
                    && find "${chip%/*}/libraries/$heavy" -name '*.o' -exec \
                        /opt/arduino/data/packages/arduino/tools/avr-gcc/*/bin/avr-gcc-ar \
                        rcs "$for_it/lib$heavy.a" {} + || exit 1; \
                done; \
                echo 'precompiled=full' >> "$compiled/library.properties" || exit 1; \
                # As a sketch will find it.
                $cli compile --fqbn arduino:avr:mega --quiet --jobs 4 --build-path mega sketch || exit 1; \
            fi; \
        done; \
    done \
    && mv build/core /opt/arduino/built/core \
    && mv build/build.options.json /opt/arduino/build.options.json \
    && rm -rf /work/sketch /work/build /work/mega \
    # A compile finds that core already in the folder it builds in. It was
    # compiled in /work: in any other folder, what tells where each of its
    # files is has to say that folder, or arduino-cli compiles it all again.
    && printf '%s\n' '#!/bin/sh' \
        'if [ "$1" = compile ]; then' \
        '    mkdir -p build && cp -rs /opt/arduino/built/. build/ \' \
        '        && cp /opt/arduino/build.options.json build/ || exit 1' \
        '    if [ "$PWD" != /work ]; then' \
        '        for told in build/build.options.json build/core/*.d; do' \
        '            sed "s|/work/|$PWD/|g" "$told" > "$told.here" \' \
        '                && mv -f "$told.here" "$told" || exit 1' \
        '        done' \
        '    fi' \
        'fi' \
        'exec /opt/arduino/arduino-cli "$@"' > /usr/local/bin/arduino-cli \
    && chmod 755 /usr/local/bin/arduino-cli \
    && chmod -R a+rwX /opt/arduino/user /opt/arduino/built /opt/arduino/build.options.json
WORKDIR /work
