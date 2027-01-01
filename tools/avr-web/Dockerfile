# The compiler of the page: avr-gcc and its binutils built to WebAssembly, and
# the files they compile a program for an Uno, a Nano or a Mega with. A browser fetches them and
# compiles by itself, with no server: docs/compiling-in-the-page.md.
#
# It has three parts, each of which can be made alone, side by side:
#
#     docker build -t protobench-avr-tools tools/avr-tools
#     for part in gcc binutils files; do
#         docker build --target $part --output out tools/avr-web
#     done
#
# GCC takes some twenty minutes, so this is made by
# .github/workflows/browser-compiler.yml when something here changes, and
# scripts/web.sh fetches what it left.
#
# The versions are those of the container of tools/avr-tools, which is what
# makes a program in C the same here and there, to the last byte.
FROM emscripten/emsdk:4.0.23@sha256:835a0e39f40a84d0b754d946d70c2da62239dad2c9cd5d9316f246a12f399f42 AS emsdk

FROM debian:trixie-slim AS base
# The avr-gcc and the binutils here are asked, as GCC is configured, what the
# assembler of the chip can do.
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl xz-utils bison flex texinfo m4 file python3 \
    gcc-avr binutils-avr \
    && rm -rf /var/lib/apt/lists/*
COPY --from=emsdk /emsdk /emsdk
ENV EMSDK=/emsdk EM_CONFIG=/emsdk/.emscripten \
    PATH=/emsdk:/emsdk/upstream/emscripten:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    CC_FOR_BUILD=gcc CXX_FOR_BUILD=g++
# Emscripten declares it and does not have it: libiberty is not to write its own.
ENV ac_cv_func_psignal=yes
# How each tool is linked: a module a worker makes anew for each step, with a
# file system of its own in memory. What only starting other programs needs is
# not there, and is never called.
ENV LINKED="-O2 -sMODULARIZE -sEXPORT_ES6 -sENVIRONMENT=web,worker,node -sALLOW_MEMORY_GROWTH \
    -sINITIAL_MEMORY=33554432 -sSTACK_SIZE=8388608 -sFORCE_FILESYSTEM -sINVOKE_RUN=0 -sEXIT_RUNTIME=1 \
    -sEXPORTED_RUNTIME_METHODS=FS,callMain -sERROR_ON_UNDEFINED_SYMBOLS=0"
WORKDIR /src
# `fetch <address> <sha256>`: a file of the GNU project, unpacked here.
RUN printf '%s\n' '#!/bin/sh' 'set -e' \
    'curl -fsSL --retry 5 --retry-all-errors -o archive "$1"' \
    'echo "$2  archive" | sha256sum -c -' \
    'tar -xf archive && rm archive' > /usr/local/bin/fetch \
    && chmod 755 /usr/local/bin/fetch

FROM base AS binutils-built
RUN fetch https://ftp.gnu.org/gnu/binutils/binutils-2.43.1.tar.xz \
    13f74202a3c4c51118b797a39ea4200d3f6cfbe224da6d1d95bb938480132dfd
RUN mkdir /build && cd /build \
    && emconfigure /src/binutils-2.43.1/configure --build=x86_64-linux-gnu --host=wasm32-unknown-emscripten \
        --target=avr --disable-nls --disable-gdb --disable-gdbserver --disable-sim --disable-gprof \
        --disable-gprofng --disable-gold --disable-plugins --disable-shared --disable-werror \
        --without-zstd --without-debuginfod MAKEINFO=true \
        CFLAGS=-O2 CXXFLAGS=-O2 \
    && make -j"$(nproc)" configure-host MAKEINFO=true \
    && make -k -j"$(nproc)" all-gas all-ld MAKEINFO=true
# What was built is linked once more, now as a page takes it.
RUN cd /build && rm gas/as-new ld/ld-new \
    && make -C gas as-new LDFLAGS="$LINKED" MAKEINFO=true \
    && make -C ld ld-new LDFLAGS="$LINKED" MAKEINFO=true \
    && mkdir /out && cp gas/as-new /out/as.js && cp gas/as-new.wasm /out/as.wasm \
    && cp ld/ld-new /out/ld.js && cp ld/ld-new.wasm /out/ld.wasm \
    && sed -i 's/as-new\.wasm/as.wasm/g' /out/as.js && sed -i 's/ld-new\.wasm/ld.wasm/g' /out/ld.js \
    && gzip -9n /out/*.wasm && ls -l /out

FROM scratch AS binutils
COPY --from=binutils-built /out /

FROM base AS gcc-source
RUN fetch https://ftp.gnu.org/gnu/gmp/gmp-6.3.0.tar.xz \
        a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898 \
    && fetch https://ftp.gnu.org/gnu/mpfr/mpfr-4.2.1.tar.xz \
        277807353a6726978996945af13e52829e3abd7a9a5b7fb2793894e18f1fcbb2 \
    && fetch https://ftp.gnu.org/gnu/mpc/mpc-1.3.1.tar.gz \
        ab642492f5cf882b74aa0cb730cd410a81edcdbec895183ce930e706c1c759b8 \
    && fetch https://ftp.gnu.org/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz \
        a7b39bc69cbf9e25826c5a60ab26477001f7c08d85cec04bc0e29cabed6f3cc9

FROM gcc-source AS gcc-built
RUN cd gmp-6.3.0 && emconfigure ./configure --host=none --disable-assembly --disable-shared \
        --prefix=/opt/host CFLAGS=-O2 && make -j"$(nproc)" && make install \
    && cd ../mpfr-4.2.1 && emconfigure ./configure --host=none --disable-shared --with-gmp=/opt/host \
        --prefix=/opt/host CFLAGS=-O2 && make -j"$(nproc)" && make install \
    && cd ../mpc-1.3.1 && emconfigure ./configure --host=none --disable-shared --with-gmp=/opt/host \
        --with-mpfr=/opt/host --prefix=/opt/host CFLAGS=-O2 && make -j"$(nproc)" && make install
# The compilers alone: the driver that would start them one after another has
# no use where a program cannot start another. Memory is asked for piece by
# piece, since here it cannot be given back in parts.
RUN mkdir /build && cd /build \
    && gcc_cv_func_mmap_anon=no gcc_cv_func_mmap_dev_zero=no gcc_cv_func_mmap_file=no \
        ac_cv_func_mmap=no \
        emconfigure /src/gcc-14.2.0/configure --build=x86_64-linux-gnu --host=wasm32-unknown-emscripten \
        --target=avr --enable-languages=c,c++ --with-gmp=/opt/host --with-mpfr=/opt/host \
        --with-mpc=/opt/host --without-isl --without-zstd --disable-nls --disable-lto --disable-plugin \
        --disable-libssp --disable-libcc1 --disable-shared --disable-bootstrap --with-dwarf2 \
        MAKEINFO=true CFLAGS=-O2 CXXFLAGS=-O2 \
    && export gcc_cv_func_mmap_anon=no gcc_cv_func_mmap_dev_zero=no gcc_cv_func_mmap_file=no \
    && make -j"$(nproc)" MAKEINFO=true all-build all-libiberty all-libcpp all-libdecnumber \
        all-libbacktrace all-libcody all-zlib \
    && make MAKEINFO=true configure-gcc
# What writes a part of the sources runs on this side, and is compiled for it.
RUN cd /build/gcc && make -k -j"$(nproc)" MAKEINFO=true LDFLAGS="$LINKED" \
        CC_FOR_BUILD=gcc CXX_FOR_BUILD=g++ CFLAGS_FOR_BUILD=-O2 CXXFLAGS_FOR_BUILD=-O2 cc1 cc1plus \
    && mkdir /out && for tool in cc1 cc1plus; do \
        cp $tool /out/$tool.js && cp $tool.wasm /out/ || exit 1; \
    done && gzip -9n /out/*.wasm && ls -l /out

FROM scratch AS gcc
COPY --from=gcc-built /out /

# The same sources compiled for this side, which nobody is given: what the
# compiler of the page writes is held to what this one writes. The avr-gcc of a
# distribution has fixes of after the release, and chooses otherwise at times.
FROM gcc-source AS native-built
RUN apt-get update && apt-get install -y --no-install-recommends libgmp-dev libmpfr-dev libmpc-dev \
    && rm -rf /var/lib/apt/lists/*
RUN mkdir /build && cd /build \
    && /src/gcc-14.2.0/configure --build=x86_64-linux-gnu --target=avr --enable-languages=c,c++ \
        --without-isl --without-zstd --disable-nls --disable-lto --disable-plugin --disable-libssp \
        --disable-libcc1 --disable-shared --disable-bootstrap --with-dwarf2 \
        MAKEINFO=true CFLAGS=-O2 CXXFLAGS=-O2 \
    && make -j"$(nproc)" MAKEINFO=true all-build all-libiberty all-libcpp all-libdecnumber \
        all-libbacktrace all-libcody all-zlib \
    && make MAKEINFO=true configure-gcc \
    && make -C gcc -j"$(nproc)" MAKEINFO=true LDFLAGS=-static cc1 \
    && mkdir /out && strip -o /out/cc1 gcc/cc1

FROM scratch AS native
COPY --from=native-built /out /

# The headers, the C library, the Arduino core and the libraries, compiled by
# the same avr-gcc on this side, where it is quick.
FROM protobench-avr-tools AS files-built
RUN apt-get update && apt-get install -y --no-install-recommends python3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=emsdk /emsdk/upstream/emscripten/LICENSE /licenses/emscripten
COPY pack.py /pack.py
RUN python3 -I /pack.py /out && ls -l /out

FROM scratch AS files
COPY --from=files-built /out /
