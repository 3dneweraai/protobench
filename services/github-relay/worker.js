// Lets a page in a browser connect a GitHub account with a code.
//
// GitHub does not answer a page that asks for a code: the two addresses of
// its device flow send no CORS headers. So the page asks here, and this asks
// GitHub for it. It knows no secret and keeps nothing: what the page sent
// goes to GitHub as it came, and GitHub's answer goes back as it came. It
// only speaks for Protobench, and only to those two addresses.

const GITHUB = "https://github.com";
const PATHS = ["/login/device/code", "/login/oauth/access_token"];
// The public name GitHub gave Protobench: `PROTOBENCH` in
// crates/publish/src/device.rs.
const CLIENT = "Ov23lirPPUIqw8rliojY";

const allowed = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "POST",
  "Access-Control-Allow-Headers": "accept, content-type, x-github-api-version",
  "Access-Control-Max-Age": "86400",
};

const say = (status, error) =>
  new Response(JSON.stringify({ error }), {
    status,
    headers: { ...allowed, "Content-Type": "application/json", "Cache-Control": "no-store" },
  });

export default {
  async fetch(request) {
    const { pathname } = new URL(request.url);
    if (!PATHS.includes(pathname)) return say(404, "not_found");
    // A browser asks leave first.
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: allowed });
    if (request.method !== "POST") return say(405, "post_only");
    const body = await request.text();
    if (body.length > 2048) return say(413, "too_long");
    if (new URLSearchParams(body).get("client_id") !== CLIENT) return say(403, "not_protobench");
    let answer;
    try {
      answer = await fetch(GITHUB + pathname, {
        method: "POST",
        headers: {
          Accept: "application/json",
          "Content-Type": "application/x-www-form-urlencoded",
          "User-Agent": "protobench",
        },
        body,
      });
    } catch {
      return say(502, "github_unreachable");
    }
    return new Response(await answer.text(), {
      status: answer.status,
      headers: { ...allowed, "Content-Type": "application/json", "Cache-Control": "no-store" },
    });
  },
};
