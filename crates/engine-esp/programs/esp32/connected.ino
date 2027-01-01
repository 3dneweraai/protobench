// Joins a network with a password, fetches a page, tells a broker how it is,
// and does what the broker says. The light on GPIO2 blinks all the while.
#include <WiFi.h>
#include <HTTPClient.h>
#include <PubSubClient.h>

const int LIGHT = 2, DIMMED = 25, BUTTON = 27;

WiFiClient wire;
PubSubClient broker(wire);

void heard(char *topic, byte *text, unsigned int length) {
  int level = 0;
  for (unsigned int n = 0; n < length; n++) level = level * 10 + text[n] - '0';
  ledcWrite(DIMMED, level);
  Serial.printf("%s is %d\n", topic, level);
}

void setup() {
  Serial.begin(115200);
  pinMode(LIGHT, OUTPUT);
  pinMode(BUTTON, INPUT_PULLUP);
  ledcAttach(DIMMED, 1000, 8);
  WiFi.begin("Protobench", "a good password");
  while (WiFi.status() != WL_CONNECTED) {
    delay(50);
    digitalWrite(LIGHT, !digitalRead(LIGHT));
  }
  Serial.println(WiFi.localIP());

  HTTPClient web;
  web.begin("http://web.test/hello");
  int code = web.GET();
  Serial.printf("%d %s\n", code, web.getString().c_str());
  web.end();

  broker.setServer("mqtt.test", 1883);
  broker.setCallback(heard);
  broker.connect("board");
  broker.subscribe("board/light");
  broker.publish("board/state", "here");
}

void loop() {
  static int was = HIGH;
  static unsigned long last;
  broker.loop();
  int is = digitalRead(BUTTON);
  if (is != was) {
    was = is;
    broker.publish("board/button", is ? "up" : "down");
  }
  if (millis() - last >= 100) {
    last = millis();
    digitalWrite(LIGHT, !digitalRead(LIGHT));
  }
  delay(1);
}
