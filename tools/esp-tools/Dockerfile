# arduino-cli with what an Arduino sketch for an ESP32-C3 needs, for a computer
# that does not have it:
#
#     docker build -t protobench-esp-tools tools/esp-tools
#
# `protobench` compiles a sketch for such a board in it when there is no
# arduino-cli with the core of Espressif to run. It is apart from the image of
# an AVR, tools/avr-tools, so that who has no ESP32 fetches none of it.
FROM debian:trixie-slim

# arduino-cli (GPL-3.0) is a tool that is run, and it fetches the rest when
# this image is made: the Arduino core of Espressif (LGPL-2.1), its compiler
# (GCC, GPL-3.0), what it compiled of ESP-IDF (Apache-2.0) and esptool
# (GPL-2.0). None of it is in the repository of Protobench.
#
# The index of Espressif asks for the tools of every chip it makes, 2.4 GB. It
# is read without what a C3 does not use, and of the compiler the libraries of
# other processors are taken out.
ARG ARDUINO_CLI=1.6.1
ARG ARDUINO_CLI_AMD64=dfc19ec8da960ac5ab8b527a8964ce1ba9252b29bf025971c496efc3294f24c4
ARG ARDUINO_CLI_ARM64=99d1399218d0ff6979356c922a90758829537ca69835dc0cd85244cf6bb985c6
ARG ESP32=4.0.0
ENV ARDUINO_DIRECTORIES_DATA=/opt/arduino/data \
    ARDUINO_DIRECTORIES_USER=/opt/arduino/user \
    ARDUINO_DIRECTORIES_DOWNLOADS=/opt/arduino/downloads \
    ARDUINO_BOARD_MANAGER_ADDITIONAL_URLS=file:///opt/arduino/package_esp32_index.json \
    ARDUINO_UPDATER_ENABLE_NOTIFICATION=false
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl python3 \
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
    && curl -fsSL -o /tmp/index.json \
        https://espressif.github.io/arduino-esp32/package_esp32_index.json \
    && printf '%s\n' \
        'import json, sys' \
        'used = {"esp-rv32", "esptool_py", "esp32c3-libs"}' \
        'index = json.load(open("/tmp/index.json"))' \
        'for package in index["packages"]:' \
        '    these = [one for one in package["platforms"] if one["version"] == sys.argv[1]]' \
        '    for one in these:' \
        '        needs = one["toolsDependencies"]' \
        '        one["toolsDependencies"] = [tool for tool in needs if tool["name"] in used]' \
        '    package["platforms"] = these' \
        'json.dump(index, open("/opt/arduino/package_esp32_index.json", "w"))' \
        > /tmp/index.py \
    && python3 /tmp/index.py "$ESP32" \
    && /opt/arduino/arduino-cli core update-index \
    && /opt/arduino/arduino-cli core install "esp32:esp32@$ESP32" \
    && find /opt/arduino/data/packages/esp32/tools/esp-rv32 -type d -name 'rv[36]*' \
        ! -name 'rv32imc_zicsr_zifencei' -prune -exec rm -rf {} + \
    && echo '{"libraries":[]}' > /opt/arduino/data/library_index.json \
    && rm -rf /tmp/cli.tar.gz /tmp/index.* /opt/arduino/downloads /opt/arduino/data/tmp \
        /var/lib/apt/lists/* \
    && chmod -R a+rwX /opt/arduino

# The libraries a sketch may include, each at the version it is kept at, as in
# tools/avr-tools: this list is the only place they are written down, and the
# program reads it from here too.
RUN printf '%s\n' \
    'ESP32Servo@6.0.0|ESP32Servo.h|LGPL-2.1-or-later' \
    'PubSubClient@2.8|PubSubClient.h|MIT' \
    'ArduinoJson@7.4.3|ArduinoJson.h|MIT' \
    'LiquidCrystal@1.0.7|LiquidCrystal.h|LGPL-2.1-or-later' \
    'LiquidCrystal I2C@1.1.2|LiquidCrystal_I2C.h|none stated by its author' \
    'Adafruit NeoPixel@1.16.0|Adafruit_NeoPixel.h|LGPL-3.0-or-later' \
    'FastLED@3.10.10|FastLED.h|MIT' \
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
    'Adafruit ST7735 and ST7789 Library@1.12.0|Adafruit_ST7735.h|MIT' \
    'Adafruit ILI9341@1.7.1|Adafruit_ILI9341.h|BSD' \
    'Adafruit MPU6050@2.2.9|Adafruit_MPU6050.h|BSD-3-Clause' \
    'MPU6050@1.4.5|MPU6050.h|MIT' \
    'IRremote@4.7.1|IRremote.hpp|MIT' \
    > /opt/arduino/libraries \
    && cli=/opt/arduino/arduino-cli \
    && $cli lib update-index \
    && cut -d'|' -f1 /opt/arduino/libraries | while read -r library; do \
        for again in 1 2 3 4; do \
            timeout 120 $cli lib install --no-deps "$library" && continue 2; \
            sleep 10; \
        done; \
        exit 1; \
    done \
    && rm -rf /opt/arduino/user/libraries/*/examples /opt/arduino/downloads \
        /opt/arduino/data/library_index.json.sig \
    && echo '{"libraries":[]}' > /opt/arduino/data/library_index.json \
    # What does not change from one sketch to the next is compiled once, here:
    # the core, and every library that arduino-cli takes compiled, from the
    # folder named after the chip. Those of Espressif for the network are the
    # ones that take the longest. Each is seen to compile on the way, first as
    # it is and then as a sketch will find it.
    && for_chip='--fqbn esp32:esp32:nologo_esp32c3_super_mini --quiet --jobs 4 --build-path build' \
    && mkdir -p /work/sketch /opt/arduino/built && cd /work \
    && { printf '%s\n' WiFi.h HTTPClient.h WebServer.h Preferences.h SPI.h Wire.h \
        && cut -d'|' -f2 /opt/arduino/libraries; } | while read -r header; do \
        printf '#include <Arduino.h>\n#include <%s>\nvoid setup() {}\nvoid loop() {}\n' "$header" \
            > sketch/sketch.ino \
        && $cli compile $for_chip sketch || exit 1; \
        for made in build/libraries/*; do \
            name="${made##*/}"; \
            for from in /opt/arduino/user/libraries /opt/arduino/data/packages/esp32/hardware/esp32/*/libraries; do \
                if [ -d "$from/$name/src" ] && [ ! -d "$from/$name/src/esp32c3" ] \
                    && [ -n "$(find "$made" -name '*.o')" ]; then \
                    mkdir "$from/$name/src/esp32c3" \
                    && find "$made" -name '*.o' -exec \
                        /opt/arduino/data/packages/esp32/tools/esp-rv32/*/bin/riscv32-esp-elf-gcc-ar \
                        rcs "$from/$name/src/esp32c3/lib$name.a" {} + \
                    && echo 'precompiled=full' >> "$from/$name/library.properties" || exit 1; \
                fi; \
            done; \
        done; \
        $cli compile $for_chip sketch || exit 1; \
    done \
    && mv build/core build/build.options.json /opt/arduino/built/ \
    && rm -rf /work/sketch /work/build \
    # A compile finds that core already in the folder it builds in, which is in
    # /work as it was here.
    && printf '%s\n' '#!/bin/sh' \
        'if [ "$1" = compile ]; then' \
        '    mkdir -p build && cp -rs /opt/arduino/built/. build/ \' \
        '        && rm build/build.options.json \' \
        '        && cp /opt/arduino/built/build.options.json build/ || exit 1' \
        'fi' \
        'exec /opt/arduino/arduino-cli "$@"' > /usr/local/bin/arduino-cli \
    && chmod 755 /usr/local/bin/arduino-cli \
    && chmod -R a+rwX /opt/arduino/user /opt/arduino/built \
        /opt/arduino/data/packages/esp32/hardware
WORKDIR /work
