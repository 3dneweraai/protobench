# `protobench mcp --http --hosted` in a container, as docs/mcp-hosting.md
# tells it. From the top of the repository:
#
#     docker build -f tools/mcp-host/Dockerfile -t protobench-mcp .
#
# It compiles firmware by asking Docker for a container of the image that
# tools/avr-tools makes, so it is given the socket of a Docker when it runs.
# The threat model in that document says what that means: read it first.
FROM rust:1-trixie AS build
# The sound of the bench is linked against ALSA, though a server plays none.
RUN apt-get update && apt-get install -y --no-install-recommends \
    libasound2-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p protobench

FROM debian:trixie-slim
# The command that talks to Docker, and Mesa's lavapipe, which draws the
# pictures of `run` with no graphics card.
RUN apt-get update && apt-get install -y --no-install-recommends \
    docker-cli libasound2t64 mesa-vulkan-drivers \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --user-group --no-create-home --shell /usr/sbin/nologin bench
COPY --from=build /src/target/release/protobench /usr/local/bin/protobench
# How the house's server starts it: the server takes this folder out of the
# image of a release, so the program and its start are one thing.
COPY deploy/ /deploy/
# The root is only read: what wants to write a file has /tmp.
ENV HOME=/tmp DOCKER_CONFIG=/tmp/.docker XDG_CACHE_HOME=/tmp/.cache
USER 10001:10001
EXPOSE 8787
ENTRYPOINT ["protobench"]
CMD ["mcp", "--help"]
