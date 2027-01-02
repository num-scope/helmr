//! Desktop snapshots for the project gallery. Compiled only by the opt-in scene test.
use super::*;
use helmr_protocol::{
    Capabilities, Item, ModelControls, ModelOption, ModelSource,
    git::{Repo, Tree},
};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, time::Duration};

// The example has no daemon, host connections or tool execution.
pub(super) mod client {
    use helmr_client::InstallRequest;
    pub use helmr_client::Update;
    use helmr_protocol::Command;
    pub struct Client {
        pub(super) replies: std::sync::mpsc::Sender<Update>,
        pub inbox: std::sync::mpsc::Receiver<Update>,
        pub message: std::cell::RefCell<Option<Command>>,
        pub accept_sends: bool,
    }
    impl Client {
        pub fn start(_: String, _: impl Fn()) -> Self {
            let (replies, inbox) = std::sync::mpsc::channel();
            Self {
                replies,
                inbox,
                message: Default::default(),
                accept_sends: false,
            }
        }
        pub fn install_and_connect(_: InstallRequest, _: impl Fn()) -> Self {
            unreachable!()
        }
        pub fn server_version(&self) -> Option<String> {
            None
        }
        pub fn send(&self, command: Command) -> bool {
            if matches!(command, Command::Providers {} | Command::Unsubscribe { .. }) {
                return true;
            }
            // Switching to a preloaded task still needs Core's subscription acknowledgement.
            if let Command::Subscribe {
                from_seq: Some(seq),
                ..
            } = command
            {
                let reply = helmr_protocol::Response {
                    id: serde_json::Value::Null,
                    ok: true,
                    result: Some(serde_json::json!({"mode":"delta","through_seq":seq})),
                    error: None,
                };
                return self
                    .replies
                    .send(Update::Reply(Box::new(command), reply))
                    .is_ok();
            }
            if matches!(command, Command::Send { .. } | Command::CancelQueued { .. }) {
                self.message.replace(Some(command));
                return self.accept_sends;
            }
            false
        }
        pub fn send_with_upload(&self, _: Command) -> bool {
            false
        }
    }
}

struct Preview {
    desktop: Desktop,
    preferences: bool,
}

impl App for Preview {
    fn ui(&mut self, ui: &mut Ui) {
        let d = &mut self.desktop;
        d.model.as_mut().unwrap().poll();
        if self.preferences {
            d.settings.show(
                ui,
                d.model.as_mut().unwrap(),
                &mut d.nav,
                &d.inactive,
                &mut d.notifications,
            );
        } else {
            d.workspace(ui);
        }
    }
}

