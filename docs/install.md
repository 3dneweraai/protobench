# Installing Protobench

**English** · [Português](install.pt-BR.md)

One line puts the `protobench` command on a computer, with a compiler for
firmware when there is none. It asks for no password and no administrator. To
try it with nothing installed, there is
[the page](https://protobench.3dneweraai.com/).

**Linux and macOS**, in a terminal:

```sh
curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
```

**Windows**, in PowerShell:

```powershell
irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
```

Then `protobench` opens the window. The first time, it asks for a GitHub
account, free, before anything is built: each project is kept in
[a public repository](open-projects.md#how-a-project-becomes-public) of yours.
The commands ask for none, nor does an assistant by `protobench mcp`. The same
line, run again, updates it.

## What the line does

It fetches the newest [release](https://github.com/3dneweraai/protobench/releases/latest)
for the computer, checks it against the `SHA256SUMS` published with it, sees
that it starts, and only then puts it in its place:

| | The command | The compiler |
| --- | --- | --- |
| Linux | `~/.local/bin` | `~/.local/share/protobench` |
| macOS | `~/.local/bin` | `~/Library/Application Support/protobench` |
| Windows | `%LOCALAPPDATA%\Programs\protobench`, which it adds to your `PATH` | `%LOCALAPPDATA%\protobench` |

On Linux and macOS, when `~/.local/bin` is not on the `PATH`, it says which line
to add, and to which file. The compiler is got by `protobench doctor --fix`:
about 40 MB from Arduino, 215 MB once unpacked. `protobench doctor` tells at any
time what is there and what is missing.

| To | Linux and macOS | Windows, before the line |
| --- | --- | --- |
| leave the compiler for later | `… \| sh -s -- --no-compiler` | `$env:PROTOBENCH_NO_COMPILER = '1'` |
| install one release, and not the newest | `… \| PROTOBENCH_VERSION=v0.1.0 sh` | `$env:PROTOBENCH_VERSION = 'v0.1.0'` |
| put the command in another folder | `… \| PROTOBENCH_INSTALL_DIR=… sh` | `$env:PROTOBENCH_INSTALL_DIR = '…'` |

## What it runs on

- **Linux** on x86-64, with glibc 2.35 or newer: Ubuntu 22.04, Debian 12,
  Fedora 36, or later. It needs the library of ALSA to start, even with no sound:
  a desktop has it, and a server may not. `sudo apt install libasound2t64`
  (`libasound2` before Ubuntu 24.04 and Debian 13), or `sudo dnf install alsa-lib`. To
  unpack the compiler it needs `bzip2`. The window needs a driver that draws by
  Vulkan or OpenGL, which a desktop has too. Where there is no desktop, on Debian
  and Ubuntu, this is all of it:
  `sudo apt install libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libvulkan1 mesa-vulkan-drivers`.
- **macOS** 11 or newer, on Apple silicon and on Intel. On Apple silicon the
  compiler runs with Rosetta, since Arduino builds it for Intel alone:
  `softwareupdate --install-rosetta`, when the doctor says so. Apple keeps
  Rosetta until macOS 27.
- **Windows** 10 or 11, on x86-64. Nothing has to be installed first.

Before it is published, each release is installed and used by a machine of each
kind: Ubuntu 22.04 and 26.04, Debian 12, the newest Fedora, Windows Server 2025,
macOS 15 on Intel and 26 on Apple silicon. The window opens on all of them but
Fedora, where only the commands are tried. Windows 10 and the older macOS should
run it, and nobody saw them do it: [tell us](https://github.com/3dneweraai/protobench/issues).

For any other computer, [build it](#building-it).

## Nobody signed it

A certificate that Apple and Microsoft recognize costs money every year, and
Protobench has none yet. The systems say so, each in its way. The checksum tells
that what arrived is what was published, and not who published it: that is
whoever can publish a release in
[this repository](https://github.com/3dneweraai/protobench), whose
[runs](https://github.com/3dneweraai/protobench/actions/workflows/release.yml)
show how each one was built.

**macOS.** What the line installs opens with no question, since the system only
stops what a browser marks as downloaded. A recent macOS may warn when the line
is pasted in Terminal: it does that for any command. If you download the file
with a browser and open it, macOS says it "could not verify" that it is free of
malware. To let it through, either unpack it in Terminal and take the mark off,

```sh
tar -xzf protobench-aarch64-apple-darwin.tar.gz
xattr -d com.apple.quarantine protobench-aarch64-apple-darwin/protobench
```

or press **Done**, and within the hour go to System Settings, Privacy & Security,
**Open Anyway**. When `xattr` says there is no such attribute, there is nothing
to take off.

**Windows.** What the line installs has no mark of the web, and SmartScreen does
not ask about it. If you download the file with a browser, it says "Windows
protected your PC": **More info**, then **Run anyway**. **Smart App Control**, which
is on in some computers that came with Windows 11, is another thing: it starts no
program that is neither signed nor known, wherever it came from, and lets no
single one through. There Protobench does not start, the line says so and
installs nothing. It can be turned off in Windows Security, App & browser
control, which takes that protection from every program: we do not ask you to.
[The page](https://protobench.3dneweraai.com/) works there, with nothing installed.

## By hand

Take the file of your computer and `SHA256SUMS` from
[the release](https://github.com/3dneweraai/protobench/releases/latest), and check it:
`sha256sum --check --ignore-missing SHA256SUMS` on Linux, `shasum -a 256` and the
file on macOS, `Get-FileHash` and the file on Windows. The only file it needs
is `protobench`, wherever you put it. Beside it are the licenses, and
`THIRD-PARTY-NOTICES.txt`, with the notice of everything that is inside of it.

## Newer ones

The window asks GitHub once a day at most whether there is a newer release, and
only says so: [privacy.md](privacy.md#asking-whether-there-is-a-newer-one).
Nothing is updated by itself.

## Taking it away

Remove the command and the folder of the compiler, both in the table above, and
what Protobench keeps of you: `~/.config/protobench` on Linux,
`~/Library/Application Support/protobench` on macOS, `%APPDATA%\protobench` on
Windows. That one has the versions of the projects that are not on GitHub.

## Building it

With [Rust](https://rustup.rs), on Linux, macOS or Windows:

```sh
cargo install --locked --git https://github.com/3dneweraai/protobench protobench
```

On Linux it needs what sound is built against: `sudo apt install libasound2-dev`
on Debian and Ubuntu. Then `protobench doctor --fix` gets the compiler.
