// The page of the bench, inside the editor. It is given the project and its
// program, and gives back what the board says.
import init, { put, start, type_line } from "./pkg/protobench.js";

const editor = acquireVsCodeApi();
const note = document.getElementById("note");
const tell = (message) => editor.postMessage(message);

window.protobenchSaid = (said) => tell({ said });

addEventListener("message", ({ data }) => {
  if (data.type !== undefined) type_line(data.type);
  if (data.project === undefined) return;
  try {
    put(data.project, data.hex, data.again);
    tell({ put: data.number });
  } catch (why) {
    tell({ refused: String(why) });
  }
});

try {
  await init();
  await start("bench");
  note.remove();
  tell({ ready: true });
} catch (why) {
  note.textContent = note.dataset.failed;
  tell({ failed: String(why) });
}
