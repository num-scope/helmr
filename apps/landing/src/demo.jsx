/** @jsxImportSource preact */
import { t } from "./demo-locale.js";
import { render } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import {
  ArrowUp, Bell, Check, ChevronDown, ChevronRight, Circle, Clock,
  Folder, FolderOpen, FolderPlus, GitBranch, Layers, LayoutGrid, Loader, Monitor,
  PanelLeft, Paperclip, Pencil, Plus, Search, Settings, ShieldCheck, Square, SquarePen, X, Zap,
} from "lucide-preact";
import { featured } from "./examples.js";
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
const focusControl = node => node?.focus({ preventScroll: true });
const titles = {
  review: t.reviewTitle, execution: t.executionTitle, decision: t.decisionTitle, report: t.reportTitle,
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
    id, project, agent, model: models[agent][0], title: titles[id] ?? t.newChatTitle,
    draft: "", effort: "High", permission: t.acceptEdits, turns,
    status: sample?.status, queue: sample?.queue?.map(q => q.text) ?? [],
  };
}

function Mark({ chat, model = false }) {
  const src = model && chat.agent === "Codex" ? openai :
    !model && !chat.turns.length ? "/assets/helmr.svg" : `/assets/${chat.agent.toLowerCase()}.webp`;
  return <img class="agent" alt={chat.agent} src={src}/>;
}
function Status({ chat }) {
  if (chat.status === "working") return <Loader class="running" aria-label={t.working}/>;
  if (chat.status === "blocked") return <Bell class="waiting" aria-label={t.waiting}/>;
  return <Circle class="idle" aria-label={t.idle}/>;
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
  const canSteer = working && (chat.agent === "Codex" || chat.agent === "Pi");
  function steer(index) {
    const last = chat.turns.at(-1);
    const guidance = [...(last.guidance ?? []), chat.queue[index]];
    update({
      turns: [...chat.turns.slice(0, -1), { ...last, guidance }],
      queue: chat.queue.filter((_, i) => i !== index),
    });
  }
  const fresh = !chat.turns.length;
  const full = working && chat.queue.length >= 4;
  const action = working ? t.queueAction : t.send;
  const submit = () => {
    if (chat.draft.trim() && !full) {
      send(chat.draft.trim());
      box.current.focus({ preventScroll: true });
    }
  };
  return <div class="compose">
    {!!chat.queue.length && <div class="queue">
      {chat.queue.map((text, i) => <div class="queued" key={i}>
        <span title={t.queue}><Clock role="img" aria-label={t.queue}/>{i+1}/{chat.queue.length}</span><b>{text}</b>
        {canSteer && <button onClick={() => steer(i)} title={t.steerTask} aria-label={t.steerQueued(i+1)}>{t.steer}</button>}
        <button class="withdraw" onClick={() => update({ queue: chat.queue.filter((_, n) => i !== n) })}>{t.withdraw}</button>
      </div>)}
    </div>}
    <div class="entry">
      <textarea aria-label={t.input} ref={box} rows="3" value={chat.draft}
        placeholder={full ? t.queueFull : working ? t.next : (fresh ? t.describe : t.continueChat) + t.hint}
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
        <Picker label={t.files} options={files} choose={insert}><Paperclip/></Picker>
        <Picker label={t.model} value={chat.model}
          options={Object.entries(models).flatMap(([agent, list]) => list.map(m => agent + " · " + m))}
          choose={name => { const [agent, model] = name.split(" · "); update({ agent, model }); }}>
          <Mark chat={chat} model/>
        </Picker>
        <Picker label="Reasoning effort" value={chat.effort} options={["Low", "Medium", "High", "Extra High"]}
          choose={effort => update({ effort })}><Zap/></Picker>
        {chat.agent !== "Pi" && <Picker label={t.permissions} value={chat.permission}
          options={[t.readOnly, t.acceptEdits, t.fullAccess]} choose={permission => update({ permission })}>
          {chat.permission === t.acceptEdits ? <Pencil/> : <ShieldCheck/>}
        </Picker>}
        <div class="spacer"/>
        {working && <button class="stop" aria-label={t.stop} title={t.stopTask} onClick={stop}><Square/></button>}
        {(!working || chat.draft.trim()) && <button class="send" aria-label={working ? t.queue : t.send}
          disabled={!chat.draft.trim() || full} title={full ? t.queueFull : action} onClick={submit}><ArrowUp/></button>}
      </div>
    </div>
    <div class="context">
      {fresh ? <Picker label={t.chooseProject} value={chat.project} options={projects} choose={changeFolder}><Folder/></Picker>
        : <span><Folder/>{chat.project}</span>}
      <span><Monitor/>{t.local}</span><span><GitBranch/>main</span>
    </div>
  </div>;
}

