// Reads a project.json away from the page, with what reads it in the bench: a
// file made to take forever holds nothing up, and the page puts this away.
import init, { sheet, schematic, steps } from "../pkg/page.js";

const begun = init();
onmessage = async ({ data }) => {
  await begun;
  postMessage({ ready: true });
  postMessage({ sheet: sheet(data) });
  postMessage({ schematic: schematic(data) ?? null });
  postMessage({ steps: steps(data) ?? null });
};
