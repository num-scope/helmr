/** @jsxImportSource preact */
import { render } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import {
  ArrowUp, Bell, Check, ChevronDown, ChevronRight, Circle,
  Folder, FolderOpen, FolderPlus, GitBranch, Layers, LayoutGrid, Loader, Monitor,
  PanelLeft, Paperclip, Pencil, Plus, Search, Settings, ShieldCheck, Square, SquarePen, X, Zap,
} from "lucide-preact";
import { featured } from "../../../scenes/featured.mjs";
import openai from "../../../assets/agents/dark-openai.png";
import { Conversation } from "./conversation.jsx";

const examples = Object.fromEntries(featured.map(s => [s.key, s]));
const models = {
  Codex: ["GPT-5.4", "GPT-5.4 mini"],
  Claude: ["Claude Sonnet 4.6", "Claude Opus 4.6"],
  Pi: ["Claude Sonnet 4.6", "GPT-5.4"],
  Grok: ["Grok Build"],
};
const folders = ["helmr", "helmr-search", "helmr-core"];
const titles = {
  review: "优化快速搜索", execution: "验证搜索边界", decision: "清空结果策略", report: "对比搜索请求",
};
function session(id, project, agent = "Codex") {
  const sample = examples[id];
  const turns = [];
  for (const item of sample?.items ?? []) {
    if (item.kind === "user") turns.push({ text: item.text });
    if (item.kind === "assistant") turns.at(-1).reply = item.text;
  }
  if (sample) turns.at(-1).sample = sample;
  return {
    id, project, agent, model: models[agent][0], title: titles[id] ?? "新对话",
    draft: "", effort: "高", permission: "自动接受修改", turns,
    status: sample?.status, queue: sample?.queue?.map(q => q.text) ?? [],
  };
}

function Mark({ chat, model = false }) {
  const src = model && chat.agent === "Codex" ? openai :
    !model && !chat.turns.length ? "/assets/helmr.svg" : `/assets/${chat.agent.toLowerCase()}.webp`;
  return <img class="agent" alt={chat.agent} src={src}/>;
}
function Status({ chat }) {
  if (chat.status === "working") return <Loader class="running" aria-label="正在处理"/>;
  if (chat.status === "blocked") return <Bell class="waiting" aria-label="等待回答"/>;
  return <Circle class="idle" aria-label="空闲"/>;
}
function IconButton({ label, children, ...props }) {
  return <button title={label} aria-label={label} class="icon" {...props}>{children}</button>;
}

function Picker({ label, value, options, choose, children }) {
  const [open, setOpen] = useState(false);
  return <div class="picker" onFocusOut={e => {
    if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
  }} onKeyDown={e => { if (e.key === "Escape") setOpen(false); }}>
    <button aria-label={label} title={label} aria-expanded={open}
      onClick={e => { e.currentTarget.focus({ preventScroll: true }); setOpen(!open); }}>
      {children}{value}
    </button>
    {open && <div class="choices" onMouseDown={e => e.preventDefault()}>
      {options.map(option => <button key={option} onClick={() => { choose(option); setOpen(false); }}>
        {option}{option === value && <Check/>}
      </button>)}
    </div>}
  </div>;
}

