// The relay at the site's own address: `/login/device/code` and
// `/login/oauth/access_token`, as Cloudflare Pages runs a function. It is the
// same one a Worker runs by itself, `services/github-relay`. What of the site
// is a function is in `web/_routes.json`, and the rest are files.

import relay from "../../services/github-relay/worker.js";

export const onRequest = ({ request }) => relay.fetch(request);
