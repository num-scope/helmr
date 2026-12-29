use super::*;
use crate::{agent, bot::Preset, models::supplier, provider_name};
use helmr_protocol::{ModelOption, ModelSource, RunSettings, TurnOptions};

#[derive(Default)]
pub(super) struct Controls {
    search: String,
    filter: Option<ModelFilter>,
    confirm: Option<(String, String)>,
}

#[derive(PartialEq)]
enum ModelFilter {
    Favorites,
    Agent(String),
}

struct ModelScope<'a> {
    fresh: bool,
    provider: &'a str,
    source: Option<&'a ModelSource>,
}

impl ModelScope<'_> {
    fn includes(&self, agent: &str) -> bool {
        self.fresh || agent == self.provider
    }
}

fn logo(model: &str, dark: bool) -> cpui::IconSource {
    let id = model
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    let family = if id.starts_with("gpt")
        || id.starts_with("o1")
        || id.starts_with("o3")
        || id.starts_with("o4")
        || id.starts_with("codex")
    {
        "openai"
    } else {
        ["claude", "deepseek", "minimax", "grok", "qwen"]
            .into_iter()
            .find(|name| id.starts_with(name))
            .unwrap_or("")
    };
    agent::icon(family, dark)
}

fn label(value: &str) -> &str {
    match value {
        "none" | "off" => "关闭",
        "minimal" => "极低",
        "low" => "低",
        "medium" => "中",
        "high" => "高",
        "xhigh" => "超高",
        "max" => "最高",
        "ultra" => "极致",
        "persistent" => "Persistent",
        "fast" => "快速",
        "standard" => "标准",
        "native" | "pi-native" => "跟随配置",
        "read-only" => "监督",
        "workspace-write" => "自动接受修改",
        "auto-review" => "自动",
        "danger-full-access" => "完全访问",
        "on-request" => "按需审批",
        "always-approve" => "始终批准",
        "auto" => "自动审批",
        _ => value,
    }
}

fn picker(ui: &mut Ui, title: &str, values: &[String], current: Option<&str>) -> Option<String> {
    let mut answer = None;
    if !values.is_empty() {
        ui.column().w_fill().gap(space::XXS).children(|ui| {
            ui.row().px(space::SM).pb(space::XS).children(|ui| {
                ui.text(title).type_style(d::CAPTION).font_medium().muted();
            });
            for value in values {
                if ui
                    .menu_item(label(value))
                    .checked(Some(value.as_str()) == current)
                    .clicked()
                {
                    answer = Some(value.clone());
                }
            }
        });
    }
    answer
}

fn permission_info<'a>(provider: &str, mode: &'a str) -> (I, &'a str, &'static str) {
    let (icon, description) = match mode {
        "read-only" if provider == "pi" => {
            return (I::Eye, "只读", "仅启用 read、grep、find、ls 工具");
        }
        "on-request" if provider == "pi" => (
            I::UserCheck,
            "读取和搜索无需审批，修改文件或执行命令前询问你",
        ),
        "danger-full-access" if provider == "pi" => (
            I::Unlock,
            "允许 Pi 使用内置工具修改文件和执行命令，无需审批",
        ),
        "pi-native" => (
            I::Shield,
            "由 Pi 选择工具、扩展和 MCP，恢复对话时可能沿用历史工具",
        ),
        "read-only" => (I::Eye, "默认只读，写入时需你批准"),
        "workspace-write" => (I::Edit, "可修改工作区，额外权限由你审批"),
        "auto-review" => (I::ShieldCheck, "可修改工作区，由 Codex 审核额外权限"),
        "danger-full-access" => (I::Unlock, "文件和网络访问不受限，命令免审批"),
        "on-request" => (I::UserCheck, "工具请求权限时，由你确认"),
        "auto" => (I::ShieldCheck, "由 Grok 评估风险，必要时询问你"),
        "always-approve" => (I::Infinity, "批准所有工具调用，不再询问"),
        "native" => (I::Shield, "沿用智能体配置，可能包含完全访问"),
        _ => (I::Shield, "使用执行主机上的智能体权限配置"),
    };
    (icon, label(mode), description)
}