function Composer({ chat, update, send, stop, projects, changeFolder }) {
  const box = useRef();
  useLayoutEffect(() => {
    box.current.style.height = "auto";
    box.current.style.height = box.current.scrollHeight + "px";
  }, [chat.draft]);
  function insert(name) {
    update({ draft: chat.draft.replace(/@\S*$/, "") + "@" + name + " " });
    box.current.focus({ preventScroll: true });
  }
  const files = ["src/search.rs", "tests/search.rs", "docs/search.md"];
  const working = chat.status === "working";
  const fresh = !chat.turns.length;
  const submit = () => {
    if (chat.draft.trim()) {
      send(chat.draft.trim());
      box.current.focus({ preventScroll: true });
    }
  };
  return <div class="compose">
    {!!chat.queue.length && <div class="queue">
      {chat.queue.map((text, i) => <div class="queued" key={i}>
        <span>排队 {i+1}/{chat.queue.length}</span><b>{text}</b>
        <button onClick={() => update({ queue: chat.queue.filter((_, n) => i !== n) })}>撤回</button>
      </div>)}
    </div>}
    <div class="entry">
      <textarea aria-label="输入消息" ref={box} rows="3" value={chat.draft}
        placeholder={(fresh ? "描述任务" : working ? "写下一条消息" : "继续对话") + "，@ 引用文件，/ 选择命令或技能"}
        onInput={e => update({ draft: e.currentTarget.value })}
        onKeyDown={e => {
          if (e.isComposing || e.key !== "Enter" || e.shiftKey) return;
          e.preventDefault();
          submit();
        }}/>
      {chat.draft.endsWith("@") && <div class="choices">
        {files.map(file => <button onClick={() => insert(file)}>{file}</button>)}
      </div>}
      {chat.draft === "/" && <div class="choices">
        {featured.map(s => <button onClick={() => send(s.items.findLast(i => i.kind === "user").text, s.key)}>
          {s.label} · {titles[s.key]}
        </button>)}
      </div>}
      <div class="tools">
        <Picker label="引用文件" options={files} choose={insert}><Paperclip/></Picker>
        <Picker label="选择模型" value={chat.model}
          options={Object.entries(models).flatMap(([agent, list]) => list.map(m => agent + " · " + m))}
          choose={name => { const [agent, model] = name.split(" · "); update({ agent, model }); }}>
          <Mark chat={chat} model/>
        </Picker>
        <Picker label="思考强度" value={chat.effort} options={["低", "中", "高", "极高"]}
          choose={effort => update({ effort })}><Zap/></Picker>
        {chat.agent !== "Pi" && <Picker label="权限" value={chat.permission}
          options={["只读", "自动接受修改", "完全访问"]} choose={permission => update({ permission })}>
          {chat.permission === "自动接受修改" ? <Pencil/> : <ShieldCheck/>}
        </Picker>}
        <div class="spacer"/>
        {working ? <>
          <button disabled={!chat.draft.trim()} onClick={submit}>排队</button>
          <button onClick={stop}><Square/>停止</button>
        </> : <button class="send" aria-label="发送" disabled={!chat.draft.trim()} onClick={submit}><ArrowUp/></button>}
      </div>
    </div>
    <div class="context">
      {fresh ? <Picker label="选择项目" value={chat.project} options={projects} choose={changeFolder}><Folder/></Picker>
        : <span><Folder/>{chat.project}</span>}
      <span><Monitor/>本机</span><span><GitBranch/>main</span>
    </div>
  </div>;
}

