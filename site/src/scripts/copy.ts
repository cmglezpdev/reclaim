import { install } from "../data/site";
import { $ } from "./dom";

const button = $("#copy");
const label = $("span", button);
let timer: ReturnType<typeof setTimeout>;

button.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(install);
    label.textContent = "Copied";
  } catch {
    // The browser refused the clipboard, so select the command for Command C.
    getSelection()?.selectAllChildren($("#command"));
    label.textContent = "Press ⌘C";
  }
  clearTimeout(timer);
  timer = setTimeout(() => (label.textContent = "Copy"), 2000);
});
