import { latestRelease, parseVersion } from "../data/release";
import { $$ } from "./dom";

// Asked on every visit, so a new release shows up without a deployment of the page.
// Without an answer the page keeps saying "latest release", which is never wrong.
async function showVersion() {
  const response = await fetch(latestRelease);
  const version = parseVersion(await response.json());
  for (const element of $$("[data-version]")) element.textContent = version;
}

showVersion().catch((error: unknown) =>
  console.warn("Could not read the latest version", error),
);
