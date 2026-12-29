import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";
import { groups, scenes } from "./fixtures.mjs";

const output = resolve("target/previews/scenes");
const home = join(output, "home");
const views = join(home, "views");

function render() {
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, "fixtures.json"), JSON.stringify(scenes));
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

if (!process.argv.includes("--reuse")) render();
gallery();
