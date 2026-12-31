import { featured } from "./featured.mjs";
import { readFileSync } from "node:fs";
import catalog from "./catalog.json" with { type: "json" };
import messages from "./messages.json" with { type: "json" };

// Generate repeated content here so the examples remain readable.
const repeat = (count, make) => Array.from({ length: count }, (_, i) => make(i));
const pad = i => String(i).padStart(3, "0");
messages.logs.at(-1).text = repeat(380, i => "test index::batch_" + pad(i + 1) + " ... ok").join("\n")
  + "\nRunning search::integration ...";
messages.truncated[1].text += repeat(450, i => '\n+  { "input": "test-' + pad(i) + '", "timeout": 240 },').join("");
messages.toolpic.at(-1).blocks[0].data = readFileSync(new URL("Atlas/latency.png", import.meta.url), "base64");
messages.dense = repeat(10, n => messages.hover.map(item => ({ ...item, turn: n + "-" + item.turn }))).flat();
// Anchor the delegated review to the first reply and keep tool results paired in the next turn.
const intro = messages.hover.slice(0, 2);
const modSteps = structuredClone(messages.steps);
const duration = { search: 126, read: 41, listFiles: 18 };
for (const item of modSteps) {
  if (item.meta?.call_id) item.meta.call_id = String(Number(item.meta.call_id) + intro.length);
  if (item.kind === "tool_call") item.meta.duration_ms ??= duration[item.meta.activity];
}
messages.mods = [...intro, ...modSteps];
messages["mods-live"] = [...intro, ...messages.plan];
const longDraft = repeat(26, i => `第 ${i + 1} 组输入 · 搜索间隔 ${90 + i * 10} ms`).join("\n");

export const groups = catalog;
export const scenes = Object.values(groups).flat().map(s => {
  const sample = featured.find(f => f.key === s.key);
  if (sample) return sample;
  const items = messages[s.messages ?? s.key] ?? [];
  return { ...s, items, draft: s.key === "longdraft" ? longDraft : s.draft };
});

// Shared by the landing page and the docs. Keep the captures at the site's 2× dimensions.
export const website = [false, true].flatMap(english => {
  const text = (zh, en) => english ? en : zh;
  const items = structuredClone(messages.steps);
  if (english) {
    items.find(i => i.kind === "user").text = "Increase the search delay to 240 ms and test the boundaries.";
    items.find(i => i.kind === "assistant").text = "Search now waits **240 ms**. Clearing the input is still instant. All three tests passed.";
  }
  const dev = text("开发", "Development");
  const docs = text("文档", "Documentation");
  const bots = [
    ["owl", dev, text("代码审查", "Code review"), "scenes/Atlas", "codex", 60],
    ["fox", dev, text("依赖检查", "Dependency check"), "scenes/Atlas", "pi", 1440],
    ["pilot", dev, text("回归测试", "Regression tests"), "Beacon", "codex", 60],
    ["bee", docs, text("文档巡检", "Link check"), "Orchid", "codex", 1440],
    ["sprout", docs, text("变更周报", "Weekly digest"), "Orchid", "grok", 10080],
  ].map(([id, group, name, folder, provider, every_minutes]) =>
    ({ id, avatar: "helmr:" + id, group, name, folder, provider, every_minutes,
      next_run: Date.now() + every_minutes * 60_000 }));
  return [
    { key: "spaces", fresh: true, activity: true },
    { key: "agents", items, activity: true, press: [text("查看智能体", "View agents")] },
    { key: "bots", items, bots, w: 760, h: 536, press: [text("~依赖检查", "~Dependency check")] },
  ].map(scene => ({
    w: 1040, h: 648, english, title: text("优化快速搜索", "Quick search"),
    ...scene, key: scene.key + (english ? "-en" : ""),
  }));
});