fn permission_picker(
    ui: &mut Ui,
    provider: &str,
    modes: &[String],
    current: &str,
) -> Option<String> {
    let mut selected = None;
    ui.column().w_fill().gap(space::XXS).children(|ui| {
        for mode in modes {
            if matches!(mode.as_str(), "native" | "pi-native") {
                ui.menu_separator();
            }
            let (icon, title, description) = permission_info(provider, mode);
            if ui
                .menu_item(title)
                .icon(icon)
                .description(description)
                .checked(mode == current)
                .clicked()
            {
                selected = Some(mode.clone());
            }
        }
    });
    selected
}

impl Controls {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        bots: &mut crate::bot::Panel,
        working: bool,
        w: f32,
    ) {
        if m.can_attach()
            && !m.pending.contains(&m.prefs.selected)
            && d::composer_button(ui, "添加附件", I::Paperclip, |btn| {
                btn.icon_only().tooltip("添加附件").response()
            })
            .clicked()
        {
            ui.show_file_dialog(("attach", m.file_key()), cpui::FileDialog::open_files());
        }
        let key = m.compose_key().to_owned();
        let fresh = m.prefs.selected.is_empty();
        let session = m.summaries.get(&m.prefs.selected);
        let choice = m.choice();
        let provider = session
            .map(|s| s.provider.clone())
            .or_else(|| choice.map(|b| b.provider.clone()))
            .unwrap_or_default();
        let bound = session.is_some_and(|s| s.bot_id.is_some());
        let bot = bound || choice.is_some_and(|c| !c.id.is_empty());
        let ready = m.online && !m.pending.contains(&m.prefs.selected) && !working;
        let can_change = ready
            && (fresh
                || m.capabilities
                    .get(&provider)
                    .is_some_and(|c| c.turn_options));
        let staged = m.options.get(&key);
        let mut settings = staged
            .map(|o| o.settings.clone())
            .or_else(|| session.map(|s| s.settings.clone()))
            .unwrap_or_default();
        if fresh && !bot && settings.permission_mode.is_none() {
            settings.permission_mode = m.preferred_permission(&m.prefs.folder, &provider);
        }
        let current = m.composer_model().cloned();
        let fallback = session
            .and_then(|s| s.model.as_deref())
            .or_else(|| choice.map(|b| b.model.as_str()))
            .filter(|id| !id.is_empty());
        let name = current
            .as_ref()
            .map(|o| o.name.as_str())
            .or(fallback)
            .unwrap_or(if provider == "fake" {
                "模拟模型"
            } else {
                "选择模型"
            });
        let source = session.and_then(|s| s.model_source.clone());
        let dark = ui.theme().is_dark();
        let compact = w < 350. || working;
        let limit = if w < 365. || working {
            11
        } else if w < 500. {
            16
        } else {
            24
        };
        let limit = if name.is_ascii() {
            limit
        } else {
            limit * 2 / 3
        };
        let short = if name.chars().count() > limit {
            format!("{name:.limit$}…")
        } else {
            name.into()
        };
        let mark = logo(current.as_ref().map_or(name, |o| &o.id), dark);
        let trigger = d::composer_button(ui, short, mark, |btn| {
            btn.aria_label(format!("选择模型，当前为 {name}"))
                .disabled(!can_change || bound)
                .response()
        });
        if current.is_none()
            && let Some(msg) = choice.and_then(|b| m.draft_model(b).err())
        {
            ui.tooltip(&trigger, msg);
        }
        if trigger.clicked() {
            self.search.clear();
            self.filter = None;
            m.submit(helmr_protocol::Command::Providers {});
        }
        let mut open_bot = false;
        let mut selected = None;
        let width = (ui.window_size().0 as i32 - 2 * space::LG).min(d::MODEL_PICKER_WIDTH);
        ui.popover(&trigger)
            .side(cpui::Side::Top)
            .w(width)
            .children(|ui| {
                let scope = ModelScope {
                    fresh,
                    provider: &provider,
                    source: source.as_ref(),
                };
                let rows = ((ui.window_size().1 * 0.5) as i32 / d::ROW - 2).clamp(3, 8);
                let height = (rows + 1) * d::ROW + space::SM;
                ui.row().w_fill().h(height).gap(space::MD).children(|ui| {
                    let mut reset = self.filters(ui, m, &scope) || trigger.clicked();
                    ui.vertical_separator();
                    ui.column().fill().gap(space::SM).children(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .gap(space::XS)
                            .children(|ui| {
                                let r = ui
                                    .text_input(&mut self.search)
                                    .icon(I::Search)
                                    .clearable()
                                    .placeholder("搜索智能体或模型")
                                    .w_fill()
                                    .response();
                                if trigger.clicked() {
                                    ui.focus(&r);
                                }
                                reset |= r.changed();
                                if fresh
                                    && m.bots_enabled
                                    && m.prefs.settings.show_bots
                                    && icon(ui, I::Layers, "机器人")
                                {
                                    open_bot = true;
                                    ui.close_popover();
                                }
                                if icon(ui, I::Refresh, "重新读取模型") {
                                    m.submit(helmr_protocol::Command::Providers {});
                                    for agent in m.providers.clone() {
                                        if fresh || agent == provider {
                                            m.request_models(&agent, &m.prefs.folder.clone());
                                        }
                                    }
                                }
                            });
                        let (_, results) = ui.scroll().fill().children_with_response(|ui| {
                            selected = self.list(ui, m, &scope, current.as_ref(), rows * d::ROW);
                        });
                        if reset {
                            ui.set_scroll_offset(&results, 0);
                        }
                    });
                });
            });
        if open_bot {
            bots.picker(ui);
        }
        if let Some(choice) = selected {
            if fresh {
                m.home_drafts.remove(&key);
                if provider != choice.provider
                    || current.as_ref().is_none_or(|v| {
                        v.id != choice.model || choice.model_source.as_ref() != Some(&v.source)
                    })
                    || choice.id != m.choice().map_or("", |b| b.id.as_str())
                {
                    m.options.remove(&key);
                }
                m.choices.insert(key, choice);
            } else if let Some(source) = choice.model_source
                && current
                    .as_ref()
                    .is_none_or(|v| v.id != choice.model || v.source != source)
            {
                m.options.insert(
                    key,
                    TurnOptions {
                        model: choice.model,
                        source,
                        settings: RunSettings {
                            permission_mode: settings.permission_mode,
                            ..Default::default()
                        },
                    },
                );
            }
            m.error.clear();
            m.focus = true;
            return;
        }
        let Some(model) = current else {
            if let Some(mode) = settings.permission_mode.as_deref() {
                let (icon, title, _) = permission_info(&provider, mode);
                d::composer_button(ui, title, icon, |btn| {
                    btn.disabled(true)
                        .tooltip("模型不可用，请重新选择模型")
                        .response()
                });
            }
            return;
        };
        let previous = settings.clone();
        let controls = &model.controls;
        if !controls.effort_levels.is_empty() || !controls.service_tiers.is_empty() {
            let effort = settings
                .effort
                .as_deref()
                .or(controls.default_effort.as_deref());
            let tier = settings
                .service_tier
                .as_deref()
                .or(controls.default_service_tier.as_deref());
            let mut speed = label(effort.or(tier).unwrap_or("思考强度")).to_string();
            if effort.is_some() && tier == Some("fast") {
                speed.push_str(" · 快速");
            }
            let text = if w < 460. {
                label(effort.or(tier).unwrap_or("思考强度"))
            } else {
                &speed
            };
            let trigger = d::composer_button(ui, text, I::Zap, |btn| {
                let btn = btn.aria_label("思考强度与服务等级").disabled(!can_change);
                if compact || (effort == Some("persistent") && w < 460.) {
                    btn.icon_only().tooltip(&speed)
                } else {
                    btn
                }
                .response()
            });
            let narrow = ui.window_size().1 < 680.;
            let long_label = controls
                .effort_levels
                .iter()
                .any(|level| level == "persistent");
            let selected = ui
                .popover(&trigger)
                .side(cpui::Side::Top)
                .w(if narrow || long_label {
                    d::GROUP_MENU_WIDTH
                } else {
                    d::VIEW_MENU_WIDTH
                })
                .children(|ui| {
                    let levels = &controls.effort_levels;
                    let tiers = &controls.service_tiers;
                    let row_height = (d::ROW + space::XXS) as f32;
                    let tier_height = if tiers.is_empty() {
                        0.
                    } else {
                        (d::CAPTION.line + space::XS + 2 * space::SM) as f32
                            + tiers.len() as f32 * row_height
                    };
                    let height = (ui.window_size().1 * 0.5 - 36. - tier_height).max(112.);
                    ui.column().w_fill().gap(space::SM).children(|ui| {
                        let mut e = None;
                        if levels.len() as f32 * row_height + d::SMALL_CONTROL as f32 > height {
                            ui.row().px(space::SM).children(|ui| {
                                ui.text("思考强度")
                                    .type_style(d::CAPTION)
                                    .font_medium()
                                    .muted();
                            });
                            let columns = if levels.len() > 6 && !long_label {
                                3
                            } else {
                                2
                            };
                            ui.column().w_fill().gap(space::XXS).children(|ui| {
                                for row in levels.chunks(columns) {
                                    ui.row().w_fill().gap(space::XS).children(|ui| {
                                        for value in row {
                                            let btn = ui.button(label(value)).w_fill().small();
                                            let btn = if Some(value.as_str()) == effort {
                                                btn.icon(I::Check).outline()
                                            } else {
                                                btn.ghost()
                                            };
                                            if btn.clicked() {
                                                e = Some(value.clone());
                                            }
                                        }
                                        for _ in row.len()..columns {
                                            ui.spacer();
                                        }
                                    });
                                }
                            });
                        } else {
                            e = picker(ui, "思考强度", levels, effort);
                        }
                        if !levels.is_empty() && !tiers.is_empty() {
                            ui.separator();
                        }
                        let t = picker(ui, "服务等级", tiers, tier);
                        if e.is_some() || t.is_some() {
                            ui.close_popover();
                        }
                        (e, t)
                    })
                });
            if let Some((e, t)) = selected {
                if let Some(e) = e {
                    settings.effort = Some(e);
                }
                if let Some(t) = t {
                    settings.service_tier = Some(t);
                }
            }
        }

        if let Some(value) = self.permission(
            ui,
            m,
            &provider,
            settings.permission_mode.as_deref(),
            compact,
            can_change,
        ) {
            if !bot {
                m.prefs
                    .remember_permission(&m.prefs.folder.clone(), &provider, &value);
            }
            settings.permission_mode = Some(value);
        }
        if settings != previous {
            m.options.insert(
                key,
                TurnOptions {
                    model: model.id,
                    source: model.source,
                    settings,
                },
            );
            m.focus = true;
        }
    }

    pub(super) fn permission(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        provider: &str,
        current: Option<&str>,
        compact: bool,
        can_change: bool,
    ) -> Option<String> {
        let key = m.compose_key().to_owned();
        let fresh = m.prefs.selected.is_empty();
        if let Some(caps) = m
            .capabilities
            .get(provider)
            .filter(|c| !c.permission_modes.is_empty())
        {
            let modes = &caps.permission_modes;
            let mode = current.unwrap_or(&modes[0]);
            let (icon, title, description) = permission_info(provider, mode);
            let locked = !fresh && !caps.permission_change && provider == "grok";
            let enabled = can_change && !locked;
            let tip = if locked {
                "更新执行主机后台后可在当前对话修改权限"
            } else {
                description
            };
            let trigger = d::composer_button(ui, title, icon, |btn| {
                let btn = btn.aria_label("权限控制").disabled(!enabled);
                if compact { btn.icon_only() } else { btn }
                    .tooltip(format!("{title} · {tip}"))
                    .response()
            });
            if trigger.clicked() {
                self.confirm = None;
            }
            let mut updated = None;
            ui.popover(&trigger)
                .side(cpui::Side::Top)
                .w(288)
                .children(|ui| {
                    if !enabled {
                        ui.close_popover();
                        return;
                    }
                    if let Some((_, danger)) = self
                        .confirm
                        .as_ref()
                        .filter(|(owner, mode)| owner == &key && modes.contains(mode))
                    {
                        ui.text(format!("允许{}？", label(danger))).font_semibold();
                        ui.text(if danger == "pi-native" {
                            "Pi 可能沿用历史工具并加载扩展或 MCP，修改文件和执行命令时可能不再询问。"
                        } else if danger == "auto" {
                            "由 Grok 自动判断工具调用风险，并在需要时请求确认。"
                        } else if danger == "always-approve" {
                            "本次对话将自动批准所有工具调用。"
                        } else {
                            "本次对话可以访问工作区外的文件和网络，执行命令无需审批。"
                        })
                        .w_fill()
                        .type_style(d::LABEL);
                        ui.row()
                            .w_fill()
                            .justify_end()
                            .gap(space::SM)
                            .children(|ui| {
                                if ui.button("取消").ghost().clicked() {
                                    ui.close_popover();
                                }
                                if ui.button("确认允许").primary().clicked() {
                                    updated = Some(danger.clone());
                                    ui.close_popover();
                                }
                            });
                    } else if let Some(next) = permission_picker(ui, provider, modes, mode) {
                        if matches!(
                            next.as_str(),
                            "danger-full-access" | "always-approve" | "auto" | "pi-native"
                        ) && mode != next
                        {
                            self.confirm = Some((key.clone(), next));
                        } else {
                            updated = (next != mode).then_some(next);
                            ui.close_popover();
                        }
                    }
                });
            if let Some(value) = updated {
                if !fresh && caps.permission_change {
                    if m.submit(helmr_protocol::Command::Permission {
                        session: key.clone(),
                        op_id: uuid::Uuid::new_v4().to_string(),
                        mode: value,
                    }) {
                        m.pending.insert(key);
                        m.focus = true;
                    }
                    return None;
                }
                return Some(value);
            }
        } else if provider == "pi" {
            d::composer_button(ui, "只读", I::Eye, |btn| {
                if compact { btn.icon_only() } else { btn }
                    .disabled(true)
                    .tooltip("当前 Core 未提供 Pi 权限选项，更新执行主机的 Core 后可切换")
                    .response()
            });
        }
        None
    }

    fn filters(&mut self, ui: &mut Ui, m: &Model, scope: &ModelScope) -> bool {
        let mut changed = false;
        if let Some(ModelFilter::Agent(id)) = &self.filter
            && (!scope.includes(id) || !m.providers.contains(id))
        {
            self.filter = None;
            changed = true;
        }
        let mut theme = ui.theme();
        theme.font_size = d::ICON as f32;
        // Center the icon without reserving space for a visible label.
        theme.spacing = 0.0;
        theme.secondary = theme
            .surface
            .mix(theme.foreground, if theme.is_dark() { 0.15 } else { 0.09 });
        theme.secondary_foreground = theme.foreground;
        ui.with_theme(theme, |ui| {
            ui.column().w(d::ROW).h_fill().children(|ui| {
                changed |= self.filter_button(ui, ModelFilter::Favorites, "收藏", I::Star.into());
                let mut agents = m
                    .providers
                    .iter()
                    .filter(|id| scope.includes(id))
                    .peekable();
                if agents.peek().is_none() {
                    return;
                }
                ui.row()
                    .w_fill()
                    .py(space::SM)
                    .children(|ui| ui.separator());
                ui.scroll()
                    .scrollbar(cpui::Scrollbar::Never)
                    .fill()
                    .children(|ui| {
                        ui.column().w_fill().gap(space::XS).children(|ui| {
                            for id in agents {
                                changed |= ui.key(("agent-filter", id), |ui| {
                                    self.filter_button(
                                        ui,
                                        ModelFilter::Agent(id.clone()),
                                        provider_name(id),
                                        agent::icon(id, theme.is_dark()),
                                    )
                                });
                            }
                        });
                    });
            });
        });
        changed
    }

    fn filter_button(
        &mut self,
        ui: &mut Ui,
        filter: ModelFilter,
        label: &str,
        icon: cpui::IconSource,
    ) -> bool {
        let selected = self.filter.as_ref() == Some(&filter);
        let button = ui.button("").w(d::ROW).icon(icon).aria_label(label);
        let button = if selected { button } else { button.ghost() };
        if button.clicked() {
            self.filter = (!selected).then_some(filter);
            return true;
        }
        false
    }

    fn list(
        &self,
        ui: &mut Ui,
        m: &mut Model,
        scope: &ModelScope,
        current: Option<&ModelOption>,
        height: i32,
    ) -> Option<Preset> {
        let query = self.search.trim().to_lowercase();
        let mut rows = Vec::new();
        let mut origins: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
        let mut show_mock = false;
        let mut loading = false;
        let mut error = None;
        let mut chosen = None;
        let mut favorite = None;
        let favorites = self.filter == Some(ModelFilter::Favorites);
        for agent in &m.providers {
            if !scope.includes(agent)
                || matches!(&self.filter, Some(ModelFilter::Agent(id)) if id != agent)
            {
                continue;
            }
            let matches_agent =
                agent.contains(&query) || provider_name(agent).to_lowercase().contains(&query);
            let Some(catalog) = m.catalog(agent, &m.prefs.folder) else {
                show_mock |=
                    agent == "fake" && !favorites && (matches_agent || "模拟模型".contains(&query));
                continue;
            };
            loading |= catalog.loading;
            if let Some(msg) = &catalog.error {
                error = Some(msg);
            }
            for model in &catalog.models {
                if !scope.fresh && agent == "codex" && scope.source != Some(&model.source) {
                    continue;
                }
                if !matches_agent
                    && ![
                        &model.id,
                        &model.name,
                        &model.provider_name,
                        &model.source.model_provider,
                    ]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
                {
                    continue;
                }
                let starred = m.is_favorite(agent, model);
                if favorites && !starred {
                    continue;
                }
                *origins
                    .entry(model.name.as_str())
                    .or_default()
                    .entry(agent.as_str())
                    .or_insert(0) += 1;
                rows.push((starred, agent, model));
            }
        }
        let empty = rows.is_empty() && !show_mock;
        rows.sort_by_key(|(star, _, _)| !*star);
        for (starred, agent, model) in rows {
            let active = agent == scope.provider
                && current.is_some_and(|c| c.id == model.id && c.source == model.source);
            let sources = &origins[model.name.as_str()];
            let (picked, toggle) = ui.key(
                (
                    agent,
                    &model.id,
                    &model.source.model_provider,
                    &model.source.profile,
                ),
                |ui| model_row(ui, agent, model, starred, active, sources),
            );
            if picked {
                chosen = Some(crate::models::model_preset(agent, model));
                ui.close_popover();
            }
            if toggle {
                favorite = Some((agent.clone(), model.id.clone(), model.source.clone()));
            }
        }
        if show_mock && ui.menu_item("模拟模型").icon(I::Cpu).clicked() {
            chosen = Some(Preset {
                provider: "fake".into(),
                ..Default::default()
            });
            ui.close_popover();
        }
        if empty && !loading {
            let desc = if favorites && query.is_empty() {
                "暂无收藏"
            } else if !query.is_empty() {
                "没有匹配的模型"
            } else {
                error.map_or("未找到可用的本地模型", String::as_str)
            };
            ui.column()
                .w_fill()
                .h(height)
                .justify_center()
                .items_center()
                .px(space::SM)
                .children(|ui| {
                    ui.text(desc).type_style(d::LABEL).muted();
                });
        }
        if loading {
            ui.spinner().size(d::ICON).aria_label("读取模型");
        }
        if let Some(key) = favorite {
            let stars = &mut m.prefs.favorites;
            if let Some(i) = stars.iter().position(|f| *f == key) {
                stars.remove(i);
            } else {
                stars.push(key);
            }
            m.prefs.save();
        }
        chosen
    }
}

