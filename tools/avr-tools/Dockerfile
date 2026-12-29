# avr-gcc, for a computer that does not have it, what the simavr bridge needs
# to be built, and arduino-cli with what an Arduino sketch for the Uno needs:
#
#     docker build -t protobench-avr-tools tools/avr-tools
#
# `protobench mcp` compiles firmware in it when there is no avr-gcc, or no
# arduino-cli, to run.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc libc6-dev make libsimavr-dev libelf-dev zlib1g-dev libzstd-dev \
    gcc-avr avr-libc binutils-avr \
    && rm -rf /var/lib/apt/lists/*

# Sketches. arduino-cli (GPL-3.0) is a tool that is run, and it fetches the
# rest when this image is made: the Arduino core for AVR and the Servo library
# (LGPL-2.1), their own avr-gcc, and LiquidCrystal I2C (by Frank de Brabander,
# with no license of its own in its repository). None of it is in the
# repository of Protobench. The core is compiled once, here, so that a sketch
# only waits for itself.
ARG ARDUINO_CLI=1.6.1
ARG ARDUINO_CLI_AMD64=dfc19ec8da960ac5ab8b527a8964ce1ba9252b29bf025971c496efc3294f24c4
ARG ARDUINO_CLI_ARM64=99d1399218d0ff6979356c922a90758829537ca69835dc0cd85244cf6bb985c6
ARG ARDUINO_AVR=1.8.8
ARG SERVO=1.3.0
ARG LIQUID_CRYSTAL_I2C=1.1.2
ENV ARDUINO_DIRECTORIES_DATA=/opt/arduino/data \
    ARDUINO_DIRECTORIES_USER=/opt/arduino/user \
    ARDUINO_DIRECTORIES_DOWNLOADS=/opt/arduino/downloads \
    ARDUINO_BUILD_CACHE_PATH=/opt/arduino/cache \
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
    && tar -xzf /tmp/cli.tar.gz -C /usr/local/bin arduino-cli \
    && arduino-cli core update-index \
    && arduino-cli core install "arduino:avr@$ARDUINO_AVR" \
    && arduino-cli lib install "Servo@$SERVO" "LiquidCrystal I2C@$LIQUID_CRYSTAL_I2C" \
    && mkdir -p /tmp/blank \
    && printf 'void setup() {}\nvoid loop() {}\n' > /tmp/blank/blank.ino \
    && arduino-cli compile --fqbn arduino:avr:uno --build-path /tmp/blank/build /tmp/blank \
    && rm -rf /tmp/cli.tar.gz /tmp/blank /opt/arduino/downloads /var/lib/apt/lists/* \
    && chmod -R a+rwX /opt/arduino
WORKDIR /work
