/** @jsxImportSource preact */
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import {
  ArrowDown, Check, ChevronDown, ChevronRight, Circle, ClipboardList, Clock3, CodeXml, Copy,
  FileDiff, FileSearch, ListChecks, ListOrdered, Loader, Maximize2, Terminal, TextQuote, WrapText, X,
} from "lucide-preact";

function CopyText({ text }) {
  const [state, setState] = useState("");
  return <button class="icon copy" aria-label={state || "复制"} title={state || "复制"} onClick={async () => {
    try {
      await navigator.clipboard.writeText(text);
      setState("已复制");
    } catch {
      setState("复制失败");
    }
    setTimeout(() => setState(""), 1600);
  }}>{state ? state === "已复制" ? <Check/> : <X/> : <Copy/>}</button>;
}

function Inline({ text }) {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`)/).map(part =>
    part.startsWith("**") ? <strong>{part.slice(2,-2)}</strong> :
    part.startsWith("`") ? <code>{part.slice(1,-1)}</code> : part);
}

function Fold({ title, opened = false, children, className = "" }) {
  const [open, set] = useState(opened);
  return <div class={"fold " + className}>
    <button aria-expanded={open} onClick={() => set(!open)}>
      {title}{open ? <ChevronDown/> : <ChevronRight/>}
    </button>
    {open && children}
  </div>;
}