fn desktop(s: &Value, dark: bool) -> Desktop {
    let cwd = "scenes/Atlas";
    let agent = s["agent"].as_str().unwrap_or("codex");
    let model = match agent {
        "pi" => "Claude Sonnet 4.6",
        "claude" => "Claude Sonnet",
        "antigravity" => "Gemini Flash",
        "grok" => "Grok Build",
        _ => "GPT-5.4",
    };
    let permission = match agent {
        "claude" | "antigravity" => "on-request",
        "grok" => "auto",
        "pi" => "read-only",
        _ => "workspace-write",
    };
    let fresh = s["fresh"] == true;
    let mut prefs = Prefs {
        folder: cwd.into(),
        dark: Some(dark),
        collapsed: s["mini"] == true,
        ..Default::default()
    };
    let english = s["english"] == true;
    if s["classic"] == true {
        prefs.settings.activity_bar = false;
    }
    prefs.settings.language = if english {
        crate::i18n::Language::English
    } else {
        crate::i18n::Language::Chinese
    };
    prefs.settings.language.install();
    let space = if english {
        "Development"
    } else {
        "开发空间"
    };
    prefs.workspace.spaces.push(space.into());
    prefs.init_workspace();
    prefs.settings.editor.kind = match s["editor"].as_str() {
        Some("zed") => crate::editor::Kind::Zed,
        Some("code") => crate::editor::Kind::Code,
        Some("antigravity") => crate::editor::Kind::Antigravity,
        _ => crate::editor::Kind::Winc,
    };
    prefs.settings.body_size = s["size"].as_i64().unwrap_or(14) as i32;
    prefs.settings.steer_followups = s["steer"] == true;
    let mut m = Model::new(client::Client::start("".into(), || {}), prefs);
    m.online = true;
    m.projectless_chats = true;
    m.providers = vec![
        "codex".into(),
        "claude".into(),
        "antigravity".into(),
        "pi".into(),
        "grok".into(),
    ];
    if s["preferences"] == true {
        m.providers.pop();
        m.agents.supported = Some(true);
        m.agent_reply(
            helmr_protocol::Command::InspectProviders {},
            json!({
                "codex": {"version": "0.128.0", "path": "/opt/homebrew/bin/codex"},
                "claude": {"version": "2.1.352", "path": "/Users/demo/.local/bin/claude"},
                "antigravity": {"version": "1.6.7", "path": "/opt/homebrew/bin/agy"},
                "pi": {"version": "0.75.0", "path": "/Users/demo/.local/bin/pi"},
                "grok": {}
            }),
            None,
        );
    }
    let supplier = match agent {
        "claude" => "Anthropic",
        "antigravity" => "Google",
        _ => "OpenAI",
    };
    let source = ModelSource {
        model_provider: supplier.to_lowercase(),
        profile: None,
    };
    m.capabilities.insert(
        agent.into(),
        Capabilities {
            images: true,
            interrupt: true,
            approvals: true,
            questions: true,
            turn_options: true,
            model_pick: true,
            steer: matches!(agent, "codex" | "pi"),
            queue: true,
            resume: true,
            permission_change: true,
            permission_modes: vec![permission.into()],
            effort_levels: vec!["high".into()],
            ..Default::default()
        },
    );
    m.catalogs.entry(agent.into()).or_default().insert(
        cwd.into(),
        crate::models::Catalog {
            models: vec![ModelOption {
                id: model.into(),
                name: model.into(),
                source: source.clone(),
                provider_name: supplier.into(),
                current: true,
                controls: ModelControls {
                    effort_levels: ["low", "medium", "high", "xhigh"]
                        .map(String::from)
                        .to_vec(),
                    default_effort: Some("high".into()),
                    ..Default::default()
                },
            }],
            ..Default::default()
        },
    );
    let models = m.catalogs[agent][cwd].models.clone();
    m.catalogs.get_mut(agent).unwrap().insert(
        String::new(),
        crate::models::Catalog {
            models,
            ..Default::default()
        },
    );
    m.ensure_draft();
    let mut view = state::Timeline::default();
    view.synced = true;
    view.seq = 1000;
    view.can_queue = true;
    view.interrupted = s["stopped"] == true;
    if let Some(queue) = s.get("queue") {
        view.queue = serde_json::from_value(queue.clone()).unwrap();
    }
    if let Some(items) = s["items"].as_array() {
        for (n, it) in items.iter().enumerate() {
            let seq = n as u64 + 1;
            let id = it["id"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| seq.to_string());
            let mut meta = it.get("meta").cloned().unwrap_or_else(|| json!({}));
            if let Some(seconds) = it["elapsed"].as_u64() {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64;
                meta["turn_started_at"] = json!(now - seconds * 1000);
                meta["updated_at"] = json!(now);
            }
            view.items.push(Item {
                id,
                session: "demo".into(),
                turn_id: Some(it["turn"].as_str().unwrap_or("T").into()),
                created_seq: seq,
                updated_seq: seq,
                kind: serde_json::from_value(it["kind"].clone()).unwrap(),
                state: serde_json::from_value(it.get("state").cloned().unwrap_or(json!("done")))
                    .unwrap(),
                text: it["text"].as_str().unwrap_or("").into(),
                meta,
                blocks: it["blocks"].as_array().cloned().unwrap_or_default(),
            });
        }
    }
    let status: Status =
        serde_json::from_value(s.get("status").cloned().unwrap_or(json!("idle"))).unwrap();
    let open_elsewhere = s["open_elsewhere"] == true;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut base = Summary {
        chat: false,
        id: "demo".into(),
        provider: agent.into(),
        cwd: cwd.into(),
        model: Some(model.into()),
        model_source: Some(source),
        title: Some(s["title"].as_str().unwrap_or("优化搜索响应").into()),
        status,
        open_elsewhere,
        updated_at: now,
        seq: 1000,
        bot_id: None,
        bot_name: None,
        bot_home: false,
        settings: Default::default(),
        active_turn_id: (!open_elsewhere && matches!(status, Status::Working | Status::Blocked))
            .then(|| "T".to_string()),
        pending_count: usize::from(status == Status::Blocked),
        last_completed_seq: (status == Status::Idle).then_some(1000),
    };
    base.settings.permission_mode = Some(permission.into());
    base.settings.effort = Some("high".into());
    if !fresh {
        m.prefs.selected = "demo".into();
        m.summaries.insert("demo".into(), base.clone());
        m.timelines.insert("demo".into(), view);
        m.prefs.read.insert("demo".into(), 1000);
    }
    let activity = s["activity"] == true;
    for (n, (name, zh, en, pr, state)) in [
        (cwd, "索引更新策略", "Review indexing", "pi", Status::Idle),
        (cwd, "回归测试", "Test search", "codex", Status::Working),
        (
            "Beacon",
            "仪表盘样式",
            "Style the dashboard",
            "grok",
            Status::Working,
        ),
        (
            "Beacon",
            "数据导出",
            "Export to CSV",
            "codex",
            Status::Blocked,
        ),
        (
            "Orchid",
            "整理开发文档",
            "Write the setup guide",
            "pi",
            Status::Idle,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        m.prefs.workspace.ensure(name);
        let id = format!("other{n}");
        let status = if activity { state } else { Status::Idle };
        m.summaries.insert(
            id.clone(),
            Summary {
                id: id.clone(),
                open_elsewhere: false,
                provider: pr.to_string(),
                cwd: name.to_string(),
                title: Some(if english { en } else { zh }.into()),
                status,
                pending_count: usize::from(status == Status::Blocked),
                updated_at: now - ((n + 1) * 13 * 60 * 1000) as u64,
                active_turn_id: matches!(status, Status::Working | Status::Blocked)
                    .then(|| "T".into()),
                ..base.clone()
            },
        );
        if !activity || name == cwd {
            m.prefs.read.insert(id, 1000);
        }
    }
    if let Some(text) = s["draft"].as_str() {
        m.drafts.insert(m.compose_key().to_owned(), text.into());
    }
    if s.get("bots").is_some() || s.get("bot").is_some() {
        m.bots_enabled = true;
        if let Some(board) = s.get("work") {
            m.work.available = true;
            m.work
                .receive(helmr_protocol::work::Action::List, board.clone(), None);
        }
        m.prefs.settings.view = workspace::View::Bots;
    }
    if let Some(bots) = s.get("bots") {
        m.bots = serde_json::from_value(bots.clone()).unwrap();
    } else if let Some(stage) = s["bot"].as_str() {
        let bot = bot::Preset {
            id: "review".into(),
            name: "代码审查".into(),
            avatar: "helmr:owl".into(),
            group: "开发".into(),
            provider: agent.into(),
            model: model.into(),
            model_source: base.model_source.clone(),
            ..Default::default()
        };
        m.bots.push(bot.clone());
        if fresh {
            m.choices.insert(m.compose_key().into(), bot);
        } else if stage == "draft" {
            m.delegates.insert("demo".into(), state::Delegation { bot });
        } else if matches!(stage, "approval" | "question" | "result" | "failed") {
            let mut task = base.clone();
            task.id = "job".into();
            task.title = Some("检查搜索边界条件".into());
            task.bot_id = Some(bot.id);
            task.bot_name = Some(bot.name);
            let mut timeline = state::Timeline::default();
            timeline.seq = task.seq;
            timeline.synced = true;
            let mut item = m.timelines["demo"]
                .items
                .iter()
                .rfind(|item| item.kind == helmr_protocol::Kind::Assistant)
                .unwrap()
                .clone();
            item.session.clone_from(&task.id);
            item.id = "result".into();
            item.text =
                "清空时计时器会取消。建议补一条用例，验证清空后迟到的旧结果不会覆盖空列表。".into();
            if stage == "failed" {
                task.last_completed_seq = None;
                let mut request = item.clone();
                request.id = "request".into();
                request.kind = helmr_protocol::Kind::User;
                request.text = "检查快速搜索在连续输入和清空查询时的行为。".into();
                timeline.items.push(request);
                item.kind = helmr_protocol::Kind::Error;
                item.state = helmr_protocol::State::Failed;
                item.text = "连接智能体超时，请稍后重试。".into();
            } else if stage != "result" {
                task.status = Status::Blocked;
                task.pending_count = 1;
                task.active_turn_id = item.turn_id.clone();
                task.last_completed_seq = None;
                item.state = helmr_protocol::State::Pending;
                item.text.clear();
                if stage == "question" {
                    item.kind = helmr_protocol::Kind::Question;
                    item.meta = json!({"questions":s["questions"]});
                } else {
                    item.kind = helmr_protocol::Kind::Approval;
                    item.meta = json!({"detail":{"command":"cargo test search","cwd":cwd}});
                }
            }
            timeline.items.push(item);
            m.timelines.insert(task.id.clone(), timeline);
            m.prefs.task_links.insert(
                task.id.clone(),
                state::TaskLink {
                    source: "demo".into(),
                    after: Some("2".into()),
                },
            );
            m.summaries.insert(task.id.clone(), task);
        }
    }
    if let Some(arr) = s["expand"].as_array() {
        for x in arr {
            m.expanded.insert(x.as_str().unwrap().to_string());
        }
    }
    m.focus = false;
    if s["welcome"] == true {
        m.prefs.onboarding = Some(crate::welcome::Step::Agents);
        m.agents.supported = Some(true);
        m.providers.pop();
    }
    let mut app = Desktop {
        model: Some(m),
        ..Default::default()
    };
    if let Some(version) = s["downloaded"].as_str() {
        app.settings.updates.downloaded(version);
        app.settings
            .updates
            .check_restart(app.model.as_ref().unwrap(), &app.inactive);
    }
    app.nav.git.repo = Some(Repo {
        branches: vec![],
        trees: vec![Tree {
            cwd: cwd.into(),
            branch: "main".into(),
            ..Default::default()
        }],
    });
    app
}

#[test]
fn composer_sends_on_the_first_enter_after_composition() {
    use cpui::{Key, Shortcut};

    for enter in [Shortcut::new(Key::Enter), Shortcut::command(Key::Enter)] {
        let mut app = Preview {
            desktop: desktop(&json!({}), false),
            preferences: false,
        };
        let m = app.desktop.model.as_mut().unwrap();
        m.focus = true;
        m.client.accept_sends = true;
        m.prefs.settings.command_enter = enter == Shortcut::command(Key::Enter);
        let mut ctx = cpui::Context::new(theme(false, 0));
        let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
        for _ in 0..3 {
            ctx.frame(&mut surface, &mut app);
        }

        ctx.input.text.push('你');
        ctx.input.preedit = "hao".into();
        ctx.frame(&mut surface, &mut app);
        ctx.input.push_shortcut(Shortcut::new(Key::Enter));
        ctx.frame(&mut surface, &mut app);
        let m = app.desktop.model.as_ref().unwrap();
        assert!(m.client.message.take().is_none());
        assert_eq!(m.drafts["demo"], "你");

        ctx.input.preedit.clear();
        ctx.input.text.push('好');
        ctx.input.push_shortcut(enter);
        ctx.frame(&mut surface, &mut app);
        let m = app.desktop.model.as_ref().unwrap();
        assert!(matches!(
            m.client.message.take(),
            Some(helmr_protocol::Command::Send { text, mode, .. }) if text == "你好" && mode == "start"
        ));
    }
}

#[test]
fn composer_only_gives_enter_to_an_active_completion() {
    use cpui::{Key, Shortcut};

    let mut app = Preview {
        desktop: desktop(&json!({}), false),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    m.focus = true;
    m.client.accept_sends = true;
    m.bots_enabled = true;
    m.prefs.settings.show_bots = true;
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }

    ctx.input.text.push_str("/auto");
    ctx.frame(&mut surface, &mut app);
    ctx.input.push_shortcut(Shortcut::new(Key::Enter));
    ctx.frame(&mut surface, &mut app);
    let m = app.desktop.model.as_ref().unwrap();
    assert!(m.client.message.take().is_none());

    ctx.input.push_shortcut(Shortcut::command('a'));
    ctx.frame(&mut surface, &mut app);
    ctx.input.text.push('/');
    ctx.frame(&mut surface, &mut app);
    ctx.input.text.push_str("tmp/log");
    ctx.input.push_shortcut(Shortcut::new(Key::Enter));
    ctx.frame(&mut surface, &mut app);
    let m = app.desktop.model.as_ref().unwrap();
    assert!(matches!(
        m.client.message.take(),
        Some(helmr_protocol::Command::Send { text, .. }) if text == "/tmp/log"
    ));
}

#[test]
fn follow_up_shortcuts_work_independently_of_the_send_button() {
    use cpui::{Key, Shortcut};

    let enter = Shortcut::new(Key::Enter);
    let command = Shortcut::command(Key::Enter);
    for (scene, shortcut, expected) in [
        (json!({"status":"working"}), command, "steer"),
        (json!({"status":"working", "steer":true}), enter, "queue"),
        (
            json!({"status":"working", "steer_key":"mod-shift-enter"}),
            command.shift(),
            "steer",
        ),
        (
            json!({"status":"working", "agent":"claude"}),
            command,
            "queue",
        ),
        (json!({"status":"blocked"}), command, "queue"),
    ] {
        let mut app = Preview {
            desktop: desktop(&scene, false),
            preferences: false,
        };
        let m = app.desktop.model.as_mut().unwrap();
        m.focus = true;
        m.client.accept_sends = true;
        if let Some(key) = scene["steer_key"].as_str() {
            m.prefs
                .settings
                .keys
                .insert(actions::SEND_OR_STEER, key.into());
        }
        let mut ctx = cpui::Context::new(theme(false, 0));
        let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
        for _ in 0..3 {
            ctx.frame(&mut surface, &mut app);
        }
        ctx.input.text.push_str("检查测试");
        ctx.input.push_shortcut(shortcut);
        ctx.frame(&mut surface, &mut app);
        let m = app.desktop.model.as_ref().unwrap();
        let Some(helmr_protocol::Command::Send { mode, text, .. }) = m.client.message.take() else {
            panic!("{scene} {shortcut:?} did not send");
        };
        assert_eq!(mode, expected, "{scene} {shortcut:?}");
        assert_eq!(text, "检查测试");
    }
}

#[test]
fn composer_recall_preserves_draft_and_selection() {
    use cpui::{Key, Shortcut};

    let mut app = Preview {
        desktop: desktop(
            &json!({
                "draft": "草稿",
                "items": [
                    {"kind":"user", "text":"first"},
                    {"kind":"user", "text":"second"},
                    {"kind":"assistant", "text":"reply"},
                    {"kind":"user", "text":"second"}
                ]
            }),
            false,
        ),
        preferences: false,
    };
    app.desktop.model.as_mut().unwrap().focus = true;
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    for (key, expected) in [
        (Key::Up, "草稿"),
        (Key::Up, "second"),
        (Key::Up, "first"),
        (Key::Down, "second"),
        (Key::Down, "草稿"),
        (Key::Home, "草稿"),
        (Key::Up, "second"),
        (Key::Escape, "草稿"),
    ] {
        ctx.input.push_shortcut(Shortcut::new(key));
        ctx.frame(&mut surface, &mut app);
        let tree = ctx.accessibility();
        let (_, input) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        assert_eq!(input.value(), Some(expected), "{key:?}");
    }
    ctx.input.push_shortcut(Shortcut::command('a'));
    ctx.frame(&mut surface, &mut app);
    ctx.input.push_shortcut(Shortcut::new('c').ctrl());
    assert_eq!(
        ctx.frame(&mut surface, &mut app).clipboard.as_deref(),
        Some("草稿")
    );
    ctx.input.push_shortcut(Shortcut::new(Key::Right));
    ctx.frame(&mut surface, &mut app);
    ctx.input.push_shortcut(Shortcut::new('c').ctrl());
    ctx.frame(&mut surface, &mut app);
    assert!(app.desktop.model.as_ref().unwrap().drafts["demo"].is_empty());
}

#[test]
fn editing_a_queue_entry_waits_for_withdrawal_and_sends_a_new_follow_up() {
    use helmr_protocol::{Command, Response};
    let mut app = Preview {
        desktop: desktop(
            &json!({"status":"working","steer":true,"queue":[
                {"id":"first","text":"检查搜索","attachments":["/tmp/search.txt"]},
                {"id":"second","text":"更新文档"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    m.client.accept_sends = true;
    m.drafts.insert("demo".into(), "草稿".into());
    m.edit_queued(m.timelines["demo"].queue[0].clone());
    assert!(m.client.message.take().is_none());
    assert_eq!(m.drafts.remove("demo").unwrap(), "草稿");

    for ok in [false, true] {
        m.edit_queued(m.timelines["demo"].queue[0].clone());
        let cmd = m.client.message.take().unwrap();
        assert!(matches!(&cmd, Command::CancelQueued { item_id, .. } if item_id == "first"));
        assert!(!m.has_content("demo"));
        if ok {
            m.client
                .replies
                .send(client::Update::Event(
                    "queue.removed".into(),
                    json!({"session":"demo","seq":1001,"item_id":"first"}),
                ))
                .unwrap();
        }
        m.client
            .replies
            .send(client::Update::Reply(
                Box::new(cmd),
                Response {
                    id: Value::Null,
                    ok,
                    result: ok.then(|| json!({"item_id":"first"})),
                    error: None,
                },
            ))
            .unwrap();
        m.poll();
        assert_eq!(m.has_content("demo"), ok);
        assert!(m.pending.is_empty());
    }
    assert_eq!(m.timelines["demo"].queue[0].id, "second");
    assert_eq!(m.drafts["demo"], "检查搜索");
    assert_eq!(m.files["demo"], ["/tmp/search.txt"]);
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    ctx.input.text.push_str("结果");
    ctx.frame(&mut surface, &mut app);
    ctx.input
        .push_shortcut(cpui::Shortcut::new(cpui::Key::Enter));
    ctx.frame(&mut surface, &mut app);
    let cmd = app
        .desktop
        .model
        .as_ref()
        .unwrap()
        .client
        .message
        .take()
        .unwrap();
    assert!(matches!(cmd, Command::Send { mode, text, attachments, .. }
        if mode == "queue" && text == "检查搜索结果" && attachments == ["/tmp/search.txt"]));
}

#[test]
fn restored_replies_show_copy_only_after_the_last_plain_fragment() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"items": [
                {"kind":"user", "text":"check"},
                {"kind":"assistant", "text":"checking files"},
                {"kind":"assistant", "text":"running tests"},
                {"kind":"assistant", "text":"all passed"},
                {"kind":"assistant", "text":"next reply", "turn":"next"},
                {"kind":"assistant", "text":"notice", "turn":"next", "meta":{"delivery":"async"}}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 900., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    let tree = ctx.accessibility();
    let labels = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().or_else(|| node.value()));
    for text in [
        "checking files",
        "running tests",
        "all passed",
        "next reply",
        "notice",
    ] {
        assert!(labels.clone().any(|label| label.contains(text)), "{text}");
    }
    assert_eq!(
        labels
            .filter(|label| *label == tr!("copy-markdown"))
            .count(),
        4
    );
}

#[test]
fn inline_links_show_the_original_address_under_the_pointer() {
    let github = "https://github.com/num-scope/helmr/issues/42?x=1&y=2#details";
    let other = "https://example.org/docs/getting-started?lang=en";
    let mut app = Preview {
        desktop: desktop(
            &json!({"items": [
                {"kind":"user", "text":format!("See {github} or {other}.")}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut theme = theme(false, 0);
    theme.motion = 0.;
    let mut ctx = cpui::Context::new(theme);
    let mut surface =
        cpui::Offscreen::with_fonts(1000., 600., 1., &crate::design::fonts("", "")).unwrap();
    let mut now = std::time::Instant::now();
    for _ in 0..4 {
        ctx.frame(&mut surface, &mut app);
    }
    for (label, original) in [
        ("num-scope/helmr #42", github),
        ("example.org/…/getting-started", other),
    ] {
        let tree = ctx.accessibility();
        let bounds = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == cpui::accesskit::Role::Link
                    && node.label().is_some_and(|l| l.ends_with(label))
            })
            .and_then(|(_, node)| node.bounds())
            .unwrap();
        ctx.input.pointer = Some((
            ((bounds.x0 + bounds.x1) / 2.) as f32,
            ((bounds.y0 + bounds.y1) / 2.) as f32,
        ));
        for _ in 0..3 {
            now += Duration::from_millis(300);
            ctx.input.time = Some(now);
            ctx.frame(&mut surface, &mut app);
        }
        assert!(
            ctx.accessibility()
                .nodes
                .iter()
                .any(|(_, node)| { node.label().or_else(|| node.value()) == Some(original) }),
            "{label}"
        );
    }
}

#[test]
fn live_tools_share_a_collapsed_status_until_reply_text_arrives() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"status":"working", "items":[
                {"kind":"user", "text":"check"},
                {"kind":"assistant", "meta":{"phase":"commentary"}, "text":"Checking…"},
                {"kind":"tool_call", "meta":{"activity":"search", "title":"search detail"}},
                {"kind":"tool_call", "meta":{"activity":"read", "path":"app.rs", "title":"read detail"}},
                {"kind":"tool_call", "id":"cmd", "meta":{"type":"commandExecution"}, "text":"cargo check"},
                {"kind":"tool_result", "meta":{"call_id":"cmd"}, "text":"ok"},
                {"kind":"tool_call", "state":"streaming", "meta":{"activity":"read", "path":"app.rs", "title":"read detail"}},
                {"kind":"assistant", "state":"streaming"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for (text, title) in [
        ("", tr!("activity-reading").to_owned()),
        (
            "answer",
            [
                tr!("summary-files", count = 1),
                tr!("summary-commands", count = 1),
                tr!("summary-searches", count = 1),
            ]
            .join(" · "),
        ),
    ] {
        let m = app.desktop.model.as_mut().unwrap();
        let items = &mut m.timelines.get_mut("demo").unwrap().items;
        let (reply, steps) = items.split_last_mut().unwrap();
        if !text.is_empty() {
            steps.last_mut().unwrap().state = helmr_protocol::State::Done;
        }
        reply.text = text.to_owned();
        reply.updated_seq += 1;
        for _ in 0..3 {
            ctx.frame(&mut surface, &mut app);
        }
        let tree = ctx.accessibility();
        let expected = format!("{} · {title}", tr!("expand"));
        let mut labels = tree.nodes.iter().filter_map(|(_, node)| node.label());
        assert!(labels.clone().any(|l| l == expected), "{expected}");
        assert!(!labels.any(|l| l.contains("search detail") || l.contains("read detail")));
    }
}

#[test]
fn final_reply_shows_elapsed_time_for_failed_steps_on_both_sides_of_a_steer() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"items": [
                {"kind":"tool_call", "text":"earlier", "state":"failed", "turn":"previous", "elapsed":2},
                {"kind":"user", "text":"check"},
                {"kind":"tool_call", "text":"first", "state":"failed", "elapsed":3},
                {"kind":"user", "text":"also check tests", "meta":{"steer":true}},
                {"kind":"tool_call", "id":"cmd", "text":"second", "elapsed":8},
                {"kind":"tool_result", "meta":{"call_id":"cmd"}, "state":"failed"},
                {"kind":"assistant", "text":"finished"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 900., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    let tree = ctx.accessibility();
    let labels = tree.nodes.iter().filter_map(|(_, node)| node.label());
    for seconds in [3, 8] {
        let elapsed = tr!("elapsed-seconds", seconds = seconds);
        let title = tr!("worked-elapsed", elapsed = elapsed);
        let label = format!("{} · {title}", tr!("expand"));
        assert!(labels.clone().any(|l| l == label), "{label}");
    }
    let failure = tr!("steps-with-failures", count = 1, failures = 1);
    let label = format!("{} · {failure}", tr!("collapse"));
    assert!(labels.clone().any(|l| l == label), "{label}");
}

#[test]
fn mods_waits_for_a_reply_in_the_current_chat() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"items": [
                {"kind":"user", "text":"first"},
                {"kind":"assistant", "text":"working", "meta":{"phase":"commentary"}},
                {"kind":"assistant", "text":"reply"},
                {"kind":"user", "text":"next", "turn":"next"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for remaining in (0..=4).rev() {
        for _ in 0..3 {
            ctx.frame(&mut surface, &mut app);
        }
        let visible = ctx
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some(tr!("mods-tooltip")));
        assert_eq!(visible, remaining >= 3, "{remaining} items");
        let m = app.desktop.model.as_mut().unwrap();
        m.timelines.get_mut("demo").unwrap().items.pop();
    }
}

#[test]
fn switch_notices_start_after_the_first_reply() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"items": [
                {"kind":"user", "text":"first"},
                {"kind":"assistant", "text":"working", "meta":{"phase":"commentary"}},
                {"kind":"assistant", "text":"reply"},
                {"kind":"user", "text":"second", "turn":"next"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    let before = |model: &str, effort: &str| models::Selection {
        model: model.into(),
        effort: Some(effort.into()),
    };
    let later = m.timelines.get_mut("demo").unwrap().items.split_off(2);
    m.selection_changed(before("draft-model", "medium"));
    assert!(m.pending_changes.is_empty());

    m.timelines.get_mut("demo").unwrap().items.extend(later);
    m.selection_changed(before("previous-model", "low"));
    let change = m.pending_changes.remove("demo").unwrap();
    let initial = models::SelectionChange {
        from: before("draft-model", "medium"),
        to: m.selection(),
    };
    m.prefs.model_changes.insert(
        "demo".into(),
        [("1".into(), initial), ("4".into(), change)].into(),
    );
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 720., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    let tree = ctx.accessibility();
    let shown = |marker: &str| {
        tree.nodes
            .iter()
            .filter_map(|(_, node)| node.label().or_else(|| node.value()))
            .any(|label| label.contains(marker))
    };
    assert!(!shown("draft-model") && !shown("Medium"));
    assert!(shown("previous-model") && shown("Low"));
}

#[test]
fn retry_requires_the_failed_turn_and_current_history() {
    let mut app = desktop(
        &json!({"bot": "failed", "items": [{"kind": "assistant", "text": "搜索"}]}),
        false,
    );
    let m = app.model.as_mut().unwrap();
    let task = &m.summaries["job"];
    let view = m.timelines.get_mut("job").unwrap();
    assert_eq!(state::failed_request(task, view).unwrap().id, "request");
    view.seq -= 1;
    assert!(state::failed_request(task, view).is_none());
    view.seq = task.seq;
    view.interrupted = true;
    assert!(state::failed_request(task, view).is_none());
    view.interrupted = false;
    view.items[0].turn_id = Some("previous".into());
    assert!(state::failed_request(task, view).is_none());
}

#[test]
fn quote_and_cancel_delegation_preserves_draft() {
    let mut app = Preview {
        desktop: desktop(
            &json!({
                "bot": "active",
                "items": [{"kind":"assistant", "text":"检查 **240 ms** 的搜索防抖"}]
            }),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    let frame = |ctx: &mut cpui::Context, app: &mut Preview, surface: &mut cpui::Offscreen| {
        assert!(ctx.frame(surface, app).clipboard.is_none());
    };
    for _ in 0..4 {
        frame(&mut ctx, &mut app, &mut surface);
    }
    let bounds = |ctx: &cpui::Context, label: &str| {
        let tree = ctx.accessibility();
        tree.nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some(label) || node.value() == Some(label))
                    .then(|| node.bounds())
                    .flatten()
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let gesture = |ctx: &mut cpui::Context,
                   app: &mut Preview,
                   surface: &mut cpui::Offscreen,
                   label: &str,
                   drag: bool| {
        let b = bounds(ctx, label);
        let y = ((b.y0 + b.y1) / 2.) as f32;
        let x = if drag { b.x0 + 1. } else { (b.x0 + b.x1) / 2. };
        ctx.input.pointer = Some((x as f32, y));
        frame(ctx, app, surface);
        (ctx.input.pressed, ctx.input.down) = (true, true);
        frame(ctx, app, surface);
        if drag {
            ctx.input.pointer = Some((b.x1 as f32 - 1., y));
            frame(ctx, app, surface);
        }
        (ctx.input.released, ctx.input.down) = (true, false);
        for _ in 0..4 {
            frame(ctx, app, surface);
        }
    };
    let body = "检查 240 ms 的搜索防抖";
    gesture(&mut ctx, &mut app, &mut surface, body, true);
    gesture(
        &mut ctx,
        &mut app,
        &mut surface,
        tr!("quote-selection"),
        false,
    );
    ctx.input.text.push_str("检查一下 @代码");
    for _ in 0..3 {
        frame(&mut ctx, &mut app, &mut surface);
    }
    ctx.input
        .push_shortcut(cpui::Shortcut::new(cpui::Key::Enter));
    for _ in 0..3 {
        frame(&mut ctx, &mut app, &mut surface);
    }
    let m = app.desktop.model.as_ref().unwrap();
    assert_eq!(m.delegates["demo"].bot.name, "代码审查");
    let cancel = bounds(&ctx, tr!("cancel"));
    let send = bounds(&ctx, tr!("dispatch"));
    assert_eq!(
        (cancel.width(), cancel.height()),
        (send.width(), send.height())
    );
    gesture(&mut ctx, &mut app, &mut surface, tr!("cancel"), false);
    let m = app.desktop.model.as_ref().unwrap();
    assert!(m.delegate_target().is_none());
    assert_eq!(m.quotes["demo"].1, body);
    assert_eq!(m.drafts["demo"], "检查一下");
    ctx.input
        .push_shortcut(cpui::Shortcut::new(cpui::Key::Enter));
    frame(&mut ctx, &mut app, &mut surface);
    let m = app.desktop.model.as_ref().unwrap();
    let helmr_protocol::Command::Send { text: sent, .. } = m.client.message.take().unwrap() else {
        unreachable!()
    };
    assert_eq!(sent, format!("检查一下\n\n> {body}"));
    // The scene client rejects sends, so the draft is still recoverable.
    assert_eq!(m.quotes["demo"].1, body);

    app.desktop = desktop(
        &json!({"items": [{"kind":"user", "text": format!("{sent}\n> 第二行")}]}),
        false,
    );
    for _ in 0..4 {
        frame(&mut ctx, &mut app, &mut surface);
    }
    assert!(bounds(&ctx, body).y1 <= bounds(&ctx, "检查一下").y0);
    gesture(&mut ctx, &mut app, &mut surface, tr!("expand-quote"), false);
    assert!(bounds(&ctx, &format!("{body}\n第二行")).y1 <= bounds(&ctx, "检查一下").y0);
}

#[test]
fn generated_images_stay_in_steps_and_reply_previews_toggle_independently() {
    let mut app = Preview {
        desktop: desktop(
            &json!({"items":[
                {"kind":"tool_call", "text":"render"},
                {"kind":"attachment", "blocks":[{"type":"image", "path":"exec-temp.png"}]},
                {"kind":"tool_call", "text":"check"},
                {"kind":"assistant", "text":"![A](latency.png)\n\n![B](latency.png)"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let mut theme = theme(false, 0);
    theme.motion = 0.;
    let mut ctx = cpui::Context::new(theme);
    let mut surface = cpui::Offscreen::new(960., 960., 1.).unwrap();
    for (expected, click) in [
        ([false, false], 0),
        ([true, false], 1),
        ([true, true], 0),
        ([false, true], 1),
    ] {
        let start = std::time::Instant::now();
        loop {
            for _ in 0..5 {
                ctx.frame(&mut surface, &mut app);
            }
            if !ctx
                .accessibility()
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some(tr!("reading-image")))
            {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
        }
        let tree = ctx.accessibility();
        let mut buttons = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let open = match node.label()? {
                    s if s == tr!("preview-image") => false,
                    s if s == tr!("collapse-image") => true,
                    _ => return None,
                };
                Some((open, node.bounds()?))
            })
            .collect::<Vec<_>>();
        buttons.sort_by(|a, b| a.1.y0.total_cmp(&b.1.y0));
        assert_eq!(buttons.iter().map(|b| b.0).collect::<Vec<_>>(), expected);
        assert_eq!(
            ["A", "B"].map(|name| tree.nodes.iter().any(|(_, node)| {
                node.role() == cpui::accesskit::Role::Image && node.label() == Some(name)
            })),
            expected
        );
        let b = buttons[click].1;
        ctx.input.pointer = Some((((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32));
        ctx.frame(&mut surface, &mut app);
        (ctx.input.pressed, ctx.input.down) = (true, true);
        ctx.frame(&mut surface, &mut app);
        (ctx.input.released, ctx.input.down) = (true, false);
        ctx.frame(&mut surface, &mut app);
        ctx.input.pointer = None;
    }
}

#[test]
fn clicking_a_quote_reveals_the_original_paragraph_across_repeated_messages() {
    let original = format!(
        "{}原文中的 **这一句**\n\n{}",
        "开头\n\n".repeat(24),
        "后文\n\n".repeat(24)
    );
    let mut app = Preview {
        desktop: desktop(
            &json!({"items":[
                {"kind":"assistant","text":original},
                {"kind":"assistant","text":"另一条消息也有这一句"}
            ]}),
            false,
        ),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    let source = state::QuoteSource {
        item: "1".into(),
        position: Some((24, "原文中的 ".len())),
    };
    m.quotes.insert("demo".into(), (source, "这一句".into()));
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for sent in [false, true] {
        if sent {
            let m = app.desktop.model.as_mut().unwrap();
            m.client.accept_sends = true;
            m.send(state::SendMode::Start);
            let cmd = m.client.message.take().unwrap();
            let mut reply = m.timelines["demo"].items[1].clone();
            reply.kind = helmr_protocol::Kind::User;
            reply.id = "3".into();
            reply.text = "> 这一句".into();
            m.timelines.get_mut("demo").unwrap().items.push(reply);
            m.client
                .replies
                .send(client::Update::Reply(
                    Box::new(cmd),
                    helmr_protocol::Response {
                        id: Value::Null,
                        ok: true,
                        result: Some(json!({"item_id":"3"})),
                        error: None,
                    },
                ))
                .unwrap();
            ctx = cpui::Context::new(theme(false, 0));
        }
        for _ in 0..5 {
            ctx.frame(&mut surface, &mut app);
        }
        let bounds = |ctx: &cpui::Context, text: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.value().or_else(|| node.label()) == Some(text))
                        .then(|| node.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("missing {text}"))
        };
        let b = bounds(&ctx, "这一句");
        ctx.input.pointer = Some((((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32));
        ctx.frame(&mut surface, &mut app);
        (ctx.input.pressed, ctx.input.down) = (true, true);
        ctx.frame(&mut surface, &mut app);
        (ctx.input.released, ctx.input.down) = (true, false);
        for _ in 0..6 {
            ctx.frame(&mut surface, &mut app);
        }
        let b = bounds(&ctx, "原文中的 这一句");
        assert!(b.y0 > 40. && b.y1 < 450., "{sent}: {b:?}");
        assert_eq!(
            app.desktop
                .model
                .as_ref()
                .unwrap()
                .quotes
                .contains_key("demo"),
            !sent
        );
    }
}

#[test]
fn inline_answers_steer_without_consuming_the_composer() {
    use helmr_protocol::{Command, Kind, Response};

    let mut app = Preview {
        desktop: desktop(
            &json!({
                "status":"working", "draft":"草稿", "items":[
                    {"kind":"assistant","meta":{"delivery":"async","questions":[
                        {"id":"0","question":"第一题\n补充说明","prefill":"回答一"},
                        {"id":"1","question":"第二题","prefill":"回答二"}
                    ]}}
                ]
            }),
            false,
        ),
        preferences: false,
    };
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(960., 720., 1.).unwrap();
    for _ in 0..4 {
        ctx.frame(&mut surface, &mut app);
    }
    let m = app.desktop.model.as_mut().unwrap();
    let question = m.timelines["demo"].items[0].clone();
    m.quotes
        .insert("demo".into(), ("other".into(), "引用".into()));
    m.files.insert("demo".into(), vec!["草稿附件".into()]);
    m.answer(&question, "");
    assert!(m.answers.has_drafts());
    assert!(!m.pending.contains("demo"));

    m.client.accept_sends = true;
    m.answer(&question, "");
    let cmd = m.client.message.take().unwrap();
    let Command::Send {
        session,
        mode,
        turn_id,
        text,
        attachments,
        ..
    } = &cmd
    else {
        unreachable!()
    };
    assert_eq!(session, "demo");
    assert_eq!(mode, "steer");
    assert_eq!(turn_id.as_deref(), Some("T"));
    assert!(attachments.is_empty());
    assert_eq!(text, "> 第一题\n> 补充说明\n\n回答一\n\n> 第二题\n\n回答二");
    m.answer(&question, "");
    assert!(m.client.message.take().is_none());
    let mut reply = question;
    reply.id = "reply".into();
    reply.kind = Kind::User;
    reply.meta = json!({"steer":true});
    reply.text.clone_from(text);
    m.timelines.get_mut("demo").unwrap().items.push(reply);
    m.client
        .replies
        .send(client::Update::Reply(
            Box::new(cmd),
            Response {
                id: Value::Null,
                ok: true,
                result: Some(json!({"steering":true,"item_id":"reply"})),
                error: None,
            },
        ))
        .unwrap();
    m.poll();
    assert!(!m.answers.has_drafts());
    assert!(!m.pending.contains("demo"));
    assert_eq!(m.drafts["demo"], "草稿");
    assert_eq!(m.quotes["demo"].1, "引用");
    assert_eq!(m.files["demo"], ["草稿附件"]);

    for _ in 0..4 {
        ctx.frame(&mut surface, &mut app);
    }
    let tree = ctx.accessibility();
    let labels = tree
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().or_else(|| n.value()));
    for text in [tr!("answered"), "第一题", "回答一", "第二题", "回答二"] {
        assert!(labels.clone().any(|label| label == text), "{text}");
    }
}

#[test]
#[ignore = "use pnpm scenes to prepare the gallery and isolated settings"]
fn render() {
    let home = PathBuf::from(env::var_os("HELMR_HOME").unwrap());
    let output = home.join("views");
    let scenes: Vec<Value> =
        serde_json::from_slice(&fs::read(home.join("fixtures.json")).unwrap()).unwrap();
    fs::create_dir_all(&output).unwrap();
    for s in &scenes {
        let id = s["key"].as_str().unwrap();
        assert!(id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
        for dark in [true, false] {
            let side = if dark { "dark" } else { "light" };
            let mut app = Preview {
                desktop: desktop(s, dark),
                preferences: s["preferences"] == true,
            };
            let mut theme = theme(dark, 0);
            theme.motion = 0.;
            let mut ctx = cpui::Context::new(theme);
            ctx.set_system_dark(dark);
            ctx.set_locale(
                app.desktop
                    .model
                    .as_ref()
                    .unwrap()
                    .prefs
                    .settings
                    .language
                    .locale(),
            );
            let mut surface = cpui::Offscreen::with_fonts(
                s["w"].as_u64().unwrap_or(1240) as f32,
                s["h"].as_u64().unwrap_or(800) as f32,
                2.,
                &crate::design::fonts("", ""),
            )
            .unwrap();
            let draw =
                |ctx: &mut cpui::Context, surface: &mut cpui::Offscreen, app: &mut Preview| {
                    for _ in 0..5 {
                        ctx.frame(surface, app);
                    }
                    // Charts, formulas, images and the font picker load asynchronously.
                    let start = std::time::Instant::now();
                    while ctx.accessibility().nodes.iter().any(|(_, node)| {
                        matches!(
                            node.label(),
                            Some("正在绘制图表" | "正在排版公式" | "正在读取图片" | "正在加载图片")
                        ) || (app.preferences && node.label() == Some(tr!("loading")))
                    }) {
                        assert!(
                            start.elapsed() < Duration::from_secs(12),
                            "{id}: content still loading"
                        );
                        std::thread::sleep(Duration::from_millis(25));
                        for _ in 0..3 {
                            ctx.frame(surface, app);
                        }
                    }
                };
            draw(&mut ctx, &mut surface, &mut app);
            for action in s["press"].as_array().into_iter().flatten() {
                let label = action.as_str().unwrap();
                let key = label.trim_start_matches('~');
                let tree = ctx.accessibility();
                let b = tree
                    .nodes
                    .iter()
                    .filter(|(_, node)| node.label().or_else(|| node.value()) == Some(key))
                    // A settings row and its control can share the same label.
                    .filter_map(|(_, node)| node.bounds().map(|bounds| (node, bounds)))
                    .min_by_key(|(node, _)| {
                        (
                            !node.supports_action(cpui::accesskit::Action::Click),
                            node.role() != cpui::accesskit::Role::Image,
                        )
                    })
                    .map(|(_, bounds)| bounds)
                    .unwrap_or_else(|| panic!("{id}: missing control {key}"));
                ctx.input.pointer =
                    Some((((b.x0 + b.x1) * 0.5) as f32, ((b.y0 + b.y1) * 0.5) as f32));
                if !label.starts_with('~') {
                    ctx.frame(&mut surface, &mut app);
                    (ctx.input.pressed, ctx.input.down) = (true, true);
                    ctx.frame(&mut surface, &mut app);
                    (ctx.input.released, ctx.input.down) = (true, false);
                    ctx.frame(&mut surface, &mut app);
                    ctx.input.pointer = None;
                }
                draw(&mut ctx, &mut surface, &mut app);
            }
            if let Some(menu) = s["menu"].as_str() {
                let headers = if s["classic"] == true { 2 } else { 1 };
                let project_y =
                    d::TITLE_BAR + headers * d::SIDEBAR_HEADER + d::SMALL_CONTROL + d::ROW / 2;
                ctx.input.pointer = Some(match menu {
                    "agent" => (110., (project_y + 2 * d::ROW) as f32),
                    "project" => (110., project_y as f32),
                    _ => panic!("{id}: unknown menu {menu}"),
                });
                ctx.frame(&mut surface, &mut app);
                ctx.input.secondary = true;
                draw(&mut ctx, &mut surface, &mut app);
            }
            let shot = surface.snapshot();
            let mut rgb = Vec::with_capacity(shot.pixels.len() * 3);
            for pixel in &shot.pixels {
                rgb.extend_from_slice(&pixel.to_be_bytes()[1..]);
            }
            let file = fs::File::create(output.join(format!("{id}-{side}.webp"))).unwrap();
            image_webp::WebPEncoder::new(file)
                .encode(&rgb, shot.width, shot.height, image_webp::ColorType::Rgb8)
                .unwrap();
        }
        println!("Rendered {id}");
    }
}

#[test]
fn restored_chat_reconciles_cached_selection_and_follows_the_latest_status() {
    use helmr_protocol::{Command, Response, Session};
    use workspace::View;

    let mut app = Preview {
        desktop: desktop(&json!({}), false),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    let chat = Summary {
        chat: true,
        cwd: "/tmp/Helmr/2026-12-29".into(),
        ..m.summaries["demo"].clone()
    };
    // A previous desktop cached the selected chat under Spaces.
    m.prefs.folder.clone_from(&chat.cwd);
    m.client
        .replies
        .send(client::Update::Event(
            "session.changed".into(),
            json!({"summary":chat}),
        ))
        .unwrap();
    m.poll();
    assert_eq!(m.prefs.settings.view, View::Chats);
    assert_eq!(m.prefs.workspace.last[""], chat.id);
    assert!(m.prefs.includes_tab(&chat));
    assert!(m.prefs.workspace.get(&chat.cwd).is_none());

    m.bots_enabled = true;
    m.prefs.settings.show_bots = true;
    m.bots.push(bot::Preset {
        id: "review".into(),
        name: "Reviewer".into(),
        provider: "codex".into(),
        group: "team".into(),
        ..Default::default()
    });
    m.prefs.workspace.collapsed_bot_groups.insert("team".into());
    let task = m.summaries.get_mut("other0").unwrap();
    task.bot_id = Some("review".into());
    let task = task.clone();
    let mut timeline = state::Timeline::default();
    timeline.seq = task.seq;
    m.timelines.insert(task.id.clone(), timeline);
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for (target, expected) in [(task, View::Bots), (chat, View::Chats)] {
        let m = app.desktop.model.as_mut().unwrap();
        app.desktop.nav.select_view(m, View::Agents);
        let op_id = "open".to_string();
        m.native.opening = Some(op_id.clone());
        let cmd = Command::OpenThread {
            op_id,
            handle: "saved".into(),
            model: None,
            model_source: None,
            permission_mode: None,
        };
        // A stale failure must not trigger another resume after the session is idle.
        let opening = Session {
            summary: Summary {
                seq: 1,
                status: Status::Failed,
                ..target.clone()
            },
            created_at: 0,
            capabilities: m.capabilities["codex"].clone(),
        };
        m.client
            .replies
            .send(client::Update::Reply(
                Box::new(cmd),
                Response {
                    id: Value::Null,
                    ok: true,
                    result: Some(json!(opening)),
                    error: None,
                },
            ))
            .unwrap();
        m.poll();
        assert!(m.error.is_empty(), "{}", m.error);
        ctx.frame(&mut surface, &mut app);
        let m = app.desktop.model.as_ref().unwrap();
        assert_eq!(m.prefs.selected, target.id);
        assert_eq!(m.prefs.settings.view, expected);
        assert!(!m.prefs.workspace.collapsed_bot_groups.contains("team"));
        assert_eq!(m.summaries[&target.id].status, Status::Idle);
        assert!(m.timelines[&target.id].synced);
    }
}

#[test]
fn chats_keep_drafts_across_views_and_group_different_days() {
    use workspace::View;
    let mut app = Preview {
        desktop: desktop(&json!({}), false),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    m.select("demo".into());
    let project = m.prefs.folder.clone();
    for view in [View::Chats, View::Agents, View::Spaces, View::Chats] {
        app.desktop.nav.select_view(m, view);
        assert_eq!(m.prefs.settings.view, view);
        assert_eq!(m.prefs.selected, "demo");
        assert_eq!(m.prefs.folder, project);
        assert!(!m.prefs.in_chat);
    }
    m.new_sidebar_chat();
    assert!(m.prefs.in_chat && m.prefs.folder.is_empty());
    let draft = m.compose_key().to_string();
    assert!(!draft.is_empty());
    m.drafts.insert(draft.clone(), "hello".into());
    for view in [View::Spaces, View::Bots, View::Agents, View::Chats] {
        app.desktop.nav.select_view(m, view);
        assert_eq!(m.compose_key(), draft);
    }
    for day in ["2026-12-29", "2026-12-30"] {
        m.summaries.insert(
            day.into(),
            Summary {
                chat: true,
                id: day.into(),
                cwd: format!("/tmp/Helmr/{day}"),
                ..m.summaries["demo"].clone()
            },
        );
    }
    m.select("2026-12-29".into());
    assert!(m.prefs.includes_tab(&m.summaries["2026-12-30"]));
    assert!(!m.prefs.includes_tab(&m.summaries["demo"]));
    app.desktop.nav.select_view(m, View::Spaces);
    assert_eq!(m.prefs.selected, "2026-12-29");
    assert_eq!(m.prefs.folder, "/tmp/Helmr/2026-12-29");
    m.new_sidebar_chat();
    assert!(!m.prefs.in_chat);
    assert_eq!(m.prefs.folder, project);
    assert!(m.current_draft().is_some());
    app.desktop.nav.select_view(m, View::Chats);
    m.new_sidebar_chat();
    assert!(m.prefs.folder.is_empty());
    assert_ne!(m.compose_key(), draft);
    assert_eq!(m.drafts[&draft], "hello");
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut surface, &mut app);
    }
    assert_eq!(
        app.desktop.model.as_ref().unwrap().prefs.settings.view,
        View::Chats
    );
}

#[test]
fn agent_view_survives_opening_and_closing_tabs() {
    use workspace::View;
    let mut app = Preview {
        desktop: desktop(&json!({"bot":"draft"}), false),
        preferences: false,
    };
    let m = app.desktop.model.as_mut().unwrap();
    m.draft_tabs.clear();
    m.summaries.get_mut("other0").unwrap().bot_id = Some("review".into());
    app.desktop.nav.select_view(m, View::Agents);
    m.select("other1".into());
    let mut ctx = cpui::Context::new(theme(false, 0));
    let mut surface = cpui::Offscreen::new(900., 640., 1.).unwrap();
    ctx.frame(&mut surface, &mut app);

    ctx.input.push_shortcut(cpui::Shortcut::command('n'));
    ctx.frame(&mut surface, &mut app);
    let m = app.desktop.model.as_mut().unwrap();
    assert_eq!(m.prefs.settings.view, View::Agents);
    assert!(m.current_draft().is_some());
    m.discard_draft();
    ctx.frame(&mut surface, &mut app);

    // Return to the older tab even though another session was updated more recently.
    let m = app.desktop.model.as_ref().unwrap();
    assert_eq!(m.prefs.selected, "other1");
    assert_eq!(m.prefs.settings.view, View::Agents);
    for next in ["other0", "demo", ""] {
        let m = app.desktop.model.as_ref().unwrap();
        let mut closed = m.summaries[&m.prefs.selected].clone();
        closed.status = Status::Closed;
        closed.seq += 1;
        m.client
            .replies
            .send(client::Update::Event(
                "session.changed".into(),
                json!({"summary":closed}),
            ))
            .unwrap();
        ctx.frame(&mut surface, &mut app);
        let m = app.desktop.model.as_ref().unwrap();
        assert_eq!(m.prefs.selected, next);
        assert_eq!(m.prefs.settings.view, View::Agents);
    }
}