function Desktop() {
  const [projects, setProjects] = useState(folders);
  const [chats, setChats] = useState(() => [
    session("start", folders[0]), session("review", folders[0]), session("execution", folders[0], "Claude"),
    session("decision", folders[0], "Pi"), session("report", folders[1], "Grok"),
    { ...session("core", folders[2]), title: "检查 SSH 重连", turns: [
      { text: "断开 SSH 后，当前任务会中止吗？", reply: "远程任务由主机上的 `helmr` 服务管理。重新连接后可以继续查看会话。" },
    ] },
  ]);
  const [tabs, setTabs] = useState(["start", "review", "execution", "decision"]);
  const [active, setActive] = useState("start");
  const [collapsed, setCollapsed] = useState([]);
  const [panel, setPanel] = useState("");
  const [query, setQuery] = useState("");
  const [note, setNote] = useState("");
  const timer = useRef();
  const counter = useRef(0);
  const chat = chats.find(c => c.id === active);
  const fresh = !chat.turns.length;
  const blocked = chats.filter(c => c.status === "blocked");
  const update = changes => setChats(list => list.map(c => c === chat ? { ...c, ...changes } : c));
  const toggle = p => setCollapsed(collapsed.includes(p) ? collapsed.filter(v => v !== p) : [...collapsed, p]);
  function show(id) {
    setPanel("");
    setNote("");
    setActive(id);
    if (!tabs.includes(id)) setTabs([...tabs, id]);
  }
  function create(project) {
    const item = session("draft-" + ++counter.current, project);
    setChats([...chats, item]);
    setCollapsed(collapsed.filter(p => p !== project && !(project === folders[1] && p === folders[0])));
    show(item.id);
  }
  function close(id) {
    const rest = tabs.filter(tab => tab !== id);
    if (!rest.length) {
      const item = session("draft-" + ++counter.current, chat.project);
      setChats(list => [...list.filter(c => c.id !== id || c.turns.length), item]);
      setTabs([item.id]);
      setActive(item.id);
      return;
    }
    setTabs(rest);
    if (id === active) setActive(rest[Math.min(tabs.indexOf(id), rest.length - 1)]);
    setChats(list => list.filter(c => c.id !== id || c.turns.length));
  }
  function openPanel(name) {
    setQuery("");
    setPanel(name);
  }
  function send(text, key) {
    if (chat.status === "working") {
      update({ draft: "", queue: [...chat.queue, text] });
      return;
    }
    const example = key ?? (/图表|流程|数据|对比|统计/.test(text) ? "report" : /确认|选择|清空/.test(text)
      ? "decision" : /计划|进度|运行/.test(text) ? "execution" : "review");
    const sample = examples[example];
    update({
      title: fresh ? text.split("\n")[0].slice(0, 24) : chat.title,
      draft: "", turns: [...chat.turns, { text, sample }], status: sample.status, queue: [],
    });
    clearTimeout(timer.current);
    setNote("本地示例回复 · 未发送到智能体");
    timer.current = setTimeout(() => setNote(""), 3000);
  }
  function finish(answer) {
    const last = { ...chat.turns.at(-1), answer, stopped: !answer };
    update({ turns: [...chat.turns.slice(0, -1), last], status: "idle",
      draft: [...chat.queue, chat.draft].filter(Boolean).join("\n"), queue: [] });
  }
  function row(c) {
    return <button key={c.id} class="session" aria-current={c.id === active} onClick={() => show(c.id)}>
      <Mark chat={c}/><b>{c.title}</b><Status chat={c}/>
    </button>;
  }
  const tablist = useRef();
  useLayoutEffect(() => {
    const list = tablist.current;
    const item = list.querySelector('[aria-current="true"]');
    if (active === tabs.at(-1)) list.scrollLeft = list.scrollWidth;
    else if (item.offsetLeft < list.scrollLeft) list.scrollLeft = item.offsetLeft;
    else if (item.offsetLeft + item.offsetWidth > list.scrollLeft + list.clientWidth)
      list.scrollLeft = item.offsetLeft + item.offsetWidth - list.clientWidth;
  }, [active, tabs]);

  return <div class="workspace" onKeyDown={e => {
    if (e.key === "Escape") setPanel("");
  }}>
    <aside>
      <div class="window-bar">
        <IconButton label="收起侧栏" disabled><PanelLeft/></IconButton>
      </div>
      <div class="bar">
        <button disabled><LayoutGrid/>空间<ChevronDown/></button>
        {!!blocked.length && <button class="waiting" title="等待回答" onClick={() => show(blocked[0].id)}><Bell/>{blocked.length}</button>}
        <div class="spacer"/>
        <IconButton label="搜索对话" onClick={() => openPanel("搜索对话")}><Search/></IconButton>
        <IconButton label="添加项目" onClick={() => openPanel("添加项目")}><FolderPlus/></IconButton>
        <IconButton label="新建对话" onClick={() => create(chat.project)}><SquarePen/></IconButton>
      </div>
      <div class="tree">
        <button class="space" disabled>
          <Layers/>开发<ChevronDown/><div class="spacer"/>{projects.length}
        </button>
        {projects.map((project, index) =>
          !(index === 1 && collapsed.includes(folders[0])) &&
          <div class={index === 1 ? "worktree" : ""} key={project}>
            <div class="project" aria-current={fresh && project === chat.project}>
              <button aria-expanded={!collapsed.includes(project)} onClick={() => toggle(project)}>
                {collapsed.includes(project) ? <ChevronRight/> : <ChevronDown/>}
                {index === 1 ? <GitBranch/> : <FolderOpen style={{ color: ["#83b9ff", "", "#fb9497"][index] || "#b6d391" }}/>}
                <b>{project}</b>
              </button>
              <IconButton label={"在 " + project + " 中新建对话"} onClick={() => create(project)}><Plus/></IconButton>
            </div>
            {!collapsed.includes(project) && <div class="sessions">
              {chats.filter(c => c.project === project && c.turns.length).map(row)}
            </div>}
          </div>)}
      </div>
      <div class="machine">
        <button disabled><Monitor/>此电脑<ChevronDown/><i/></button>
        <div class="spacer"/>
        <IconButton label="设置" disabled><Settings/></IconButton>
      </div>
    </aside>
    <div class="desk">
      <div class="tabs" ref={tablist}>
        {tabs.map(id => {
          const c = chats.find(t => t.id === id);
          return <div class="tab" aria-current={id === active} key={id}>
            <button onClick={() => show(id)}><Mark chat={c}/><b>{c.title}</b></button>
            <IconButton label={"关闭标签 " + c.title} onClick={() => close(id)}>
              <X/>{c.turns.length > 0 && <Status chat={c}/>}
            </IconButton>
          </div>;
        })}
        <IconButton label="新建标签页" onClick={() => create(chat.project)}><Plus/></IconButton>
      </div>
      <section class={fresh ? "chat welcome" : "chat"} key={chat.id}>
        {fresh ? <><img src="/assets/helmr.svg" alt="Helmr"/><strong>今天想做什么？</strong></> :
          <Conversation chat={chat} finish={finish}/>}
        {chat.status !== "blocked" && <Composer chat={chat} update={update} send={send} stop={() => finish()}
          projects={projects} changeFolder={project => update({project})}/>}
        {note && <div class="notice" role="status">{note}</div>}
      </section>
    </div>
    {panel && <div class="shade" onClick={e => { if (e.target === e.currentTarget) setPanel(""); }}>
      <div class="panel" role="dialog" aria-label={panel}>
        <div class="bar">{panel}<div class="spacer"/><IconButton label="关闭" onClick={() => setPanel("")}><X/></IconButton></div>
        {panel === "搜索对话" && <>
          <input autoFocus placeholder="搜索对话或消息" value={query} onInput={e => setQuery(e.currentTarget.value)}/>
          {chats.filter(c => [c.title, ...c.turns.flatMap(t => [t.text, t.reply])]
            .some(v => v?.toLowerCase().includes(query.toLowerCase()))).map(row)}
        </>}
        {panel === "添加项目" && <form onSubmit={e => {
          e.preventDefault();
          const name = query.trim();
          if (!name || projects.includes(name)) return;
          setProjects([...projects, name]);
          create(name);
        }}>
          <input autoFocus placeholder="示例项目名称" value={query} onInput={e => setQuery(e.currentTarget.value)}/>
          <button class="primary-action" disabled={!query.trim() || projects.includes(query.trim())}>添加项目</button>
        </form>}
      </div>
    </div>}
  </div>;
}

const desktop = document.getElementById("desktop");
new ResizeObserver(([entry]) => {
  desktop.style.transform = `scale(${entry.contentRect.width / 1040})`;
}).observe(desktop.parentElement);
render(<Desktop/>, desktop);
