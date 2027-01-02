use super::*;
use cpui::{Align, Place, Shortcut, Side};
use helmr_protocol::{Command, CompletionSource, Completions};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{Atom, AtomKind, CaseMatching, Normalization},
};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

// Kept on Model so a reply from one host cannot populate another host's menu.
#[derive(Default)]
pub(crate) struct Cache {
    pub enabled: bool,
    pub codex_commands: bool,
    pub native_history: bool,
    files: Option<Request>,
    search: Option<Request>,
    commands: Option<Request>,
}

struct Request {
    cwd: String,
    source: CompletionSource,
    at: Instant,
    result: Option<Result<Completions, String>>,
}

impl Cache {
    pub(crate) fn invalidate_commands(&mut self) {
        self.commands = None;
    }

    fn slot(&mut self, source: &CompletionSource) -> &mut Option<Request> {
        match source {
            CompletionSource::Files { query, .. } if query.is_empty() => &mut self.files,
            CompletionSource::Files { .. } => &mut self.search,
            CompletionSource::Agent { .. } => &mut self.commands,
        }
    }

    pub fn receive(
        &mut self,
        cwd: &str,
        source: &CompletionSource,
        data: serde_json::Value,
        error: Option<helmr_protocol::Error>,
    ) {
        if let Some(req) = self.slot(source)
            && req.cwd == cwd
            && &req.source == source
        {
            req.result = Some(match error {
                Some(e) => Err(e.message),
                None => serde_json::from_value(data)
                    .map_err(|_| tr!("read-suggestions-failed").to_owned()),
            });
        }
    }
}

#[derive(Debug, PartialEq)]
struct Token {
    range: Range<usize>,
    files: bool,
    query: String,
}

fn token(text: &str, caret: usize) -> Option<Token> {
    let typed = text.get(..caret)?;
    let line = typed.rfind('\n').map_or(0, |i| i + 1);
    let (start, files) =
        if typed[line..].starts_with('/') && !typed[line..].contains(char::is_whitespace) {
            if !typed[line..].is_ascii() || typed[line + 1..].contains('/') {
                return None;
            }
            (line, false)
        } else {
            let start = typed.rfind('@')?;
            if typed[..start].ends_with(|c: char| c.is_ascii_alphanumeric() || "._+-/@".contains(c))
                || typed[start..].contains(char::is_whitespace)
            {
                return None;
            }
            (start, true)
        };
    let query = &typed[start + 1..];
    if query.starts_with('"') || query.len() > 4096 {
        return None;
    }
    Some(Token {
        range: start..caret,
        files,
        query: query.to_owned(),
    })
}

pub(super) fn agent_source(m: &Model) -> Option<CompletionSource> {
    if let Some(target) = m.delegate_target() {
        return Some(CompletionSource::Agent {
            provider: target.bot.provider.clone(),
            profile: target
                .bot
                .model_source
                .as_ref()
                .and_then(|s| s.profile.clone()),
            session: None,
            extended: true,
        });
    }
    let session = m.summaries.get(&m.prefs.selected);
    let choice = m.choice();
    let provider = session
        .map(|s| &s.provider)
        .or_else(|| choice.map(|c| &c.provider))?;
    let model = m
        .options
        .get(m.compose_key())
        .map(|o| &o.source)
        .or_else(|| session.and_then(|s| s.model_source.as_ref()))
        .or_else(|| {
            choice
                .and_then(|c| m.draft_model(c).ok().flatten())
                .map(|m| &m.source)
        });
    Some(CompletionSource::Agent {
        provider: provider.clone(),
        profile: model.and_then(|s| s.profile.clone()),
        session: session.map(|s| s.id.clone()),
        extended: true,
    })
}

#[derive(Default)]
pub(crate) struct SkillAliases {
    entries: HashMap<usize, (String, String, String)>,
}

impl SkillAliases {
    pub(super) fn retain_matches(&mut self, text: &str) {
        let lines: Vec<_> = text.split('\n').collect();
        self.entries.retain(|i, (_, alias, _)| {
            lines
                .get(*i)
                .is_some_and(|line| line.split(char::is_whitespace).next() == Some(alias.as_str()))
        });
    }

