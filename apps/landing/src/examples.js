import { featured as originals } from "../../../scenes/featured.mjs";
import { english, t } from "./demo-locale.js";

// Translate the sample prose while sharing the native gallery's steps, diffs and states.
const titles = { review: "Code review", execution: "Task progress", decision: "Question", report: "Charts and data" };
const history = [
  "Find the search entry point", "Search starts in `SearchBox`.",
  "List the triggers", "Typing starts a timer. Clearing the field resets the results immediately.",
  "Compare the two replays", "The new configuration sends fewer requests while typing.",
  "Add boundary assertions", "Tests now cover 239 ms and 240 ms.",
];
const plan = ["Inspect the search code and tests", "Adjust the delay and keep clearing instant", "Test rapid input and empty queries"];
const labels = { search: "Find DEBOUNCE_MS", read: "Read search.rs", listFiles: "List tests" };
const report = `### Search requests fell by 50.2%

Replaying the same keystrokes reduced the number of requests from **428** to **213**.

| Input | 120 ms | 240 ms | Result |
| :--- | ---: | ---: | :---: |
| Typing | 428 | 213 | Passed |
| Pasting | 100 | 100 | Passed |
| Clearing | 0 | 0 | Passed |

~~~mermaid
flowchart LR
  A[${t.inputChanged}] --> B{${t.empty}}
  B -->|${t.yes}| C[${t.clear}]
  B -->|${t.no}| D[${t.delay}]
  D --> E[${t.runSearch}]
~~~`;

function translate(original) {
  const sample = structuredClone(original);
  const { key, items } = sample;
  sample.label = titles[key];
  if (sample.queue) sample.queue[0].text = "Update the docs once the tests pass.";
  for (const item of items) {
    if (item.id.startsWith("history-")) {
      item.text = history[Number(item.id.slice(8))];
    } else if (item.kind === "user") {
      item.text = key === "report" ? "Compare request counts and diagram the new search flow."
        : key === "decision" ? "Do old results stay visible when I clear the search box?"
        : "Change the search debounce from 120 ms to 240 ms and test the boundaries.";
    } else if (item.kind === "plan") {
      item.text = t.plan;
      item.meta.plan.forEach((step, i) => { step.step = plan[i]; });
    } else if (item.kind === "progress") {
      item.text = "`SearchBox` resets the timer on every change. Only **nonempty queries** need a delay. Clearing the field should still take effect immediately.";
      if (item.meta) item.meta.title = t.thought;
    } else if (item.kind === "tool_call") {
      item.meta.title = labels[item.meta.activity] ?? `Run ${item.text}`;
    } else if (item.kind === "diff") {
      if (item.meta.title) item.meta.title = "Edit src/search.rs";
      item.text = item.text.replace(/等待 (\d+) ms 后搜索。/g, "Search after $1 ms.");
    } else if (item.kind === "assistant") {
      if (key === "report") item.text = report;
      if (key === "review") item.text = "Search now waits **240 ms**. Clearing the input still removes old results immediately. All three regression tests passed.";
      if (key === "decision") item.text = "Clearing the field currently waits for the timer. We can cancel the timer and ignore outstanding requests.\n\n" + item.text.slice(item.text.indexOf("~~~rust"));
    } else if (item.kind === "question") {
      const question = item.meta.questions[0];
      question.question = "When should old results disappear after clearing the search box?";
      question.options = [{ label: "Clear immediately" }, { label: "Wait for the next search" }];
    }
  }
  return sample;
}

export const featured = english ? originals.map(translate) : originals;
