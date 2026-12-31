// What a link to a project shows where it is shared, at the site's own
// address: `/s/owner/name`, as Cloudflare Pages runs a function. All of it is
// in `services/project-preview`, and docs/project-page.md tells of it.

import { card } from "../../services/project-preview/worker.js";

export const onRequest = ({ request }) => card(request, "/s");
