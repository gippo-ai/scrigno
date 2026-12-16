// Renders the UI icons from the Phosphor Duotone sources in assets/icons/src into the PNGs the app embeds.
//
// Three versions of each icon, 96 px square:
//   <Name>.mask.png   white, to be tinted at draw time (ordinary icons: copy, eye, close, ...)
//   <Name>.brand.png  brand gradient electric -> violet, for light surfaces
//   <Name>.glow.png   brand gradient cyan -> blue -> violet, for the navy column and the dark theme
//
// usage (sharp is not a dependency of the repo; install it in a scratch directory):
//   mkdir /tmp/icons && cd /tmp/icons && npm init -y && npm i sharp
//   node <repo>/scripts/build-icons.mjs <repo>
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";

const repo = process.argv[2];
if (!repo) {
  console.error("usage: node build-icons.mjs <repo root>");
  process.exit(1);
}
const sharp = createRequire(join(process.cwd(), "x.js"))("sharp");
const src = join(repo, "assets/icons/src");
const out = join(repo, "assets/icons");

const gradient = (stops) =>
  `<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="28" y1="28" x2="228" y2="228">${stops
    .map(([o, c]) => `<stop offset="${o}" stop-color="${c}"/>`)
    .join("")}</linearGradient></defs>`;

const looks = {
  mask: (svg) => svg.replace(/currentColor/g, "#ffffff"),
  brand: (svg) =>
    svg
      .replace(/currentColor/g, "url(#g)")
      .replace(/(<svg[^>]*>)/, `$1${gradient([[0, "#0066FF"], [1, "#7A3DFF"]])}`),
  glow: (svg) =>
    svg
      .replace(/currentColor/g, "url(#g)")
      .replace(/(<svg[^>]*>)/, `$1${gradient([[0, "#00E5FF"], [0.55, "#3D8BFF"], [1, "#9D7BFF"]])}`),
};

for (const file of readdirSync(src).filter((f) => f.endsWith(".svg"))) {
  const name = file.replace(/\.svg$/, "");
  const svg = readFileSync(join(src, file), "utf8");
  for (const [look, make] of Object.entries(looks)) {
    const png = await sharp(Buffer.from(make(svg)), { density: 288 })
      .resize(96, 96)
      .png({ compressionLevel: 9, effort: 10 })
      .toBuffer();
    writeFileSync(join(out, `${name}.${look}.png`), png);
  }
}
console.log("done");
