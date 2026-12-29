import { defineConfig } from "vite";
import { readFileSync } from "node:fs";

const read = file => readFileSync(new URL(file, import.meta.url), "utf8");

function home(html) {
  const en = html.includes('lang="en"');
  const copy = {
    ...JSON.parse(read(en ? "./src/en.json" : "./src/zh.json")),
    docsPath: en ? "/docs/en/" : "/docs/",
    screenshotSuffix: en ? "-en" : "",
    otherLang: en ? "zh-CN" : "en",
    switchUrl: en ? "/?lang=zh" : "/en/?lang=en",
    languageScript: read("../language.js"),
  };
  const page = read("./src/page.html").replace(/\{\{(\w+)\}\}/g, (_, key) => {
    if (typeof copy[key] !== "string") throw new Error(`Missing homepage string: ${key}`);
    return copy[key];
  });
  return html.replace("  <!-- Helmr -->", () => page.trimEnd());
}

export default defineConfig({
  plugins: [{
    name: "helmr-home",
    transformIndexHtml: { order: "pre", handler: home },
  }],
  build: { rolldownOptions: { input: ["index.html", "en/index.html"] } },
  server: {
    port: 5174,
    proxy: {
      "^/docs(?:/|$)": { target: "http://127.0.0.1:5175", ws: true },
    },
  },
  preview: { host: "127.0.0.1", port: 4174, proxy: {} },
});