function Desktop() {
  const [projects, setProjects] = useState(folders);
  const [chats, setChats] = useState(() => [
    session("start", folders[0]), session("review", folders[0]), session("execution", folders[0]),
    session("decision", folders[0], "Pi"), session("report", folders[1], "Grok"),
    { ...session("core", folders[2]), title: t.sshTitle, turns: [
      { text: t.sshQuestion, reply: t.sshAnswer },
    ] },
  ]);
  const [tabs, setTabs] = useState(["start", "review", "execution", "decision"]);
  const [active, setActive] = useState("start");
  const [collapsed, setCollapsed] = useState([]);
  const [panel, setPanel] = useState("");
  const [closing, setClosing] = useState(null);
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
  function requestClose(c, event) {
    if (panel || !c.turns.length) return;
    if (event) {
      event.preventDefault();
      const rect = desktop.getBoundingClientRect();
      const scale = desktop.offsetWidth / rect.width;
      setClosing({
        chat: c,
        left: Math.min((event.clientX - rect.left) * scale, desktop.offsetWidth - 172),
        top: Math.min((event.clientY - rect.top) * scale, desktop.offsetHeight - 52),
      });
      setPanel(t.closeAgent);
    } else {
      setClosing({ chat: c });
      setPanel(t.closeConfirm);
    }
  }
  function close(id) {
    setPanel("");
    setClosing(null);
    if (id === active) setNote("");
    const remaining = chats.filter(c => c.id !== id);
    const rest = tabs.filter(tab => tab !== id);
    if (!rest.length) {
      const item = session("draft-" + ++counter.current, chat.project);
      setChats([...remaining, item]);
      setTabs([item.id]);
      setActive(item.id);
      return;
    }
    setTabs(rest);
    if (id === active) setActive(rest[Math.min(tabs.indexOf(id), rest.length - 1)]);
    setChats(remaining);
  }
  function openPanel(name) {
    setQuery("");
    setPanel(name);
  }
  function send(text, key) {
    if (chat.status === "working") {
      if (chat.queue.length >= 4) return;
      update({ draft: "", queue: [...chat.queue, text] });
      return;
    }
    const example = key ?? (/图表|流程|数据|对比|统计|chart|flow|diagram|data|compare|report/i.test(text) ? "report" : /确认|选择|清空|confirm|choose|clear|decision/i.test(text)
      ? "decision" : /计划|进度|运行|plan|progress|run|execute/i.test(text) ? "execution" : "review");
    const sample = examples[example];
    update({
      title: fresh ? text.split("\n")[0].slice(0, 24) : chat.title,
      draft: "", turns: [...chat.turns, { text, sample }], status: sample.status, queue: [],
    });
    clearTimeout(timer.current);
    setNote(t.demoNotice);
    timer.current = setTimeout(() => setNote(""), 3000);
  }
  function finish(answer) {
    const last = { ...chat.turns.at(-1), answer, stopped: !answer };
    update({ turns: [...chat.turns.slice(0, -1), last], status: "idle",
      draft: [...chat.queue, chat.draft].filter(Boolean).join("\n"), queue: [] });
  }
  function row(c) {
    return <button key={c.id} class="session" aria-current={c.id === active} onClick={() => show(c.id)}
      onContextMenu={e => requestClose(c, e)}>
      <Mark chat={c}/><b>{c.title}</b><span class="row-status"><Status chat={c}/></span>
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
    <aside inert={!!panel}>
      <div class="window-bar">
        <IconButton label={t.collapseSidebar} disabled><PanelLeft/></IconButton>
      </div>
      <div class="bar">
        <button disabled><LayoutGrid/>{t.spaces}<ChevronDown/></button>
        {!!blocked.length && <button class="waiting" title={t.waiting} onClick={() => show(blocked[0].id)}><Bell/>{blocked.length}</button>}
        <div class="spacer"/>
        <IconButton label={t.search} onClick={() => openPanel(t.search)}><Search/></IconButton>
        <IconButton label={t.addProject} onClick={() => openPanel(t.addProject)}><FolderPlus/></IconButton>
        <IconButton label={t.newChat} onClick={() => create(chat.project)}><SquarePen/></IconButton>
      </div>
      <div class="tree">
        <button class="space" disabled>
          <Layers/>{t.development}<ChevronDown/><div class="spacer"/><span class="project-count">{projects.length}</span>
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
              <IconButton label={t.newIn(project)} onClick={() => create(project)}><Plus/></IconButton>
            </div>
            {!collapsed.includes(project) && <div class="sessions">
              {chats.filter(c => c.project === project && c.turns.length).map(row)}
            </div>}
          </div>)}
      </div>
      <div class="machine">
        <button disabled><Monitor/>{t.computer}<ChevronDown/><i/></button>
        <div class="spacer"/>
        <IconButton label={t.settings} disabled><Settings/></IconButton>
      </div>
    </aside>
    <div class="desk" inert={!!panel}>
      <div class="tabs" ref={tablist}>
        {tabs.map(id => {
          const c = chats.find(t => t.id === id);
          return <div class="tab" aria-current={id === active} key={id} onContextMenu={e => requestClose(c, e)}>
            <button onClick={() => show(id)}><Mark chat={c}/><b>{c.title}</b></button>
            <IconButton label={c.turns.length ? t.closeAgentNamed(c.title) : t.closeTab(c.title)}
              onClick={() => c.turns.length ? requestClose(c) : close(id)}>
              <X/>{c.turns.length > 0 && <Status chat={c}/>}
            </IconButton>
          </div>;
        })}
        <IconButton label={t.newTab} onClick={() => create(chat.project)}><Plus/></IconButton>
      </div>
      <section class={fresh ? "chat welcome" : "chat"} key={chat.id}>
        {fresh ? <><img src="/assets/helmr.svg" alt="Helmr"/><strong>{t.welcome}</strong></> :
          <Conversation chat={chat} finish={finish}/>}
        {chat.status !== "blocked" && <Composer chat={chat} update={update} send={send} stop={() => finish()}
          projects={projects} changeFolder={project => update({project})}/>}
        {note && <div class="notice" role="status">{note}</div>}
      </section>
    </div>
    {panel && <div class="shade" onClick={e => { if (e.target === e.currentTarget) setPanel(""); }}>
      {panel === t.closeAgent ?
        <div class="choices" role="menu" style={{ left: closing.left, top: closing.top, bottom: "auto" }}>
          <button role="menuitem" ref={focusControl} onClick={() => setPanel(t.closeConfirm)}><X/>{t.closeAgent}</button>
        </div> :
      <div class="panel" role="dialog" aria-label={panel}>
        <div class="bar">{panel}<div class="spacer"/><IconButton label={t.close} onClick={() => setPanel("")}><X/></IconButton></div>
        {panel === t.closeConfirm && <div class="confirm-close">
          <strong>{closing.chat.title}</strong>
          <span>{t.computer} · {closing.chat.project}</span>
          <div>{t.closeHint}</div>
          {["working", "blocked"].includes(closing.chat.status) && <div>{t.closeRunning}</div>}
          {closing.chat.draft.trim() && <div>{t.closeDraft}</div>}
          <div class="close-actions">
            <button ref={focusControl} onClick={() => setPanel("")}>{t.cancel}</button>
            <button class="danger" onClick={() => close(closing.chat.id)}>{t.closeAgent}</button>
          </div>
        </div>}
        {panel === t.search && <>
          <input autoFocus placeholder={t.searchPlaceholder} value={query} onInput={e => setQuery(e.currentTarget.value)}/>
          {chats.filter(c => [c.title, ...c.turns.flatMap(t => [t.text, t.reply])]
            .some(v => v?.toLowerCase().includes(query.toLowerCase()))).map(row)}
        </>}
        {panel === t.addProject && <form onSubmit={e => {
          e.preventDefault();
          const name = query.trim();
          if (!name || projects.includes(name)) return;
          setProjects([...projects, name]);
          create(name);
        }}>
          <input autoFocus placeholder={t.projectName} value={query} onInput={e => setQuery(e.currentTarget.value)}/>
          <button class="primary-action" disabled={!query.trim() || projects.includes(query.trim())}>{t.addProject}</button>
        </form>}
      </div>}
    </div>}
  </div>;
}

const desktop = document.getElementById("desktop");
new ResizeObserver(([entry]) => {
  desktop.style.transform = `scale(${entry.contentRect.width / 1040})`;
}).observe(desktop.parentElement);
render(<Desktop/>, desktop);