function Code({ label, text }) {
  const [numbers, setNumbers] = useState(false);
  const [wrap, setWrap] = useState(false);
  const [open, setOpen] = useState(true);
  return <div class="code-block">
    <div class="code-bar">
      <button aria-expanded={open} onClick={() => setOpen(!open)}>{open ? <ChevronDown/> : <ChevronRight/>}{label}</button>
      <div class="spacer"/>
      <button class="icon" aria-label="显示行号" aria-pressed={numbers} onClick={() => setNumbers(!numbers)}><ListOrdered/></button>
      <button class="icon" aria-label="自动换行" aria-pressed={wrap} onClick={() => setWrap(!wrap)}><WrapText/></button>
      <CopyText text={text}/>
    </div>
    {open && <pre class={wrap ? "wrap" : ""}>{text.split("\n").map((line, i) => <div>
      {numbers && <span class="number">{i+1}</span>}
      {label === "rust" ? line.split(/(\b(?:if|return|self)\b|\w+(?=\())/).map((v,n) =>
        n%2 === 0 ? v : <span class={/^(if|return|self)$/.test(v) ? "keyword" : "fn"}>{v}</span>) : line}
    </div>)}</pre>}
  </div>;
}

function Review({ patch }) {
  const [all, setAll] = useState(false);
  const files = patch.split(/(?=^diff --git )/m).map(part => {
    const path = part.match(/^\+\+\+ b\/(.+)$/m)[1];
    const hunk = part.slice(part.indexOf("@@"));
    return { path, hunk, added: (hunk.match(/^\+/gm) || []).length, removed: (hunk.match(/^-/gm) || []).length };
  });
  const changes = (added, removed) => <span class="counts">
    {!!added && <span class="added">+{added}</span>}{!!removed && <span class="removed">−{removed}</span>}
  </span>;
  return <div class="review">
    <div class="code-bar"><FileDiff/><strong>本轮变更 · {files.length} 个文件</strong>
      <div class="spacer"/>
      {changes(files.reduce((n, f) => n+f.added, 0), files.reduce((n, f) => n+f.removed, 0))}
      <CopyText text={patch}/>
    </div>
    {files.slice(0, all ? files.length : 3).map(({path,hunk,added,removed}, i) => {
      const parts = path.split("/");
      let [, before, after] = hunk.match(/@@ -(\d+)[^ ]* \+(\d+)/);
      return <Fold key={path} opened={i === 0} title={<>
        {parts.pop()}<span>{parts.join("/")}</span><div class="spacer"/>{changes(added, removed)}
      </>}>
        <div class="code-bar"><code>{path}</code><div class="spacer"/><CopyText text={hunk}/></div>
        <pre>{hunk.split("\n").map(line => {
          const kind = line[0];
          return <div class={kind === "+" ? "insert" : kind === "-" ? "remove" : kind === "@" ? "hunk" : ""}>
            <span class="number">{kind !== "@" && kind !== "+" && before++}</span>
            <span class="number">{kind !== "@" && kind !== "-" && after++}</span>
            {line.split(/(\bconst\b|\b\d+\b|\b[A-Z_]+\b)/g).map((v,n) =>
              n%2 === 0 ? v : <span class={v === "const" ? "keyword" : "literal"}>{v}</span>)}
          </div>;
        })}</pre>
      </Fold>;
    })}
    {files.length > 3 && <button onClick={() => setAll(!all)}>{all ? "收起" : "展开其余 " + (files.length - 3) + " 个文件"}</button>}
  </div>;
}

function Steps({ items, running }) {
  const plan = items.find(i => i.kind === "plan");
  const calls = items.filter(i => i.meta?.activity);
  const command = items.find(i => i.meta?.type === "commandExecution" && !i.meta.activity);
  const body = <>
    <Fold opened title={<><ListChecks/>执行计划 · {plan.meta.plan.filter(p => p.status === "completed").length}/{plan.meta.plan.length}</>}>
      {plan.meta.plan.map(p => <div class="plan">
        {p.status === "completed" ? <Check/> : p.status === "inProgress" ? <ChevronRight/> : <Circle/>}{p.step}
      </div>)}
    </Fold>
    <Fold opened title={<><TextQuote/>{running ? "正在思考" : "思考摘要"}</>}>
      <div class="thought"><Inline text={items.find(i => i.kind === "progress").text}/></div>
    </Fold>
    <Fold title={<><FileSearch/>查看文件与搜索 · {calls.length} 项</>}>
      {calls.map(i => <Code label={i.meta.title} text={i.text}/>)}
    </Fold>
    {items.filter(i => i.kind === "diff" && !i.meta.aggregate).map(i => <Fold title={<><FileDiff/>{i.meta.title}</>}>
      <Code label="diff" text={i.text}/>
    </Fold>)}
    <Fold opened={running} title={<><Terminal/>{command.meta.title}</>}>
      <Code label="命令" text={command.text}/>
      <Code label="输出" text={items.find(i => i.kind === "tool_result").text}/>
    </Fold>
  </>;
  return <Fold opened={running} className="steps" title={running ? <><Loader class="running"/>正在处理 · 6 个步骤</>
    : <><Clock3/>{plan.elapsed ? "已用时 1 分 22 秒 · 7 个步骤" : "执行记录"}</>}>{body}</Fold>;
}

// The flowchart in the search replay example.
function Report({ text }) {
  const [heading, caption, table, source] = text.split("\n\n");
  const [raw, setRaw] = useState(false);
  const [zoom, setZoom] = useState(false);
  return <>
    <strong class="heading">{heading.slice(4)}</strong><Inline text={caption}/>
    <table><tbody>{table.split("\n").filter((_, i) => i !== 1).map((line, i) =>
      <tr>{line.split("|").slice(1,-1).map(cell => i ? <td>{cell}</td> : <th>{cell}</th>)}</tr>
    )}</tbody></table>
    <div class={"diagram code-block" + (zoom ? " zoom" : "")}>
      <div class="code-bar">mermaid<div class="spacer"/>
        <button aria-label={zoom ? "缩小图表" : "放大图表"} onClick={() => setZoom(!zoom)}>{zoom ? <X/> : <Maximize2/>}</button>
        <button onClick={() => setRaw(!raw)}><CodeXml/>{raw ? "预览" : "源码"}</button>
        <CopyText text={source.slice(11,-4)}/>
      </div>
      {raw ? <pre>{source.slice(11,-4)}</pre> :
        <svg class="flow" viewBox="0 0 640 178" role="img" aria-label="搜索流程图">
          <defs><marker id="head" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10Z" stroke="none" fill="#ccc"/></marker></defs>
          <g marker-end="url(#head)"><path d="M128 89H170"/><path d="M272 89L340 39"/><path d="M272 89L340 139"/><path d="M474 139H514"/></g>
          <g fill="#36384b" stroke="#bab1ff">
            <rect x="12" y="63" width="116" height="52" rx="3"/><path d="M170 89L221 38L272 89L221 140Z"/>
            <rect x="340" y="13" width="134" height="52" rx="3"/><rect x="340" y="113" width="134" height="52" rx="3"/>
            <rect x="514" y="113" width="115" height="52" rx="3"/>
          </g>
          <g text-anchor="middle" fill="currentColor" stroke="none" font-size="14">
            <text x="70" y="94">输入变化</text><text x="221" y="94">为空？</text>
            <text x="299" y="53">是</text><text x="299" y="132">否</text>
            <text x="407" y="44">清空结果</text><text x="407" y="144">等待 240 ms</text><text x="572" y="144">执行搜索</text>
          </g>
        </svg>}
    </div>
  </>;
}

function Question({ question, finish }) {
  const [answer, set] = useState("");
  return <div class="question">
    <div class="code-bar"><ClipboardList/>等待你的回答<div class="spacer"/><button onClick={() => finish()}>停止任务</button></div>
    <strong>{question.question}</strong>
    {question.options.map(o => <label>
      <input type="radio" name="decision" checked={answer === o.label} onChange={() => set(o.label)}/>{o.label}
    </label>)}
    <input type="text" aria-label="自定义回答" value={answer} onInput={e => set(e.currentTarget.value)} placeholder="输入其他回答"/>
    <button class="primary-action" disabled={!answer.trim()} onClick={() => finish(answer.trim())}>提交回答</button>
  </div>;
}

function Turn({ turn, running }) {
  const { sample, text, stopped, answer } = turn;
  const items = sample ? sample.items.slice(sample.items.findLastIndex(i => i.kind === "user")) : [];
  const reply = turn.reply ?? items.find(i => i.kind === "assistant")?.text;
  const [paragraph, code] = reply?.split("\n\n~~~rust\n") ?? [];
  return <article>
    <div class="bubble">{text}</div><CopyText text={text}/>
    {(sample?.key === "review" || sample?.key === "execution") && <Steps items={items} running={running}/>}
    {reply && <div class="answer">
      {sample?.key === "report" ? <Report text={reply}/> : <Inline text={paragraph}/>}
      {code && <Code label="rust" text={code.slice(0, -4)}/>}
      <CopyText text={reply}/>
    </div>}
    {sample?.key === "review" && <Review patch={items.at(-1).text}/>}
    {answer && <div class="answered"><Check/>{answer}</div>}
    {stopped && <div class="stopped">已停止</div>}
  </article>;
}

export function Conversation({ chat, finish }) {
  const { turns, status } = chat;
  const scroll = useRef();
  const [current, setCurrent] = useState(turns.length - 1);
  const [latest, setLatest] = useState(true);
  const end = () => { scroll.current.scrollTop = scroll.current.scrollHeight; };
  useLayoutEffect(end, [turns.length, status]);
  function track() {
    const el = scroll.current;
    const atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - 4;
    setLatest(atEnd);
    setCurrent(atEnd ? turns.length - 1 : Math.max(0, Array.from(el.children)
      .findLastIndex(article => article.offsetTop < el.scrollTop + el.clientHeight / 2)));
  }
  return <>
    <div class="history">
      <div class="messages" ref={scroll} onScroll={track}>
        {turns.map((turn, i) => <Turn key={i} turn={turn} running={status === "working" && i === turns.length - 1}/>)}
      </div>
      {turns.length > 1 && <div class="rail" aria-label="对话时间线">
        {turns.map((turn, i) => <button aria-current={i === current} aria-label={"跳转到 " + turn.text}
          onClick={() => {
            const el = scroll.current;
            el.scrollTop = el.children[i].offsetTop - 16;
          }}>
          <i/><span>{turn.text}{turn.reply && <small>{turn.reply.split("\n")[0]}</small>}</span>
        </button>)}
      </div>}
      {!latest && <button class="latest icon" aria-label="回到最新消息" onClick={end}><ArrowDown/></button>}
    </div>
    {status === "blocked" && <Question question={turns.at(-1).sample.items.at(-1).meta.questions[0]} finish={finish}/>}
  </>;
}
