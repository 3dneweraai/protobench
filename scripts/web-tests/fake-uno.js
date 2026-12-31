// An Uno on a USB port of a browser that has none: what a page finds in
// `navigator.serial`, as Chrome has it, with a bootloader behind it that
// answers as optiboot does. `window.uno` tells the test what became of it.
// It understands nothing but at the speed it `speaks`: a Nano may have come with
// an older bootloader, at 57600.
// It runs no program but one: with `uno.table`, what a board says to each line
// of the test of the wiring, it says that once the test program is sent to it.
{
  const FLASH = 0x8000;
  const uno = window.uno = {
    flash: new Uint8Array(FLASH).fill(0xa5), resets: 0, opened: 0, asked: [], table: null, heard: [], isOpen: false, isRunning: true, speaks: 115200,
  };
  const later = (time) => new Promise((done) => setTimeout(done, time));

  // Optiboot, from a reset until it leaves.
  let boot = 0, command = [], address = 0;
  const say = (...bytes) => uno.out?.enqueue(new Uint8Array(bytes));
  // The program that is on it, from when the bootloader leaves.
  let isTester = false, line = "";
  const start = () => {
    uno.isRunning = true;
    isTester = !!uno.table && new TextDecoder("latin1").decode(uno.flash).includes("protobench 1");
    line = "";
  };
  const hear = (byte) => {
    line += String.fromCharCode(byte);
    if (byte !== 10) return;
    uno.heard.push(line);
    say(...new TextEncoder().encode(uno.table[line] ?? ""));
    line = "";
  };
  const reset = async () => {
    const mine = ++boot;
    isTester = false;
    uno.resets += 1;
    uno.isRunning = true;
    command = [];
    // It blinks before it listens.
    await later(450);
    if (mine === boot) uno.isRunning = false;
  };
  const length = ([first, , low]) =>
    ({ 0x41: 3, 0x42: 22, 0x45: 7, 0x55: 4, 0x56: 6, 0x64: 5 + (low ?? 0), 0x74: 5 })[first] ?? 2;
  const take = (byte) => {
    if (isTester) hear(byte);
    if (uno.isRunning || uno.baud !== uno.speaks) return;
    command.push(byte);
    if (command.length < length(command)) return;
    const [first, second, third] = command;
    const data = command.slice(4, -1);
    const ends = command.at(-1) === 0x20;
    command = [];
    if (!ends) {
      start();
      return;
    }
    let answer = [];
    if (first === 0x41) answer = [{ 0x81: 4, 0x82: 4 }[second] ?? 3];
    if (first === 0x51) start();
    if (first === 0x55) address = (second | (third << 8)) * 2;
    if (first === 0x56) answer = [0];
    if (first === 0x75) answer = [0x1e, 0x95, 0x0f];
    if (first === 0x64) uno.flash.set(data, address);
    if (first === 0x74) answer = [...uno.flash.slice(address, address + third)];
    say(0x14, ...answer, 0x10);
  };

  const fault = (name) => { throw new DOMException("made up for this test", name); };
  let isReady = false;
  const port = {
    connected: true,
    readable: null,
    writable: null,
    getInfo: () => ({ usbVendorId: 0x2341, usbProductId: 0x0043 }),
    async open({ baudRate }) {
      if (uno.isOpen) fault("InvalidStateError");
      if (uno.isBusy) fault("NetworkError");
      uno.isOpen = true;
      uno.opened += 1;
      uno.baud = baudRate;
      this.readable = new ReadableStream({
        start(out) { uno.out = out; },
        cancel() { uno.out = null; },
      });
      this.writable = new WritableStream({ write(bytes) { bytes.forEach(take); } });
    },
    async setSignals({ dataTerminalReady }) {
      if (!uno.isOpen) fault("InvalidStateError");
      if (dataTerminalReady && !isReady) reset();
      isReady = dataTerminalReady ?? isReady;
    },
    async close() {
      // As the real one: whoever still holds a stream keeps it open.
      if (this.readable?.locked || this.writable?.locked) throw new TypeError("a stream is locked");
      this.readable = this.writable = null;
      uno.isOpen = false;
      uno.out = null;
    },
  };
  let isAllowed = false;
  Object.defineProperty(navigator, "serial", {
    configurable: true,
    value: {
      async getPorts() { return isAllowed ? [port] : []; },
      async requestPort({ filters }) {
        if (!navigator.userActivation.isActive) fault("SecurityError");
        uno.asked.push(filters);
        isAllowed = true;
        return port;
      },
    },
  });
}
