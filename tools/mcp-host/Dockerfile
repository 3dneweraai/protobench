# `protobench mcp --http --hosted` in one container, as docs/mcp-hosting.md
# tells it, with the compilers inside. From the top of the repository:
#
#     docker build -f tools/mcp-host/Dockerfile -t protobench-mcp .
#
# With `--compiler here` it compiles the code of a stranger in a process of
# its own, shut in by the kernel, and asks nothing of Docker: no socket is
# given to it. It is made to run as nobody, on a root that is only read, with
# nothing it may ask the kernel for: `compose.yaml`, beside this file, and
# `deploy/compose.yml`, which is how the bench of the house is started.
#
# The command that talks to Docker is not in it: a container for each compile
# is for the command run on a computer itself, where there is a Docker to ask.

FROM rust:1-trixie AS build
# The sound of the bench is linked against ALSA, though a server plays none.
RUN apt-get update && apt-get install -y --no-install-recommends \
    libasound2-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p protobench

# arduino-cli, the Arduino core and the libraries a sketch may include. From
# here to the next FROM this is tools/avr-tools/Dockerfile, line by line, so
# that one `docker build` makes the whole image: that file is where a library
# is added, and a test of crates/app/src/mcp/sandbox/shut.rs fails when the
# two are not the same.
FROM debian:trixie-slim AS tools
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
    'Adafruit BME280 Library@2.3.0|Adafruit_BME280.h|BSD-3-Clause' \
    'Adafruit BMP280 Library@3.0.0|Adafruit_BMP280.h|MIT' \
    'Adafruit AHTX0@2.0.6|Adafruit_AHTX0.h|BSD-3-Clause' \
    'Adafruit SHT31 Library@2.2.2|Adafruit_SHT31.h|BSD-3-Clause' \
    'Adafruit HTU21DF Library@1.1.2|Adafruit_HTU21DF.h|BSD, as its files say' \
    'Adafruit ADS1X15@2.6.2|Adafruit_ADS1X15.h|BSD-3-Clause' \
    'Adafruit INA219@1.2.3|Adafruit_INA219.h|BSD-3-Clause' \
    'Adafruit MCP4725@2.0.2|Adafruit_MCP4725.h|BSD-3-Clause' \
    'Adafruit MCP23017 Arduino Library@2.3.2|Adafruit_MCP23X17.h|BSD-3-Clause' \
    'Adafruit PCF8574@1.1.2|Adafruit_PCF8574.h|BSD-3-Clause' \
    'Adafruit PWM Servo Driver Library@3.0.3|Adafruit_PWMServoDriver.h|BSD-3-Clause' \
    'Adafruit TCS34725@1.4.4|Adafruit_TCS34725.h|BSD-3-Clause' \
    'Adafruit_VL53L0X@1.2.5|Adafruit_VL53L0X.h|MIT and BSD-3-Clause' \
    'Adafruit HMC5883 Unified@1.2.4|Adafruit_HMC5883_U.h|BSD, as its files say' \
    'Adafruit SH110X@2.1.15|Adafruit_SH110X.h|BSD-3-Clause' \
    'BH1750@1.3.0|BH1750.h|MIT' \
    'QMC5883LCompass@1.2.3|QMC5883LCompass.h|GPL-3.0' \
    'VL53L0X@1.3.1|VL53L0X.h|MIT and BSD-3-Clause' \
    'LM75A Arduino library@1.0.1|M2M_LM75A.h|MIT' \
    'GyverBME280@1.5.4|GyverBME280.h|MIT' \
    'AHT20@1.0.2|AHT20.h|CC0-1.0' \
    'SHT31@0.5.3|SHT31.h|MIT' \
    'ADS1X15@0.6.2|ADS1X15.h|MIT' \
    'INA219_WE@1.4.1|INA219_WE.h|MIT' \
    'MCP4725@0.4.3|MCP4725.h|MIT' \
    'MCP23017@2.0.0|MCP23017.h|MIT' \
    'PCF8574@0.4.6|PCF8574.h|MIT' \
    'OneWire@2.3.8|OneWire.h|MIT' \
    'DallasTemperature@4.1.0|DallasTemperature.h|MIT' \
    'HX711 Arduino Library@0.7.5|HX711.h|MIT' \
    'TM1637@1.2.0|TM1637Display.h|LGPL-2.1-or-later' \
    'LedControl@1.0.6|LedControl.h|MIT' \
    'MD_MAX72XX@3.5.1|MD_MAX72xx.h|LGPL-2.1-or-later' \
    'MD_Parola@3.7.7|MD_Parola.h|LGPL-2.1-or-later' \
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

FROM debian:trixie-slim
# avr-gcc for plain C; `enosys`, which gives a compile no socket (`setpriv`
# and `prlimit`, which shut it in, are in every Debian); the library of ALSA
# the command is linked to; and Mesa's lavapipe, which draws the pictures of
# `run` with no graphics card.
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc-avr avr-libc binutils-avr util-linux-extra \
    libasound2t64 mesa-vulkan-drivers \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --user-group --no-create-home --shell /usr/sbin/nologin bench
COPY --from=tools /opt/arduino /opt/arduino
COPY --from=tools /usr/local/bin/arduino-cli /usr/local/bin/arduino-cli
COPY --from=build /src/target/release/protobench /usr/local/bin/protobench
# How the house's server starts it: the server takes this folder out of the
# image of a release, so the program and its start are one thing.
COPY deploy/ /deploy/
# Where arduino-cli keeps what it compiles with. The root is only read: what
# wants to write a file has /tmp, and so has each compile, in a folder of its
# own there.
ENV ARDUINO_DIRECTORIES_DATA=/opt/arduino/data \
    ARDUINO_DIRECTORIES_USER=/opt/arduino/user \
    ARDUINO_UPDATER_ENABLE_NOTIFICATION=false \
    HOME=/tmp XDG_CACHE_HOME=/tmp/.cache
USER 10001:10001
EXPOSE 8787
# Up when it answers. There is no curl in here: the shell asks.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8787 && printf 'GET /health HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q '^HTTP/1.1 200' <&3"]
ENTRYPOINT ["protobench"]
CMD ["mcp", "--help"]