fn model_row(
    ui: &mut Ui,
    agent: &str,
    model: &ModelOption,
    starred: bool,
    active: bool,
    origins: &HashMap<&str, usize>,
) -> (bool, bool) {
    ui.row()
        .w_fill()
        .items_center()
        .pr(space::SM)
        .gap(space::XS)
        .children(|ui| {
            let picked = ui.stack().w_fill().h(d::ROW).children(|ui| {
                let r = ui
                    .button("")
                    .w_fill()
                    .ghost()
                    .aria_label(format!("{} · {}", provider_name(agent), model.name))
                    .response();
                if origins[agent] > 1 {
                    ui.tooltip(&r, format!("{} · {}", supplier(model), model.id));
                }
                ui.row()
                    .fill()
                    .items_center()
                    .px(space::SM)
                    .gap(space::SM)
                    .children(|ui| {
                        let theme = ui.theme();
                        agent::draw(ui, logo(&model.id, theme.is_dark()), theme.muted_foreground);
                        ui.text(&model.name)
                            .w_fill()
                            .truncate()
                            .type_style(d::LABEL);
                        if active {
                            ui.icon(I::Check)
                                .size(d::STATUS_ICON)
                                .text_color(theme.accent);
                        }
                        if origins.len() > 1 {
                            agent::mark(ui, agent);
                        }
                    });
                r.clicked()
            });
            let name = if starred {
                "取消收藏"
            } else {
                "收藏模型"
            };
            let mut theme = ui.theme();
            theme.foreground = if starred {
                theme.warning
            } else {
                theme.muted_foreground
            };
            let toggle = ui.with_theme(theme, |ui| icon(ui, I::Star, name));
            (picked, toggle)
        })
}
