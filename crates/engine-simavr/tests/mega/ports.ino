// Talks on its four serial ports at once, each at a rate of its own, and
// sends back on each what it hears there, one more.
HardwareSerial *const ports[] = {&Serial, &Serial1, &Serial2, &Serial3};
const long rates[] = {115200, 57600, 38400, 9600};

void setup() {
  for (byte n = 0; n < 4; n++) {
    ports[n]->begin(rates[n]);
    ports[n]->print("port ");
    ports[n]->println(n);
  }
}

void loop() {
  for (HardwareSerial *port : ports) {
    if (port->available()) port->write(port->read() + 1);
  }
}
