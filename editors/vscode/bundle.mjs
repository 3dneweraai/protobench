// Puts the bench in the extension, where it is served from with no network:
// the browser version, as `scripts/web.sh` leaves it, and the licenses.
import { cp, rm } from "node:fs/promises";

const from = new URL("../../", import.meta.url);
const to = new URL("./", import.meta.url);
await rm(new URL("media/pkg", to), { recursive: true, force: true });
await cp(new URL("web/pkg", from), new URL("media/pkg", to), { recursive: true });
for (const license of ["LICENSE-MIT", "LICENSE-APACHE"]) {
  await cp(new URL(license, from), new URL(license, to));
}