    // Only expand explicitly chosen skills. Pasted commands and code stay literal.
    pub fn expand(&self, text: &str, provider: &str) -> String {
        let mut result = String::with_capacity(text.len());
        for (i, line) in text.split_inclusive('\n').enumerate() {
            if let Some((agent, alias, native)) = self.entries.get(&i)
                && agent == provider
                && let Some(rest) = line.strip_prefix(alias)
                && (rest.is_empty() || rest.starts_with(char::is_whitespace))
            {
                result.push_str(native);
                result.push_str(rest);
            } else {
                result.push_str(line);
            }
        }
        result
    }
}

impl Model {
    fn fetch_candidates(&mut self, source: CompletionSource, refresh: bool) {
        let cwd = self.completion_folder().to_owned();
        let slot = self.completions.slot(&source);
        if let Some(prev) = slot
            && prev.cwd == cwd
            && prev.source == source
            && (!refresh
                || prev.result.is_none()
                || (prev.result.as_ref().is_some_and(Result::is_ok)
                    && prev.at.elapsed() < Duration::from_secs(15)))
        {
            return;
        }
        let sent = self.submit(Command::Complete {
            cwd: cwd.clone(),
            source: source.clone(),
        });
        let request = Request {
            cwd,
            source: source.clone(),
            at: Instant::now(),
            result: (!sent).then(|| Err(tr!("load-suggestions-failed").into())),
        };
        if matches!(&source, CompletionSource::Files { query, .. } if query.is_empty()) {
            self.completions.search = None;
        }
        *self.completions.slot(&source) = Some(request);
    }

    fn completion_folder(&self) -> &str {
        self.delegate_target()
            .map_or(&self.prefs.folder, |target| target.cwd(&self.prefs.folder))
    }

    // Keep the initial list visible while a large project is searched on its host.
    fn candidates(
        &mut self,
        ui: &mut Ui,
        token: &Token,
        opened: bool,
        elapsed: Duration,
    ) -> Result<(&Request, bool), &str> {
        if self.prefs.folder.is_empty() {
            if self.prefs.in_chat {
                return Err(if token.files {
                    tr!("chat-file-hint")
                } else {
                    ""
                });
            }
            return Err(tr!("select-a-project-first"));
        }
        if !self.completions.enabled {
            return Err(tr!("completions-need-core"));
        }
        if !token.files {
            let source = agent_source(self).ok_or(tr!("select-a-model-first"))?;
            // Read-only Claude sessions disable slash commands, including project skills.
            if matches!(&source, CompletionSource::Agent { provider, .. } if provider == "claude")
                && self.delegate_target().is_none()
                && self
                    .composer_settings(self.composer_model())
                    .is_some_and(|s| s.permission_mode.as_deref() == Some("read-only"))
            {
                return Err("");
            }
            self.fetch_candidates(source, opened);
            return Ok((self.completions.commands.as_ref().unwrap(), false));
        }
        self.fetch_candidates(
            CompletionSource::Files {
                query: String::new(),
                index: true,
            },
            opened,
        );
        let partial = matches!(
            self.completions
                .files
                .as_ref()
                .and_then(|r| r.result.as_ref()),
            Some(Ok(Completions::Files {
                truncated: true,
                ..
            }))
        );
        let search = partial && !token.query.is_empty();
        if search {
            let source = CompletionSource::Files {
                query: token.query.clone(),
                index: true,
            };
            let delay = Duration::from_millis(75).saturating_sub(elapsed);
            if !delay.is_zero() {
                ui.request_repaint_after(delay);
            } else if !self.completions.search.as_ref().is_some_and(|r| {
                r.result.is_none()
                    && r.cwd == self.completion_folder()
                    && r.at.elapsed() < Duration::from_secs(3)
            }) {
                self.fetch_candidates(source.clone(), false);
            } else {
                ui.request_repaint_after(Duration::from_millis(150));
            }
            if let Some(req) = &self.completions.search
                && req.cwd == self.completion_folder()
                && req.source == source
                && req.result.is_some()
            {
                return Ok((req, false));
            }
        }
        Ok((self.completions.files.as_ref().unwrap(), search))
    }
}

#[derive(PartialEq)]
enum Kind {
    Bot(usize),
    File,
    Folder,
    Command,
    Skill,
    Local,
}

