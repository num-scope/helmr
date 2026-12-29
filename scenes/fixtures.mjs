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
const longDraft = repeat(26, i => `第 ${i + 1} 组输入 · 搜索间隔 ${90 + i * 10} ms`).join("\n");

export const groups = catalog;
export const scenes = Object.values(groups).flat().map(s => {
  const sample = featured.find(f => f.key === s.key);
  if (sample) return sample;
  const items = messages[s.messages ?? s.key] ?? [];
  return { ...s, items, draft: s.key === "longdraft" ? longDraft : s.draft };
});
