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
        pub inbox: std::sync::mpsc::Receiver<Update>,
    }
    impl Client {
        pub fn start(_: String, _: impl Fn()) -> Self {
            Self {
                inbox: std::sync::mpsc::channel().1,
            }
        }
        pub fn install_and_connect(_: InstallRequest, _: impl Fn()) -> Self {
            unreachable!()
        }
        pub fn server_version(&self) -> Option<String> {
            None
        }
        pub fn send(&self, _: Command) -> bool {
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
        "grok" => "Grok Build",
        _ => "GPT-5.4",
    };
    let permission = match agent {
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
    if s["editor"] == "custom" {
        prefs.settings.editor.kind = crate::editor::Kind::Custom;
        prefs.settings.editor.program = "/usr/local/bin/editor".into();
        prefs.settings.editor.format = match s["arg"].as_str() {
            Some("file") => crate::editor::Format::File,
            Some("goto") => crate::editor::Format::Goto,
            Some("plus") => crate::editor::Format::PlusLine,
            _ => crate::editor::Format::Position,
        };
    }
    if s["editor"] == "code" {
        prefs.settings.editor.kind = crate::editor::Kind::Code;
    }
    if s["editor"] == "cursor" {
        prefs.settings.editor.kind = crate::editor::Kind::Cursor;
    }
    prefs.settings.body_size = s["size"].as_i64().unwrap_or(14) as i32;
    prefs.settings.steer_followups = s["steer"] == true;
    let mut m = Model::new(client::Client::start("".into(), || {}), prefs);
    m.online = true;
    m.providers = vec!["codex".into(), "pi".into(), "grok".into()];
    if s["preferences"] == true {
        m.providers.pop();
        m.agents.supported = Some(true);
        m.agent_reply(
            helmr_protocol::Command::InspectProviders {},
            json!({
                "codex": {"version": "0.128.0", "path": "/opt/homebrew/bin/codex"},
                "pi": {"version": "0.75.0", "path": "/Users/demo/.local/bin/pi"}
            }),
            None,
        );
    }
    let source = ModelSource {
        model_provider: "openai".into(),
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
                provider_name: "OpenAI".into(),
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
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut base = Summary {
        id: "demo".into(),
        provider: agent.into(),
        cwd: cwd.into(),
        model: Some(model.into()),
        model_source: Some(source),
        title: Some(s["title"].as_str().unwrap_or("优化搜索响应").into()),
        status,
        updated_at: now,
        seq: 1000,
        bot_id: None,
        bot_name: None,
        bot_home: false,
        settings: Default::default(),
        active_turn_id: matches!(status, Status::Working | Status::Blocked)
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
            let reply = m.timelines["demo"].items.last().unwrap();
            m.delegates.insert(
                "demo".into(),
                state::Delegation {
                    bot,
                    quote: Some((reply.id.clone(), reply.text.clone())),
                },
            );
        } else if matches!(stage, "approval" | "result") {
            let waiting = stage == "approval";
            let mut task = base.clone();
            task.id = "job".into();
            task.title = Some("检查搜索边界条件".into());
            task.bot_id = Some(bot.id);
            task.bot_name = Some(bot.name);
            let mut timeline = state::Timeline::default();
            timeline.seq = task.seq;
            timeline.synced = true;
            let mut item = m.timelines["demo"].items.last().unwrap().clone();
            item.session.clone_from(&task.id);
            item.id = "result".into();
            item.text =
                "清空时计时器会取消。建议补一条用例，验证清空后迟到的旧结果不会覆盖空列表。".into();
            if waiting {
                task.status = Status::Blocked;
                task.pending_count = 1;
                task.active_turn_id = item.turn_id.clone();
                task.last_completed_seq = None;
                item.kind = helmr_protocol::Kind::Approval;
                item.state = helmr_protocol::State::Pending;
                item.meta = json!({"detail":{"command":"cargo test search","cwd":cwd}});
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
            let mut surface = cpui::Offscreen::new(
                s["w"].as_u64().unwrap_or(1240) as f32,
                s["h"].as_u64().unwrap_or(800) as f32,
                2.,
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
                    .filter(|(_, node)| node.label() == Some(key))
                    .find_map(|(_, node)| node.bounds())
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
                ctx.input.pointer = Some(match menu {
                    "agent" => (110., 209.),
                    "project" => (110., 143.),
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
