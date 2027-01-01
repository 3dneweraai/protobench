// What most sketches for a board with Wi-Fi do: it joins a network, asks a
// service for something, talks to a broker, and serves a page with a light to
// turn on and off and a form that dims another.
#include <HTTPClient.h>
#include <PubSubClient.h>
#include <WebServer.h>
#include <WiFi.h>

const int LIGHT = 3, DIMMED = 4;

WebServer server(80);
WiFiClient wire;
PubSubClient broker(wire);
int level = 0;

void dim(int to) {
  level = constrain(to, 0, 255);
  ledcWrite(DIMMED, level);
  Serial.printf("level %d\n", level);
}

void heard(char *topic, byte *text, unsigned int length) {
  dim(String((char *)text, length).toInt());
}

void page() {
  String text = "<!DOCTYPE html><html><head><title>Lights</title></head><body>";
  text += "<h1>Lights</h1><p>The light is <b>";
  text += digitalRead(LIGHT) ? "on" : "off";
  text += "</b></p><p><a href=\"/on\"><button>Turn on</button></a> ";
  text += "<a href=\"/off\"><button>Turn off</button></a></p>";
  text += "<form action=\"/dim\" method=\"post\">Level: <input name=\"level\" value=\"";
  text += level;
  text += "\"> <input type=\"submit\" value=\"Dim\"></form></body></html>";
  server.send(200, "text/html", text);
}

void turn(int to) {
  digitalWrite(LIGHT, to);
  broker.publish("home/light", to ? "on" : "off");
  server.sendHeader("Location", "/");
  server.send(303);
}

void setup() {
  Serial.begin(115200);
  pinMode(LIGHT, OUTPUT);
  ledcAttach(DIMMED, 1000, 8);
  WiFi.begin("home", "a good password");
  while (WiFi.status() != WL_CONNECTED) delay(50);
  Serial.println(WiFi.localIP());

  HTTPClient web;
  web.begin("http://api.example.com/level");
  int code = web.GET();
  String text = web.getString();
  Serial.printf("%d %s\n", code, text.c_str());
  if (code == 200) dim(text.toInt());
  web.end();

  broker.setServer("mqtt.example.com", 1883);
  broker.setCallback(heard);
  broker.connect("board");
  broker.subscribe("home/level");

  server.on("/", page);
  server.on("/on", [] { turn(HIGH); });
  server.on("/off", [] { turn(LOW); });
  server.on("/dim", HTTP_POST, [] {
    dim(server.arg("level").toInt());
    page();
  });
  server.begin();
  Serial.println("serving");
}

void loop() {
  server.handleClient();
  broker.loop();
  delay(1);
}
