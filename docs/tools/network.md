# `network`

Sets the Wi-Fi around the bench of a project whose board has a radio, and writes
the project: the name and the password the program asks for, and what the web
server on it answers.

```json
{"path": "~/bench/weather.json", "name": "home", "password": "a good password",
 "pages": [{"path": "/weather", "content": "{\"celsius\": 21}"}]}
```

A page at the path of another takes its place, `remove` takes pages away, and a
`password` of `""` leaves the network open. With only `path`, it tells how the
network is set.

All names lead to the server of the bench, so a program that asks
`http://api.example.com/weather` for something gets the page `/weather` from here,
and the MQTT broker is at any name too. Nothing goes to the Internet, and there is
no HTTPS. [The Wi-Fi around the bench](../esp32.md#the-wi-fi-around-the-bench) has
the rest.

[`run`](run.md) tells who joined, what was asked and what was published, and its
steps open the pages the program serves and publish to it.

A project is read by others: the password in it is never one of a real network.