struct Row {
    label: String,
    detail: String,
    value: String,
    kind: Kind,
    hits: Vec<u32>,
}

fn command_rows(
    items: &[helmr_protocol::AgentCommand],
    query: &str,
    fast: Option<bool>,
    resume: bool,
    codex: bool,
    existing: bool,
    bots: bool,
) -> Vec<Row> {
    let mut commands = Vec::new();
    let mut add = |name: &str, detail: &str| {
        commands.push(helmr_protocol::AgentCommand {
            invocation: name.into(),
            description: detail.into(),
            skill: false,
        })
    };
    if bots {
        add("/automation", tr!("work-command"));
        add(
            "/bot",
            if existing {
                tr!("delegate-to-bot")
            } else {
                tr!("choose-bot")
            },
        );
    }
    if resume {
        add("/resume", tr!("resume-description"));
    }
    if let Some(on) = fast {
        add(
            "/fast",
            if on {
                tr!("use-standard-speed")
            } else {
                tr!("enable-fast-mode")
            },
        );
    }
    commands.extend(
        items
            .iter()
            .filter(|c| {
                c.invocation.is_ascii()
                    && !matches!(c.invocation.as_str(), "/resume" | "/bot" | "/automation")
                    && (fast.is_none() || c.invocation != "/fast")
                    // Older hosts may advertise Codex actions this client cannot execute.
                    && (!codex || c.skill || c.invocation == "/review"
                        || (existing && c.invocation == "/compact"))
            })
            .cloned(),
    );
    let mut result = rows(&Completions::Commands(commands), query);
    for row in &mut result {
        if row.kind == Kind::Command
            && (matches!(row.value.as_str(), "/resume" | "/bot" | "/automation")
                || (row.value == "/fast" && fast.is_some()))
        {
            row.kind = Kind::Local;
        }
    }
    result
}

