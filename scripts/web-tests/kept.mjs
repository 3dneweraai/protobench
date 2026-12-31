// A project that is the person's own goes to GitHub by itself, some twenty
// seconds after it stops changing. Here GitHub does not know who asks.

import { read } from "../web-page.mjs";

export const order = 90;

export const test = async (web) => {
  // The blink with another resistor.
  const project = JSON.parse(await read("examples/blink/blink.json"));
  project.parts[0].ohms = 330;
  await web.open({ project });
  for (let tries = 0; !web.asked.length; tries++) {
    if (tries > 60) throw new Error("the project was not sent to GitHub");
    await new Promise((later) => setTimeout(later, 1000));
  }
  const [{ url, method, headers }] = web.asked;
  const header = (name) =>
    Object.entries(headers).find(([key]) => key.toLowerCase() === name)?.[1];
  const sent = [method, url, header("authorization"), header("accept"), header("x-github-api-version")];
  const expected = [
    "GET", "https://api.github.com/repos/ada/blink-with-a-button",
    `Bearer ${web.account.token}`, "application/vnd.github+json", "2022-11-28",
  ];
  if (JSON.stringify(sent) !== JSON.stringify(expected)) {
    throw new Error(`GitHub was asked ${JSON.stringify(sent)}, not ${JSON.stringify(expected)}`);
  }
  // Until GitHub has it, the page keeps the versions of it itself.
  const slow = { tries: 20, every: 500 };
  await web.until(`Object.keys(localStorage)
    .filter((key) => key.startsWith("protobench.history."))
    .flatMap((key) => JSON.parse(localStorage.getItem(key)).texts)
    .some((text) => text.startsWith("{") && JSON.parse(text).parts?.[0]?.ohms === 330)`,
  "the page kept no version of the project", slow);
  // GitHub said it does not know the token: the page heard it, and forgot the
  // account.
  await web.until("localStorage.getItem('protobench.account') === null", "the page did not hear what GitHub said", slow);
};
