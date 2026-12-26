# Needs simavr's headers and library (Debian and Ubuntu: libsimavr-dev libelf-dev).
simavr-bridge: bridge.c
	$(CC) -O2 -Wall -Wextra -o $@ $< -lsimavr -lelf

.PHONY: clean
clean:
	rm -f simavr-bridge
