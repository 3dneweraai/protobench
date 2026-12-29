# avr-gcc, for a computer that does not have it, and what the simavr bridge
# needs to be built:
#
#     docker build -t protobench-avr-tools tools/avr-tools
#
# `protobench mcp` compiles firmware in it when there is no avr-gcc to run.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc libc6-dev make libsimavr-dev libelf-dev zlib1g-dev libzstd-dev \
    gcc-avr avr-libc binutils-avr \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /work
