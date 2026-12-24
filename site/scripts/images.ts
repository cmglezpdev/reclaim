// Writes public/og.png from scripts/card.astro, and public/apple-touch-icon.png from the logo.
// It needs Chrome. Set CHROME to the path of another Chromium.
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { dev } from "astro";
import { chromium } from "playwright-core";

const root = fileURLToPath(new URL("..", import.meta.url));
const logo = await readFile(`${root}/public/favicon.svg`, "utf8");

const server = await dev({
  root,
  logLevel: "error",
  server: { port: 4599 },
  integrations: [
    {
      name: "card",
      hooks: {
        // Only this script serves the card, so the site does not publish it as a page.
        "astro:config:setup": ({ injectRoute }) =>
          injectRoute({ pattern: "/card", entrypoint: "./scripts/card.astro" }),
      },
    },
  ],
});
const browser = await chromium.launch(
  process.env.CHROME
    ? { executablePath: process.env.CHROME }
    : { channel: "chrome" },
);

try {
  const card = await browser.newPage({
    viewport: { width: 1200, height: 630 },
    reducedMotion: "reduce",
  });
  await card.goto(`http://localhost:${server.address.port}/card`, {
    waitUntil: "networkidle",
  });
  await card.evaluate(() => document.fonts.ready);
  await card.screenshot({ path: `${root}/public/og.png` });

  // iOS rounds the corners itself, so the background fills the image.
  const icon = await browser.newPage({ viewport: { width: 180, height: 180 } });
  await icon.setContent(
    `<style>body{margin:0;background:linear-gradient(135deg,#1e293b,#0b1220)}svg{display:block}</style>${logo}`,
  );
  await icon.screenshot({ path: `${root}/public/apple-touch-icon.png` });
} finally {
  await browser.close();
  await server.stop();
}
