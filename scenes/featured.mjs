import messages from "./messages.json" with { type: "json" };

// Keep operation IDs stable when a conversation has earlier turns.
const history = messages.hover.slice(0, 8).map((item, i) => ({...item, id: "history-" + i}));
const thread = items => [...history, ...items.map((item, i) => ({ ...item, id: String(i + 1) }))];
const question = text => ({kind: "user", text});
const reply = text => ({kind: "assistant", text});
const review = structuredClone(messages.steps);
review[1].elapsed = 82;
review[9] = reply("已将搜索防抖调整为 **240 ms**，清空输入时仍会立即移除旧结果。三项回归测试全部通过。");
const execution = [
  ...messages.plan,
  ...messages.explore.slice(1, 4),
  { kind: "tool_call", text: "cargo test search", state: "streaming", meta: {title: "运行 cargo test search", type: "commandExecution"} },
  { kind: "tool_result", text: "running 3 tests\ntest search::empty_query ... ok", meta: {call_id: "7"}, state: "streaming" },
];
const report = [
  question("对比两次回放的请求量，再画出新的搜索流程。"),
  reply("### 搜索请求减少了 50.2%\n\n在相同的输入序列下，逐字输入产生的请求从 **428 次** 降到 **213 次**。\n\n" +
    "| 输入方式 | 120 ms | 240 ms | 测试结果 |\n| :--- | ---: | ---: | :---: |\n" +
    "| 逐字输入 | 428 | 213 | 通过 |\n| 粘贴文本 | 100 | 100 | 通过 |\n| 清空输入 | 0 | 0 | 通过 |\n\n" +
    messages.flow[1].text.split("~~~\n\n")[0] + "~~~"),
];
const confirm = [
  question("清空搜索框时，旧结果会继续显示吗？"),
  reply("目前清空输入也会等待防抖计时结束。可以在清空时取消计时器，并忽略尚未返回的旧请求。\n\n" +
    "~~~rust\nif query.trim().is_empty() {\n    self.cancel_pending();\n    self.results.clear();\n    return;\n}\n~~~"),
  messages.ask.at(-1),
];

export const featured = [
  { key: "review", label: "代码审阅", items: thread(review), expand: ["review/demo/11/true/0/src/search.rs"] },
  { key: "execution", label: "任务进度", items: thread(execution), status: "working", expand: ["item/demo/7"], queue: [{id: "q", text: "测试通过后更新文档。"}] },
  { key: "decision", label: "交互确认", items: thread(confirm), status: "blocked", press: ["立即清空"] },
  { key: "report", label: "图表与数据", items: thread(report) },
];