fn rows(data: &Completions, query: &str) -> Vec<Row> {
    let files = matches!(data, Completions::Files { .. });
    let query = if files {
        query.trim_start_matches("./")
    } else {
        query
    };
    let skills_only = !files && matches!(query.to_lowercase().as_str(), "skills" | "skill");
    let pattern = Atom::new(
        query,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
        false,
    );
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let mut buf = Vec::new();
    let mut scores = Vec::new();
    fn command_name(c: &helmr_protocol::AgentCommand) -> &str {
        if c.skill {
            c.invocation
                .strip_prefix("/skill:")
                .or_else(|| c.invocation.strip_prefix('$'))
        } else {
            None
        }
        .unwrap_or_else(|| c.invocation.trim_start_matches('/'))
    }
    match data {
        Completions::Files { paths, .. } => {
            for (i, path) in paths.iter().enumerate() {
                if query.is_empty() {
                    scores.push((0, i));
                    if scores.len() == 60 {
                        break;
                    }
                } else if let Some(score) =
                    pattern.score(Utf32Str::new(path, &mut buf), &mut matcher)
                {
                    scores.push((score, i));
                }
            }
        }
        Completions::Commands(commands) => {
            let lower = query.to_lowercase();
            for (i, item) in commands.iter().enumerate() {
                if skills_only && !item.skill {
                    continue;
                }
                let name = command_name(item);
                if query.is_empty() || skills_only {
                    scores.push((0, i));
                } else if let Some(score) =
                    pattern.score(Utf32Str::new(name, &mut buf), &mut matcher)
                {
                    scores.push((
                        if name.eq_ignore_ascii_case(query) {
                            u16::MAX
                        } else {
                            score
                        },
                        i,
                    ));
                } else if item.description.to_lowercase().contains(&lower)
                    || item.invocation.to_lowercase().contains(&lower)
                {
                    scores.push((0, i));
                }
            }
        }
    }
    scores.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scores
        .into_iter()
        .take(60)
        .map(|(_, i)| {
            let mut hits = Vec::new();
            let (label, detail, value, kind) = match data {
                Completions::Files { paths, .. } => {
                    let path = &paths[i];
                    let name_start = path.trim_end_matches('/').rfind('/').map_or(0, |p| p + 1);
                    if !query.is_empty() {
                        pattern.indices(Utf32Str::new(path, &mut buf), &mut matcher, &mut hits);
                    }
                    (
                        path[name_start..].to_owned(),
                        path[..name_start].trim_end_matches('/').to_owned(),
                        path.clone(),
                        if path.ends_with('/') {
                            Kind::Folder
                        } else {
                            Kind::File
                        },
                    )
                }
                Completions::Commands(commands) => {
                    let c = &commands[i];
                    let name = command_name(c);
                    if !query.is_empty() && !skills_only {
                        pattern.indices(Utf32Str::new(name, &mut buf), &mut matcher, &mut hits);
                        for h in &mut hits {
                            *h += 1;
                        }
                    }
                    (
                        format!("/{name}"),
                        c.description.clone(),
                        c.invocation.clone(),
                        if c.skill { Kind::Skill } else { Kind::Command },
                    )
                }
            };
            Row {
                label,
                detail,
                value,
                kind,
                hits,
            }
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Menu {
    pub(super) local: Option<String>,
    pub(super) mention: Option<String>,
    active: Option<Token>,
    dismissed: bool,
    selected: usize,
    rows: Vec<Row>,
    revision: Option<Instant>,
    scroll: bool,
    changed: Option<Instant>,
    panel: Option<cpui::Rect>,
}

impl Menu {
    pub(super) fn is_open(&self) -> bool {
        self.panel.is_some() && !self.dismissed
    }

    pub(super) fn has_candidates(&self) -> bool {
        self.panel.is_some() && !self.rows.is_empty()
    }

    pub(super) fn keys(&mut self, ui: &mut Ui, input: &Response) -> bool {
        if !self.is_open() || !input.focused() {
            return false;
        }
        if ui.key_pressed_on(input, Key::Escape) && ui.take_key(Key::Escape) {
            self.dismissed = true;
            return false;
        }
        if ui.input().shift || ui.input().command || !self.has_candidates() {
            return false;
        }
        let count = self.rows.len();
        for (key, letter, step) in [(Key::Up, 'p', count - 1), (Key::Down, 'n', 1)] {
            if (ui.key_pressed_on(input, key) && ui.take_key(key))
                || ui.shortcut_pressed(Shortcut::new(letter).ctrl())
            {
                self.selected = (self.selected + step) % count;
                self.scroll = true;
            }
        }
        [Key::Enter, Key::Tab]
            .into_iter()
            .any(|key| ui.key_pressed_on(input, key) && ui.take_key(key))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        input: &Response,
        card: &Response,
        accept: bool,
    ) {
        let pointer_inside = self
            .panel
            .zip(ui.input().pointer)
            .is_some_and(|(p, (x, y))| p.contains(x, y));
        let draft = m.drafts.get(m.compose_key()).map_or("", String::as_str);
        let active = ui
            .text_selection(input)
            .filter(|s| s.range().is_empty() && (input.focused() || pointer_inside))
            .and_then(|s| token(draft, s.caret));
        let changed = self.active != active;
        let opened = self.active.as_ref().map(|t| t.files) != active.as_ref().map(|t| t.files);
        if changed {
            self.active = active;
            self.dismissed = false;
            self.changed = Some(Instant::now());
            self.selected = 0;
            self.scroll = true;
            self.revision = None;
            self.rows.clear();
            self.panel = None;
        }
        let Some(active) = &self.active else {
            self.panel = None;
            return;
        };
        if self.dismissed {
            return;
        }
        let next = draft[active.range.end..].chars().next();
        let standalone = active.range.start == 0 && draft[active.range.end..].trim().is_empty();
        let existing = !m.prefs.selected.is_empty();
        let bots = m.bots_enabled && m.prefs.settings.show_bots;
        let delegating = m.delegate_target().is_some();
        let codex = !active.files && !delegating && m.is_codex();
        let resume = !active.files && !delegating && m.can_browse_history();
        let fast = if active.files
            || delegating
            || m.summaries
                .get(&m.prefs.selected)
                .is_some_and(|s| s.status != Status::Idle)
        {
            None
        } else {
            m.fast_mode()
        };
        let elapsed = self.changed.map_or(Duration::ZERO, |t| t.elapsed());
        let mut hint = String::new();
        let mut revision = None;
        let previous = self.revision;
        let selected_bot = self
            .rows
            .get(self.selected)
            .filter(|row| accept && matches!(row.kind, Kind::Bot(_)))
            .map(|row| row.value.clone());
        let mut loading = false;
        match m.candidates(ui, active, opened, elapsed) {
            Err(e) => hint = e.to_owned(),
            Ok((req, searching)) => match &req.result {
                None => loading = true,
                Some(Err(e)) => hint = e.clone(),
                Some(Ok(result)) => {
                    revision = Some(req.at);
                    loading = searching;
                    if self.revision != revision {
                        self.rows = match result {
                            Completions::Commands(commands) => command_rows(
                                commands,
                                &active.query,
                                fast,
                                resume,
                                codex,
                                existing,
                                bots,
                            ),
                            _ => rows(result, &active.query),
                        };
                        self.scroll = true;
                    }
                }
            },
        }
        self.revision = revision;
        if revision.is_none() && (changed || previous.is_some()) {
            self.rows = if active.files {
                Vec::new()
            } else {
                command_rows(&[], &active.query, fast, resume, codex, existing, bots)
            };
        }
        if active.files {
            // The bot list can change independently of the host's cached file results.
            self.rows.retain(|row| !matches!(row.kind, Kind::Bot(_)));
            if bots && !m.pending.contains(&m.prefs.selected) {
                let query = active.query.to_lowercase();
                let matches = m
                    .bots
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| {
                        !b.paused && (query.is_empty() || b.name.to_lowercase().contains(&query))
                    })
                    .take(if query.is_empty() { 3 } else { 60 })
                    .map(|(i, bot)| Row {
                        label: bot.name.clone(),
                        detail: crate::provider_name(&bot.provider).to_owned(),
                        value: bot.id.clone(),
                        kind: Kind::Bot(i),
                        hits: Vec::new(),
                    });
                self.rows.splice(0..0, matches);
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        if self.rows.is_empty() && hint.is_empty() {
            if !loading {
                self.panel = None;
                return;
            }
            hint = if active.files {
                tr!("finding-project-files")
            } else {
                tr!("loading-commands-and-skills")
            }
            .to_owned();
        }
        let (panel, clicked) = popup(
            ui,
            card,
            &self.rows,
            self.selected,
            self.scroll,
            &hint,
            &m.bots,
        );
        self.panel = Some(panel);
        self.scroll = false;
        let keyboard_pick = self.rows.get(self.selected).is_some_and(|row| {
            if matches!(row.kind, Kind::Bot(_)) || selected_bot.is_some() {
                selected_bot.as_ref() == Some(&row.value)
            } else {
                previous == revision
            }
        });
        if let Some(row) = clicked
            .or_else(|| (accept && !changed && keyboard_pick).then_some(self.selected))
            .and_then(|i| self.rows.get(i))
        {
            if matches!(row.kind, Kind::Bot(_)) {
                self.mention = Some(row.value.clone());
                let mut range = active.range.clone();
                let before = &m.drafts[m.compose_key()][..range.start];
                if before.ends_with(' ') && matches!(next, None | Some(' ')) {
                    range.start -= 1;
                } else if (before.is_empty() || before.ends_with('\n')) && next == Some(' ') {
                    range.end += 1;
                }
                ui.replace_text(input, range, "");
                self.dismissed = true;
                return;
            }
            if row.kind == Kind::Local && standalone {
                self.local = Some(row.value.clone());
                self.dismissed = true;
                return;
            }
            let mut insert = if active.files {
                let path = &row.value;
                if path.contains(char::is_whitespace) || path.contains('"') {
                    format!("@{path:?}")
                } else {
                    format!("@{path}")
                }
            } else {
                if row.kind == Kind::Skill
                    && row.label != row.value
                    && let Some(CompletionSource::Agent { provider, .. }) = agent_source(m)
                {
                    let key = m.compose_key().to_owned();
                    let line = m.drafts[&key][..active.range.start].matches('\n').count();
                    let aliases = m.skill_aliases.entry(key).or_default();
                    aliases
                        .entries
                        .insert(line, (provider, row.label.clone(), row.value.clone()));
                }
                if row.kind == Kind::Skill
                    && matches!(
                        row.label.as_str(),
                        "/resume" | "/fast" | "/compact" | "/review" | "/bot" | "/automation"
                    )
                {
                    row.value.clone()
                } else {
                    row.label.clone()
                }
            };
            if !next.is_some_and(char::is_whitespace) {
                insert.push(' ');
            }
            ui.replace_text(input, active.range.clone(), &insert);
            if next == Some(' ') {
                let caret = active.range.start + insert.len() + 1;
                ui.select_text(input, caret..caret);
            }
            ui.focus(input);
            self.dismissed = true;
        }
    }
}

fn popup(
    ui: &mut Ui,
    card: &Response,
    rows: &[Row],
    selected: usize,
    scroll: bool,
    hint: &str,
    bots: &[crate::bot::Preset],
) -> (cpui::Rect, Option<usize>) {
    let t = ui.theme();
    let anchor = card.rect();
    let place = Place::Anchored {
        anchor,
        side: Side::Top,
        align: Align::Start,
    };
    let window = ui.window_size().1;
    let room = anchor.y.max(window - anchor.bottom());
    let capacity = ((room.min(window * 0.42) as i32 - space::XL) / d::ROW).clamp(1, 8);
    let mut clicked = None;
    let shown = crate::motion::enter(ui, "completions");
    let (_, panel) = ui
        .overlay_for(card, place)
        .opacity(0.4 + 0.6 * shown)
        .w(anchor.w.max(1.))
        .bg(t.surface)
        .rounded(radius::PANEL)
        .shadow_md()
        .border(1, t.border)
        .p(space::XS)
        .children_with_response(|ui| {
            if rows.is_empty() {
                ui.row()
                    .w_fill()
                    .h(d::ROW)
                    .items_center()
                    .px(space::SM)
                    .children(|ui| {
                        ui.text(hint)
                            .type_style(d::LABEL)
                            .muted()
                            .w_fill()
                            .truncate();
                    });
                return;
            }
            let n = capacity.min(rows.len() as i32);
            ui.scroll().w_fill().h(d::ROW * n).children(|ui| {
                for (i, row) in rows.iter().enumerate() {
                    let tag = match row.kind {
                        Kind::Bot(_) => tr!("bots"),
                        Kind::File | Kind::Folder => "",
                        Kind::Command | Kind::Local => tr!("command"),
                        Kind::Skill => tr!("skill"),
                    };
                    ui.stack().w_fill().h(d::ROW).children(|ui| {
                        let mut theme = t;
                        theme.control_height = d::ROW as f32;
                        let r = ui.with_theme(theme, |ui| {
                            ui.button("")
                                .ghost()
                                .w_fill()
                                .aria_label(format!("{} {} {}", row.label, row.detail, tag))
                                .response()
                        });
                        if r.clicked() {
                            clicked = Some(i);
                        }
                        if i == selected && scroll {
                            ui.scroll_into_view(&r);
                        }
                        let focus = crate::motion::state(ui, "selected", i == selected);
                        let content = ui
                            .row()
                            .fill()
                            .items_center()
                            .gap(space::SM)
                            .px(space::SM)
                            .rounded(radius::ROW)
                            .bg(t.accent.alpha(0.11 * focus));
                        content.children(|ui| {
                            let color = t.muted_foreground.mix(t.accent, focus);
                            let mut draw = |icon| {
                                ui.icon(icon).size(d::STATUS_ICON).text_color(color);
                            };
                            match row.kind {
                                Kind::Bot(index) => {
                                    crate::bot::avatar(ui, &bots[index], d::STATUS_ICON);
                                }
                                Kind::Local if row.value == "/bot" => {
                                    let mark = d::Glyph::Bot.tinted(ui, color);
                                    ui.image(&mark).size(d::STATUS_ICON, d::STATUS_ICON);
                                }
                                Kind::File => draw(I::File),
                                Kind::Folder => draw(I::Folder),
                                Kind::Command | Kind::Local => draw(I::Terminal),
                                Kind::Skill => draw(I::Zap),
                            }
                            row.draw(ui);
                            if !tag.is_empty() {
                                ui.row()
                                    .border(1, t.border)
                                    .rounded(radius::SMALL)
                                    .px(space::XS)
                                    .h(d::CONTROL.line)
                                    .items_center()
                                    .children(|ui| {
                                        ui.text(tag).type_style(d::CAPTION).muted();
                                    });
                            }
                        });
                    });
                }
            });
        });
    (panel.rect(), clicked)
}

impl Row {
    fn draw(&self, ui: &mut Ui) {
        let t = ui.theme();
        let file = matches!(self.kind, Kind::File | Kind::Folder);
        let start = if file && !self.detail.is_empty() {
            self.detail.chars().count() as u32 + 1
        } else {
            0
        };
        ui.rich_text::<()>(|runs| {
            for (value, offset, muted) in [
                (self.label.as_str(), start, false),
                (self.detail.as_str(), 0, true),
            ] {
                if value.is_empty() {
                    continue;
                }
                if muted {
                    runs.text("   ");
                }
                let base = if muted {
                    t.muted_foreground
                } else {
                    t.foreground
                };
                let mut pos = 0;
                let mut hit = false;
                for (i, (byte, _)) in value.char_indices().enumerate() {
                    let matched =
                        (!muted || file) && self.hits.binary_search(&(offset + i as u32)).is_ok();
                    if hit != matched {
                        if pos < byte {
                            runs.text(&value[pos..byte]).text_color(if hit {
                                t.accent
                            } else {
                                base
                            });
                        }
                        hit = matched;
                        pos = byte;
                    }
                }
                runs.text(&value[pos..])
                    .text_color(if hit { t.accent } else { base });
            }
        })
        .w_fill()
        .text_size(d::LABEL.size)
        .line_height(d::LABEL.line)
        .truncate();
    }
}

#[cfg(test)]
#[test]
fn completion_respects_caret_and_command_boundaries() {
    let text = "看一下@src/示例 后面的文字";
    let caret = text.find(' ').unwrap();
    let active = token(text, caret).unwrap();
    assert!(active.files);
    assert_eq!(&text[active.range], "@src/示例");
    assert_eq!(token("/review", 7).unwrap().query, "review");
    let query = token("/bot", 4).unwrap().query;
    let choices = command_rows(&[], &query, None, false, false, true, true);
    assert!(choices[0].kind == Kind::Local);
    assert_eq!(choices[0].value, "/bot");
    assert!(command_rows(&[], &query, None, false, false, true, false).is_empty());
    let multiline = "建议先检查\n/rev";
    assert_eq!(
        &multiline[token(multiline, multiline.len()).unwrap().range],
        "/rev"
    );
    for plain in [
        "dev@example.com",
        "https://host/x",
        "a/b",
        "内容 /review",
        "/中文",
        "/usr/bin",
        "/review 参数",
        "@src/lib.rs ",
    ] {
        assert!(token(plain, plain.len()).is_none(), "{plain}");
    }
}

#[cfg(test)]
#[test]
fn fuzzy_files_and_selected_skills_keep_their_original_values() {
    let files = Completions::Files {
        paths: vec!["src/组件/chat.rs".into(), "src/组件/".into()],
        truncated: false,
    };
    let files = rows(&files, "组cht");
    assert_eq!(files[0].label, "chat.rs");
    assert_eq!(files[0].detail, "src/组件");
    assert_eq!(files[0].hits, [4, 7, 8, 10]);
    for (agent, invocation) in [
        ("codex", "$audit"),
        ("claude", "/audit"),
        ("antigravity", "/audit"),
        ("pi", "/skill:audit"),
        ("grok", "/audit"),
    ] {
        let items = rows(
            &Completions::Commands(vec![helmr_protocol::AgentCommand {
                invocation: invocation.into(),
                skill: true,
                description: String::new(),
            }]),
            "adt",
        );
        assert_eq!(items[0].label, "/audit");
        let mut aliases = SkillAliases::default();
        aliases.entries.insert(
            0,
            (agent.into(), items[0].label.clone(), items[0].value.clone()),
        );
        let text = "/audit 这段代码\n/audit";
        assert_eq!(
            aliases.expand(text, agent),
            format!("{invocation} 这段代码\n/audit")
        );
        assert_eq!(aliases.expand(text, "another-agent"), text);
        aliases.retain_matches("/auditor ");
        assert_eq!(aliases.expand(text, agent), text);
    }
}
