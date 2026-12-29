// node --test services/github-relay/worker.test.mjs

import assert from "node:assert/strict";
import { test } from "node:test";

import worker from "./worker.js";

const CLIENT = "Ov23lirPPUIqw8rliojY";

// GitHub, as far as this goes: it remembers what it was asked.
const github = (status, body) => {
  const asked = [];
  globalThis.fetch = async (url, init) => {
    asked.push({ url, ...init });
    return new Response(JSON.stringify(body), { status });
  };
  return asked;
};

const post = (path, body) =>
  worker.fetch(new Request(`https://relay.example${path}`, { method: "POST", body }));

test("what a page asks goes to GitHub as it came, and the answer comes back", async () => {
  const asked = github(200, { user_code: "WDJB-MJHT", interval: 5 });
  const body = `client_id=${CLIENT}&scope=public_repo`;
  const answer = await post("/login/device/code", body);
  assert.equal(answer.status, 200);
  assert.deepEqual(await answer.json(), { user_code: "WDJB-MJHT", interval: 5 });
  assert.equal(answer.headers.get("access-control-allow-origin"), "*");
  assert.equal(answer.headers.get("cache-control"), "no-store");
  assert.equal(asked.length, 1);
  assert.equal(asked[0].url, "https://github.com/login/device/code");
  assert.equal(asked[0].method, "POST");
  assert.equal(asked[0].body, body);
  assert.equal(asked[0].headers.Accept, "application/json");
});

test("a no from GitHub is passed on as it is", async () => {
  github(200, { error: "authorization_pending" });
  const body = `client_id=${CLIENT}&device_code=abc&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code`;
  const answer = await post("/login/oauth/access_token", body);
  assert.deepEqual(await answer.json(), { error: "authorization_pending" });
});

test("a browser is given leave to ask", async () => {
  const asked = github(200, {});
  const request = new Request("https://relay.example/login/device/code", { method: "OPTIONS" });
  const answer = await worker.fetch(request);
  assert.equal(answer.status, 204);
  assert.equal(answer.headers.get("access-control-allow-methods"), "POST");
  assert.match(answer.headers.get("access-control-allow-headers"), /x-github-api-version/);
  assert.equal(asked.length, 0);
});

test("it speaks only for Protobench, and only to the two addresses", async () => {
  const asked = github(200, {});
  const other = await post("/login/device/code", "client_id=someone-else&scope=repo");
  assert.equal(other.status, 403);
  const elsewhere = await post("/login/oauth/authorize", `client_id=${CLIENT}`);
  assert.equal(elsewhere.status, 404);
  const api = await post("/user/repos", `client_id=${CLIENT}`);
  assert.equal(api.status, 404);
  const read = await worker.fetch(new Request("https://relay.example/login/device/code"));
  assert.equal(read.status, 405);
  const long = await post("/login/device/code", `client_id=${CLIENT}&x=${"y".repeat(3000)}`);
  assert.equal(long.status, 413);
  assert.equal(asked.length, 0);
  // Even a no can be read by the page that asked.
  assert.equal(other.headers.get("access-control-allow-origin"), "*");
});

test("with GitHub out of reach it says so", async () => {
  globalThis.fetch = async () => {
    throw new Error("no route");
  };
  const answer = await post("/login/device/code", `client_id=${CLIENT}`);
  assert.equal(answer.status, 502);
  assert.deepEqual(await answer.json(), { error: "github_unreachable" });
});
