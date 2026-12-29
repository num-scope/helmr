import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";
import { groups, scenes, website } from "./fixtures.mjs";

const site = process.argv.includes("--website");
const output = resolve("target/previews", site ? "website" : "scenes");
const home = join(output, "home");
const views = join(home, "views");

function render(fixtures) {
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, "fixtures.json"), JSON.stringify(fixtures));
  const result = spawnSync("cargo", [
    "--config", "profile.test.package.image-webp.opt-level=3",
    "test", "--locked", "--features", "scenes", "--bin", "helmr-desktop",
    "scenes::render", "--", "--ignored", "--exact", "--nocapture",
  ], { stdio: "inherit", env: { ...process.env, HELMR_HOME: home } });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

function gallery() {
  const index = [];
  for (const [group, entries] of Object.entries(groups)) {
    for (const { key, label, w = 1240, h = 800 } of entries) {
      for (const theme of ["dark", "light"]) {
        const name = key + "-" + theme + ".webp";
        if (!existsSync(join(views, name))) throw new Error("Missing capture: " + name);
      }
      index.push({ group, key, label, w, h });
    }
  }
  const page = readFileSync(new URL("gallery.html", import.meta.url), "utf8");
  const path = join(output, "index.html");
  writeFileSync(path, page.replace("__SCENES__", () => JSON.stringify(index).replaceAll("<", "\\u003c")));
  console.log(pathToFileURL(path).href);
}

if (site) {
  render(website);
  for (const { key } of website) {
    copyFileSync(join(views, key + "-dark.webp"), resolve("apps/landing/public/assets", key + ".webp"));
  }
} else {
  if (!process.argv.includes("--reuse")) render(scenes);
  gallery();
}
