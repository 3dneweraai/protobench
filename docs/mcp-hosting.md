# The bench over HTTP, and hosting it

`protobench mcp` speaks to one assistant on its standard input and output.
`protobench mcp --http` gives the same tools over HTTP, so an assistant
that is somewhere else can reach it: the one of a person who only has the
page in a browser, and nothing installed.

This tells how it works, what it defends against and what it does not, and
how to run it in a container. It does not put it on the internet: that is a
decision to take after reading [the threat model](#the-threat-model).

## On your own computer

```sh
protobench mcp --http 127.0.0.1:8787
```

The bench is then at `http://127.0.0.1:8787/mcp`, with the files of this
computer and the window, as on standard input and output. With Claude Code:

```sh
claude mcp add --transport http protobench http://127.0.0.1:8787/mcp
```

Like this it listens on this computer only, and refuses to start on an address
other computers reach: its tools write files wherever they are told. Any
program on this computer can call it, and so can anybody else who is logged
in to it: on a computer you share, give it a token, as told below.

## For people it does not know

```sh
docker build -t protobench-avr-tools tools/avr-tools
protobench mcp --http 127.0.0.1:8787 --hosted \
    --root /var/lib/protobench/sessions \
    --page https://example.org/protobench/
```

With `--hosted` nobody is given a file of the computer it runs on:

- Each client gets a **session** at `initialize`, and a folder of its own under
  `--root`. The folder is named by the server, with 128 random bits.
- `path` is the **name** of a project in that folder, such as `night-light`:
  up to 64 letters, digits, `-` and `_`. Anything else is refused: `..`, a
  folder, a whole path, `~`, a dot, a name Windows keeps for a device. What is
  in the folder under that name has to be a plain file: a link is not
  followed. A project is read with the firmware `build` wrote for it and no
  other.
- `read` and `run` of `example:<name>` work as always.
- `run` with `"continue": true` goes on from the last run of the same session.
  The server keeps the last run of 8 sessions, the newest; the others start
  from power-on again.
- `show` opens no window. It answers a **link** that opens the project in the
  page: see [the page](#what-the-page-does-with-a-link).
- A tool that is not there says so in [its page](tools/): the ones that reach
  what is on this computer, and the versions, which a session does not keep.
- Firmware is compiled in a container that is made for that one compile and
  thrown away: see [compiling](#compiling-the-code-of-a-stranger).
- A session that nobody called for an hour is forgotten with its folder, and
  one that never built a project after 5 minutes. So is every session when the
  server stops: what a stopped server left under `--root` is removed by the
  next one, and only folders it named itself. A root is for one server: two on
  the same one would remove each other's.

| Option | What it sets | When left out |
| --- | --- | --- |
| `--http ADDRESS` | Where it listens. | Standard input and output. |
| `--hosted` | For strangers: no file of this computer. | With its files. |
| `--root FOLDER` | Where the sessions are kept. Needed with `--hosted`. | |
| `--page URL` | The Protobench page that shows a project. Needed with `--hosted`. | |
| `--public URL` | The address the server is reached at from elsewhere, such as `https://bench.example.org`. Links are made with it, and requests that name it in `Host` are answered. | `http://` and the address it listens on, when that is on this computer. |
| `--origin ORIGIN` | A page that may call `/mcp` from a browser, such as `https://app.example.org`. Once for each. | No page may. |
| `--token-file FILE` | A file with the token every caller has to send. `PROTOBENCH_MCP_TOKEN` gives it too. | Nobody is asked for one. |
| `--sessions N` | Sessions at once. | 64 |
| `--per-address N` | Sessions at once of one client address. | 8 |
| `--address-header NAME` | The header in which the proxy in front tells the address of the client, such as `X-Forwarded-For` or `CF-Connecting-IP`: see [behind a proxy](#behind-a-proxy). | The address at the other end of the connection. |
| `--idle SECONDS` | How long a session lasts with no call. One that built nothing lasts 5 minutes, or this when it is less. | 3600 |
| `--projects N` | Projects a session keeps. | 16 |
| `--at-once N` | Runs and compiles at once, of all sessions. | 2 |
| `--rate N` | Runs and compiles a session may ask for in a minute. | 12 |

A token is 16 letters or more, with no space: `openssl rand -hex 32` makes
one. A client sends it as `Authorization: Bearer <token>`, and without it is
answered 401. It is one secret for everybody who is let in, not a login: the
sign-in with OAuth that the protocol also describes is not there.

```sh
claude mcp add --transport http protobench https://bench.example.org/mcp \
    --header "Authorization: Bearer $TOKEN"
```

### Behind a proxy

Sessions are counted by the address of the client, and 8 at once are the most
of one. Behind a proxy every connection comes from the proxy, so all clients
would share those 8: name the header the proxy tells the client's address in.

```sh
protobench mcp --http 127.0.0.1:8787 --hosted … \
    --public https://bench.example.org --address-header X-Forwarded-For
```

Of a header with many addresses the last one is taken, which is the one the
proxy in front added: what is before it was sent by whoever asked. With two
proxies in line, name a header that the outer one sets and the inner one
leaves as it is. Name a header only when the proxy always sets it, and nobody
reaches the server but through the proxy: otherwise a client writes there
what it likes. With none named, these headers are not looked at, and the
server says so when it starts with a `--public` that is `https`.

Of IPv6, the first 64 bits are counted as one client. Many people can share
one address, in an office or through an assistant that calls from its own
servers: `--per-address` is then to be raised.

## What is spoken

The Streamable HTTP transport of the Model Context Protocol, as its revision
2025-06-18 tells it, with one address, `/mcp`:

| Request | Answer |
| --- | --- |
| `POST /mcp` with a request | 200 and its reply, as `application/json`. |
| `POST /mcp` with a notification or a reply | 202 and nothing. |
| `POST /mcp` with what is no message | 400 and an error of JSON-RPC. |
| `GET /mcp` | 405: the server never tells anything by itself, so there is no stream to listen to. |
| `DELETE /mcp` with `Mcp-Session-Id` | 204, and the session is gone. 405 when not hosted. |
| `GET /shared/<key>/<name>` | Hosted: a project of a session, for the page. |
| `GET /health` | 200 and `ok`. |

- **Sessions.** Hosted, the reply to `initialize` comes with `Mcp-Session-Id`,
  256 random bits. Every request after it sends it back. Without it the answer
  is 400, and with one that is unknown or was forgotten, 404: the client then
  starts again with `initialize`, as the protocol tells it to. Not hosted,
  there are no sessions.
- **`MCP-Protocol-Version`**, when sent, has to be 2025-06-18, 2025-03-26 or
  2024-11-05. Anything else is answered 400.
- **`Origin`**, which a browser sends for the page that asks, has to be one
  named with `--origin`. Any other is answered 403. A request with no
  `Origin` does not come from a page.
- **`Host`** has to name this computer (`localhost`, `127.0.0.1`, `[::1]`) or
  the host of `--public`. Any other is answered 403. Together with `Origin`
  this is what stops a page from reaching a server on your own computer by
  making the browser take it for its own site (DNS rebinding).
- **`Content-Type`** has to be `application/json`, which a page cannot send
  across sites without asking first.

The revision 2026-07-28 of the protocol takes sessions out of the transport.
This server does not speak it yet: it answers `initialize` with 2025-06-18.

It is HTTP/1.1 on the sockets of the standard library and nothing else: one
request a connection, one thread a connection. It does not encrypt. Where it
is reached from another computer, a proxy in front of it does (Caddy, nginx,
a tunnel), and the server stays on `127.0.0.1` behind it.

## What the page does with a link

`show` answers, for a project `lamp`:

```
https://example.org/protobench/?from=http://127.0.0.1:8787/shared/5f0c…/lamp
```

That is `--page`, and in its query `from`, the address of the project on the
server: `--public`, `/shared/`, a key of the session and the name. The key is
128 random bits of its own. It is not the id of the session: who has a link
reads the projects of that session by their names, and can do nothing else.

A `GET` of that address answers one JSON text, with `Access-Control-Allow-
Origin` set to the origin of `--page`, so the page may read it:

```json
{
  "format": 1,
  "project": { "format": 1, "name": "Lamp", "firmware": "lamp.hex", "parts": [] },
  "hex": ":100000000C9434000C943E00…\n:00000001FF\n",
  "code": "#include <avr/io.h>\nint main(void) { … }"
}
```

- `format` is 1. A page refuses one that is newer than it knows.
- `project` is the project file as it is.
- `hex` is its firmware, in Intel HEX, whatever name `project.firmware` has.
- `code` is what it was compiled from, plain C or an Arduino sketch. It is
  left out when there is none.

`protobench::Bundle::read` reads that text into a project and its program, in
a browser too. What the page does with the link is in
`crates/app/src/sent.rs`:

1. **It asks.** At start, when the query has `from`, the page fetches that
   address with no credentials and `cache: "no-cache"`. The address may be
   written as it is or as a query writes it (`https%3A%2F%2F…`).
2. **It shows the project.** The answer is read with `Bundle::read`, built,
   and put on the bench in place of what was there, with all of it in the
   window and running. `code` is kept as its source. It is a visit, as a
   project opened by `?open=owner/name` is: with nobody connected it is still
   seen and played with, and nothing asks for an account before the person
   asks to build.
3. **It says when nothing comes.** An address that does not answer, answers
   404 (the session ended), or answers what is no project that builds: the
   window says which, and the bench is what the page would have opened
   without the link.
4. **It takes nothing from the person.** What the page kept from last time
   stays kept while the project is only looked at, and undo brings it back.
   Once something is built on it, it is the person's: it is kept as any
   project is, it goes to their GitHub when they have one connected, and it
   no longer depends on the session.
5. **It follows.** While the page is seen and the project is only looked at,
   the address is asked again every 3 seconds. The browser sends the `ETag`
   back by itself and is answered 304, and the page takes a text that is the
   same as the last for nothing new. Another text is what `build` made next:
   it takes the place of the one before, so a person watches the circuit
   change as the assistant works. It stops for good when something is built
   on the project, when something else is put on the bench, when the session
   ends (that is said once, and what was built last stays), and after eight
   times in a row with no answer, each wait twice the one before up to 24 s.

Once the project is open, `from` is taken out of the address of the page with
`history.replaceState`: the link is a key to the session, and an address is
what people copy to send on. So loading the page again shows what the page
keeps, not the link: the link itself opens the project again for as long as
the session lives. A link that opened nothing stays in the address.

### Which addresses the page asks

Anyone writes a link, so `from` is read strictly, and what does not fit is
said in the window and asked for nothing:

- `https://` and a host that is a name or numbers with dots, with a port or
  none: any host. The page is not kept to the house's own server, because
  anyone may host a bench (`--public`), and because the file is only data: it
  is read, built as any project is, and shown as a visit.
- `http://` only for this computer, `localhost`, `127.0.0.1` or `[::1]`, where
  a server run by hand is. Any other `http` is refused: nothing says it is who
  it says.
- No other scheme, no name and password, no `#`, nothing that does not show,
  and at most 2048 bytes.

What this leaves a link able to do, and what it cannot:

- **It makes the browser of who opens it send one `GET`** to a host the link
  names, with no cookie and no header of the page's: what any picture in any
  page does. The page reads the answer only if that host allows it (CORS).
- **It shows what a stranger wrote**: a name, an author, a circuit, the text
  of a program. They are drawn as text and built by the same code as any
  project file, and a text of more than 4 MB is not taken.
- **It writes nothing of the person's.** The project is in no repository,
  whatever it says of itself, so no change to it is written to one the person
  has. Only looked at, it does not go to GitHub and does not replace what the
  page keeps.

A page served over `https` may read `http://127.0.0.1` in Chrome and Firefox,
which trust this computer; Safari does not. A server for others is behind
`https` anyway.

## Compiling the code of a stranger

Compiling runs nothing of the program, but the compiler reads any file its
source names (`#include "/etc/passwd"`, `.incbin`), and can be made to take
all the memory and time there is. So, hosted, each compile is one

```
docker run --rm --interactive --pull never --network none --ipc none
    --read-only --cap-drop ALL --security-opt no-new-privileges
    --user 65534:65534 --pids-limit 64 --memory 384m --memory-swap 384m
    --cpus 1 --ulimit core=0 --ulimit nofile=256 --ulimit fsize=8388608
    --log-driver none --tmpfs /work:rw,noexec,nosuid,nodev,size=16m,mode=1777
    protobench-avr-tools timeout -s KILL 20 sh -c '…'
```

- The source goes in by standard input and the program comes out by standard
  output. **No folder of the computer is given to it**, so there is nothing of
  the computer for an `#include` to read: only the image.
- It has no network, a root that is only read, 16 MB of memory to write in,
  and it runs as nobody, with no capability and no way to get one.
- 384 MB, one processor, 64 processes, 20 seconds. The server waits 25, then
  stops the container itself. The most a library asks for is 235 MB, U8g2.
- 64 kB of source at most go in. 256 kB of program and 64 kB of what the
  compiler says are listened to; past that the container is stopped.
- The image is never fetched: `--pull never`. One that is not on the computer
  is not looked for under that name anywhere else.
- A sketch is shut in the same way, with the same limits: only what runs
  inside is arduino-cli and not avr-gcc. It has the Arduino core and the
  libraries the image was made with, and fetches no other. The core and the
  largest libraries are compiled once, when the image is made, and are part of
  it, which is only read: what one person compiles is never found by another.

The compiler of the computer itself is never used when hosted, even when
there is one. `PROTOBENCH_AVR_IMAGE` names another image.

## Limits

| What | The most |
| --- | --- |
| Connections at once | 64. One more is answered 503. |
| The first line and headers of a request | 8 kB, 64 headers, 10 s to come. |
| The body of a request | 256 kB, told ahead in `Content-Length`, 20 s to come. |
| An answer | 30 s to be taken. |
| Sessions | 64 (`--sessions`). One more `initialize` is answered 503. |
| Sessions of one address | 8 (`--per-address`). One more is answered 429. |
| A session with no call | 1 hour (`--idle`), and 5 minutes when it built nothing. |
| Projects of a session | 16 (`--projects`), 2 MB in all. |
| A `build` | 80 parts, 200 nets, 400 wires, 64 kB of source. |
| A `run` | 64 steps, 120 s of the circuit's time, 40 s on the clock. |
| Runs kept to go on from | 1 a session, 8 in all. |
| Runs and compiles at once | 2 (`--at-once`). One more waits 15 s, then is refused. |
| Runs and compiles of a session | 12 a minute (`--rate`). |

A body that comes in pieces (`Transfer-Encoding`) is not taken. A request
that asks for more than its limit is refused before any work is done for it.

## The threat model

What there is to lose: the computer the server runs on, and whatever else it
reaches; its processor, memory and disk; the projects of the people using
it; and, for a person running it at home, their own files.

Who may try: anybody who can send it a request, which hosted in public is
anybody at all; a page open in the browser of whoever runs it at home; and a
person with a link somebody gave them.

### What is defended

| Somebody tries to | What stops it |
| --- | --- |
| Read or write a file of the computer through `path`. | Hosted, `path` is one word, checked letter by letter, joined to a folder the server named. No name leads anywhere else, and the test tries the ones that would. |
| Get out through a link left in a folder. | What is there under a name has to be a plain file, and the folder of a session a real folder right under the root. |
| Get out through the firmware a project names. | A project is read only with the `.hex` of its own name. |
| Read the project of someone else. | A session only sees its folder, and is found only by its id: 256 random bits from the system. A link has a key of its own, which reads and nothing more. |
| Learn where things are on the computer. | The folder of a session is taken out of every answer. What goes wrong with Docker is written to the log of the server, not to the caller. |
| Read files of the computer by compiling (`#include`, `.incbin`). | The compiler runs in a container that is given no folder: see above. |
| Reach the network, or the computer, from the compiler. | No network, no capabilities, nobody, a root that is only read. A compiler that was taken over is still in that container. |
| Take all the processor, memory or disk by compiling. | Limits on each, and a container that is stopped when it is late or loud. |
| Take all the processor by running. | 40 s a run, 2 at once, 12 a minute a session, and a limit on what a call may name. |
| Fill the disk. | 16 projects and 2 MB a session, 64 sessions: 128 MB at the very most. |
| Take every session. | 8 at once an address, and 5 minutes for one that built nothing. |
| Hold connections open with slow requests. | A time for the head, the body and the answer of each, and 64 at once. |
| Send something huge. | 8 kB of headers and 256 kB of body, refused before they are read. |
| Have a page in the browser call a server on your own computer. | `Origin`, `Host` and `Content-Type`, as told above. |
| Use a server that is meant for a few. | The token, compared whole in the same time whatever is wrong with it. |
| Make the server fetch an image from somewhere. | `--pull never`. |
| Bring the server down with a request that makes it fail. | What fails in answering one request ends that one, with 500. The code has no `unsafe`. |

### What is not defended

- **Whoever takes over the server takes Docker with it.** The server starts
  containers, so it talks to Docker, and on most computers that is as good as
  being root. Nothing a caller sends goes into the command it gives Docker:
  the source goes by standard input. But a mistake in the server would be
  that serious. Running it against a Docker that has no root (rootless), or
  on a machine that does nothing else, takes this down to that user or that
  machine. This was not tried here.
- **It does not encrypt.** Without a proxy that does, a session id, a token
  and every project cross the network for anyone on the way to read.
- **An address is not a person.** Whoever has many addresses can still take
  all 64 sessions: 8 of them are enough. And one person can keep both turns to
  run busy, and the others are refused until that person stops. Limiting how
  fast an address asks belongs to the proxy; a token keeps strangers out.
- **A link is a key.** Who has it reads those projects until the session
  ends. It is in the address bar of whoever opens it until the project is
  open, and may stay in the history of their browser.
- **The kernel.** A container is not a machine of its own. A fault in the
  kernel or in Docker lets a compiler that was taken over out. Keeping both
  up to date is the defense, or a machine that holds nothing else.
- **What a project says.** A name, an author, the text of a program: they are
  kept and given back as they came. The page that shows them must treat them
  as text from a stranger.
- **Many small requests.** Each is cheap and limited, but nothing counts them
  all: `parts`, `read` and `build` with no `code` are not rate limited. 64
  connections at once is the only lid.
- **Nothing is kept.** Sessions live in memory. A restart ends them all.
  This is a bench to try things on, not a place to keep them.
- **Signing in.** There is one token for everybody, or none. A client that
  only connects with OAuth, as some do for a server on the internet, cannot
  use the token.

## In a container

`tools/mcp-host` has a `Dockerfile` for the server and a `compose.yaml` that
runs it for this computer only: the port is published on `127.0.0.1` and
nowhere else.

```sh
docker build -t protobench-avr-tools tools/avr-tools
cd tools/mcp-host
export PROTOBENCH_PAGE=https://example.org/protobench/
export DOCKER_GID=$(stat -c %g /var/run/docker.sock)
docker compose up --build
```

```yaml
services:
  bench:
    build:
      context: ../..
      dockerfile: tools/mcp-host/Dockerfile
    command:
      - mcp
      - --http
      - 0.0.0.0:8787
      - --hosted
      - --root
      - /sessions
      - --page
      - ${PROTOBENCH_PAGE:?the address of the Protobench page}
      - --public
      - ${PROTOBENCH_PUBLIC:-http://127.0.0.1:8787}
      - --address-header
      - "${PROTOBENCH_ADDRESS_HEADER:-}"
    environment:
      PROTOBENCH_MCP_TOKEN: ${PROTOBENCH_MCP_TOKEN:-}
    ports:
      # This computer only. Never "8787:8787", which is every network.
      - "127.0.0.1:8787:8787"
    volumes:
      - ${DOCKER_SOCKET:-/var/run/docker.sock}:/var/run/docker.sock
    group_add:
      - "${DOCKER_GID:?the group of the Docker socket}"
    tmpfs:
      - /sessions:rw,noexec,nosuid,nodev,size=192m,mode=0700,uid=10001,gid=10001
      - /tmp:rw,noexec,nosuid,nodev,size=16m
    read_only: true
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    pids_limit: 256
    mem_limit: 1g
    cpus: 2
    restart: unless-stopped
```

- Inside the container it listens on every address, as a container has to;
  it is `ports` that keeps it on this computer. `--public` is what a page is
  told to fetch, and has to be an address the browser of the person reaches.
- The sessions are kept in memory, 192 MB of it at most: they do not outlive
  the server anyway.
- The server runs as a user of its own, on a root that is only read, with no
  capability. **But it holds the Docker socket**, to start the containers that
  compile, which run beside it and not inside it. That is the first thing
  [not defended](#what-is-not-defended).
- From inside the container every client comes from Docker's own address, so
  with no `PROTOBENCH_ADDRESS_HEADER` all of them share the 8 sessions of one.
- With `PROTOBENCH_MCP_TOKEN` set, every caller is asked for it.
- Pictures (`"picture": true` of `run`) are drawn by the processor, with
  Mesa's lavapipe, which the image has.

To have it reached from elsewhere, put a proxy that encrypts in front of
`127.0.0.1:8787`, give its address as `PROTOBENCH_PUBLIC` and the header it
tells the client's address in as `PROTOBENCH_ADDRESS_HEADER`, and read the
threat model again first.
