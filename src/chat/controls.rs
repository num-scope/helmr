use super::*;
use crate::{
    agent,
    bot::Preset,
    models::{logo, supplier},
    provider_name,
};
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
    fn includes(&self, m: &Model, agent: &str) -> bool {
        if self.fresh {
            !m.prefs.hidden_agents.contains(agent)
        } else {
            agent == self.provider
        }
    }
}

// Effort names stay in English across locales. The agent receives the original ID.
fn effort_label(value: &str) -> &str {
    match value {
        "none" => "None",
        "off" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra High",
        "max" => "Max",
        "ultra" => "Ultra",
        "persistent" => "Persistent",
        _ => value,
    }
}

pub(super) fn switch_notice(ui: &mut Ui, change: &crate::models::SelectionChange) {
    fn level(value: &Option<String>) -> &str {
        value
            .as_deref()
            .map(effort_label)
            .unwrap_or(tr!("selection-default"))
    }
    let from = &change.from;
    let to = &change.to;
    let line = |ui: &mut Ui, glyph: I, text: String| {
        let color = ui.theme().muted_foreground;
        let width = (ui.available_width() - (d::STATUS_ICON + space::SM) as f32).max(1.);
        ui.row()
            .w_fill()
            .justify_center()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                ui.icon(glyph).size(d::STATUS_ICON).text_color(color);
                ui.column().max_w(width).children(|ui| {
                    ui.text(text)
                        .text_align(cpui::Align::Center)
                        .type_style(d::LABEL)
                        .muted();
                });
            });
    };
    ui.column().w_fill().gap(space::XS).children(|ui| {
        if from.model != to.model {
            line(
                ui,
                I::ArrowLeftRight,
                tr!("model-changed", from = &from.model, to = &to.model),
            );
        }
        if from.effort != to.effort {
            line(
                ui,
                I::Zap,
                tr!(
                    "reasoning-effort-changed",
                    from = level(&from.effort),
                    to = level(&to.effort)
                ),
            );
        }
    });
}

fn label(value: &str) -> &str {
    match value {
        "fast" => tr!("fast"),
        "standard" => tr!("standard"),
        "native" | "pi-native" => tr!("use-configuration"),
        "read-only" => tr!("supervised"),
        "workspace-write" => tr!("accept-edits"),
        "auto-review" => tr!("auto"),
        "danger-full-access" => tr!("full-access"),
        "on-request" => tr!("on-request"),
        "plan" => tr!("plan"),
        "dont-ask" => tr!("claude-dont-ask"),
        "always-approve" => tr!("always-approve"),
        "auto" => tr!("auto-approve"),
        _ => value,
    }
}

fn picker(
    ui: &mut Ui,
    title: &str,
    values: &[String],
    current: Option<&str>,
    display: fn(&str) -> &str,
) -> Option<String> {
    let mut answer = None;
    if !values.is_empty() {
        ui.column().w_fill().gap(space::XXS).children(|ui| {
            ui.row().px(space::SM).pb(space::XS).children(|ui| {
                ui.text(title).type_style(d::CAPTION).font_medium().muted();
            });
            for value in values {
                if ui
                    .menu_item(display(value))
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
        "read-only" if matches!(provider, "pi" | "claude") => {
            return (I::Eye, tr!("read-only"), tr!("pi-read-only-hint"));
        }
        "plan" if provider == "antigravity" => (I::Checklist, tr!("antigravity-plan-hint")),
        "workspace-write" if provider == "antigravity" => (I::Edit, tr!("antigravity-edits-hint")),
        "auto" if provider == "antigravity" => (I::ShieldCheck, tr!("antigravity-auto-hint")),
        "plan" => (I::Checklist, tr!("claude-plan-hint")),
        "dont-ask" => (I::Shield, tr!("claude-dont-ask-hint")),
        "workspace-write" if provider == "claude" => (I::Edit, tr!("claude-edits-hint")),
        "auto" if provider == "claude" => (I::ShieldCheck, tr!("claude-auto-hint")),
        "danger-full-access" if provider == "claude" => (I::Unlock, tr!("claude-bypass-hint")),
        "on-request" if provider == "pi" => (I::UserCheck, tr!("pi-on-request-hint")),
        "danger-full-access" if provider == "pi" => (I::Unlock, tr!("pi-full-access-hint")),
        "pi-native" => (I::Shield, tr!("pi-native-hint")),
        "read-only" => (I::Eye, tr!("supervised-hint")),
        "workspace-write" => (I::Edit, tr!("accept-edits-hint")),
        "auto-review" => (I::ShieldCheck, tr!("auto-review-hint")),
        "danger-full-access" => (I::Unlock, tr!("full-access-hint")),
        "on-request" => (I::UserCheck, tr!("on-request-hint")),
        "auto" => (I::ShieldCheck, tr!("grok-auto-hint")),
        "always-approve" => (I::Infinity, tr!("always-approve-hint")),
        "native" => (I::Shield, tr!("use-configuration-hint")),
        _ => (I::Shield, tr!("host-permissions-hint")),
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
    pub(super) fn show(&mut self, ui: &mut Ui, m: &mut Model, busy: bool) {
        let w = ui.available_width();
        if m.can_attach()
            && !m.pending.contains(&m.prefs.selected)
            && d::composer_button(ui, tr!("attach-files"), I::Paperclip, |btn| {
                btn.icon_only().tooltip(tr!("attach-files")).response()
            })
            .clicked()
        {
            ui.show_file_dialog(("attach", m.file_key()), cpui::FileDialog::open_files());
        }
        let key = m.compose_key().to_owned();
        let fresh = m.prefs.selected.is_empty();
        if let Some(target) = m.delegate_target() {
            let info = format!(
                "{} · {} · {}",
                target.bot.name,
                provider_name(&target.bot.provider),
                crate::folder(target.cwd(&m.prefs.folder))
            );
            let label = ui
                .text(&info)
                .w_fill()
                .truncate()
                .type_style(d::LABEL)
                .response();
            ui.tooltip(&label, info);
            return;
        }
        let session = m.summaries.get(&m.prefs.selected);
        let choice = m.choice();
        let provider = session
            .map(|s| s.provider.clone())
            .or_else(|| choice.map(|b| b.provider.clone()))
            .unwrap_or_default();
        let bound = session.is_some_and(|s| s.bot_id.is_some());
        let ready = m.online && !busy;
        let can_change = ready
            && (fresh
                || m.composer_capabilities(&provider)
                    .is_some_and(|c| c.turn_options));
        let current = m.composer_model().cloned();
        let settings = m.composer_settings(current.as_ref()).unwrap_or_default();
        let fallback = session
            .and_then(|s| s.model.as_deref())
            .or_else(|| choice.map(|b| b.model.as_str()))
            .filter(|id| !id.is_empty());
        let name = current
            .as_ref()
            .map(|o| o.name.as_str())
            .or(fallback)
            .unwrap_or(if provider == "fake" {
                tr!("mock-model")
            } else {
                tr!("choose-model")
            });
        let source = session.and_then(|s| s.model_source.clone());
        let dark = ui.theme().is_dark();
        let compact = w < 300.;
        let limit = if w < 325. {
            11
        } else if w < 460. {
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
        let mark = logo(&provider, current.as_ref().map_or(name, |o| &o.id), dark);
        let trigger = d::composer_button(ui, short, mark, |btn| {
            btn.aria_label(tr!("current-model", name = name))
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
                                    .placeholder(tr!("search-agents-or-models"))
                                    .w_fill()
                                    .response();
                                if trigger.clicked() {
                                    ui.focus(&r);
                                }
                                reset |= r.changed();
                                if icon(ui, I::Refresh, tr!("reload-models")) {
                                    m.submit(helmr_protocol::Command::Providers {});
                                    for agent in m.providers.clone() {
                                        if fresh || agent == provider {
                                            m.refresh_models(&agent, &m.prefs.folder.clone());
                                        }
                                    }
                                }
                            });
                        let (_, results) =
                            d::panel_scroll(ui).h_fill().children_with_response(|ui| {
                                selected =
                                    self.list(ui, m, &scope, current.as_ref(), rows * d::ROW);
                            });
                        if reset {
                            ui.set_scroll_offset(&results, 0);
                        }
                    });
                });
            });
        if let Some(choice) = selected {
            let before = m.selection();
            m.prefs.remember_model(&choice);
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
            m.selection_changed(before);
            m.error.clear();
            m.focus = true;
            return;
        }
        let Some(model) = current else {
            if let Some(mode) = settings.permission_mode.as_deref() {
                let (icon, title, _) = permission_info(&provider, mode);
                d::composer_button(ui, title, icon, |btn| {
                    btn.disabled(true)
                        .tooltip(tr!("model-unavailable"))
                        .response()
                });
            }
            return;
        };
        let mut changes = RunSettings::default();
        let controls = &model.controls;
        if controls.needs_probe {
            ui.text(tr!("agent-config-loading")).muted();
            return;
        }
        if !controls.effort_levels.is_empty() || !controls.service_tiers.is_empty() {
            let effort_title = tr!("reasoning-effort");
            let effort = settings
                .effort
                .as_deref()
                .or(controls.default_effort.as_deref());
            let tier = settings
                .service_tier
                .as_deref()
                .or(controls.default_service_tier.as_deref());
            let short = effort
                .map(effort_label)
                .or_else(|| tier.map(label))
                .unwrap_or(effort_title);
            let mut speed = short.to_owned();
            if effort.is_some() && tier == Some("fast") {
                speed.push_str(tr!("fast-suffix"));
            }
            let text = if w < 420. { short } else { &speed };
            let trigger = d::composer_button(ui, text, I::Zap, |btn| {
                let title = if controls.effort_levels.is_empty() {
                    tr!("service-tier")
                } else if controls.service_tiers.is_empty() {
                    effort_title
                } else {
                    tr!("effort-and-tier")
                };
                let btn = btn.aria_label(title).disabled(!can_change);
                if compact || (matches!(effort, Some("persistent" | "xhigh")) && w < 420.) {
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
                .any(|level| matches!(level.as_str(), "persistent" | "xhigh"));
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
                                ui.text(effort_title)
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
                                            let btn =
                                                ui.button(effort_label(value)).w_fill().small();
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
                            e = picker(ui, effort_title, levels, effort, effort_label);
                        }
                        if !levels.is_empty() && !tiers.is_empty() {
                            ui.separator();
                        }
                        let t = picker(ui, tr!("service-tier"), tiers, tier, label);
                        if e.is_some() || t.is_some() {
                            ui.close_popover();
                        }
                        (e, t)
                    })
                });
            if let Some((e, t)) = selected {
                changes.effort = e;
                changes.service_tier = t;
            }
        }

        changes.permission_mode = self.permission(
            ui,
            m,
            &provider,
            settings.permission_mode.as_deref(),
            compact,
            can_change,
        );
        if changes != RunSettings::default() {
            let before = changes.effort.is_some().then(|| m.selection());
            m.change_settings(&provider, &model, changes);
            if let Some(before) = before {
                m.selection_changed(before);
            }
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
        let bot = m.is_bot_chat();
        if let Some(caps) = m
            .composer_capabilities(provider)
            .cloned()
            .filter(|c| !c.permission_modes.is_empty())
        {
            let modes = &caps.permission_modes;
            let mode = current.unwrap_or(&modes[0]);
            let (icon, title, description) = permission_info(provider, mode);
            let locked = !fresh && !caps.permission_change;
            let enabled = can_change && !locked;
            let tip = if locked {
                tr!("permissions-need-core")
            } else {
                description
            };
            let trigger = d::composer_button(ui, title, icon, |btn| {
                let btn = btn.aria_label(tr!("permissions")).disabled(!enabled);
                if compact { btn.icon_only() } else { btn }
                    .tooltip(format!("{title} · {tip}"))
                    .response()
            });
            if trigger.clicked() {
                self.confirm = None;
            }
            let mut updated = None;
            let confirmation = self
                .confirm
                .as_ref()
                .filter(|(owner, mode)| owner == &key && modes.contains(mode))
                .map(|(_, mode)| mode.clone());
            // Menu descriptions are single-line. Only the confirmation text can wrap.
            ui.popover(&trigger)
                .side(cpui::Side::Top)
                .w(if confirmation.is_some() {
                    cpui::Sizing::Fixed(336.)
                } else {
                    cpui::Sizing::Fit
                })
                .children(|ui| {
                    if !enabled {
                        ui.close_popover();
                        return;
                    }
                    if let Some(danger) = confirmation.as_deref() {
                        ui.text(tr!("allow-mode", mode = label(danger)))
                            .w_fill()
                            .font_semibold();
                        ui.text(if danger == "pi-native" {
                            tr!("pi-native-confirmation")
                        } else if provider == "claude" && danger == "auto" {
                            tr!("claude-auto-confirmation")
                        } else if provider == "claude" && danger == "native" {
                            tr!("claude-native-confirmation")
                        } else if provider == "antigravity" && danger == "auto" {
                            tr!("antigravity-auto-confirmation")
                        } else if provider == "antigravity" && danger == "native" {
                            tr!("antigravity-native-confirmation")
                        } else if danger == "auto" {
                            tr!("grok-auto-confirmation")
                        } else if danger == "always-approve" {
                            tr!("always-approve-confirmation")
                        } else {
                            tr!("full-access-confirmation")
                        })
                        .w_fill()
                        .type_style(d::LABEL);
                        if !bot {
                            ui.text(tr!("remember-permission-hint"))
                                .w_fill()
                                .type_style(d::LABEL);
                        }
                        ui.row()
                            .w_fill()
                            .justify_end()
                            .gap(space::SM)
                            .children(|ui| {
                                if ui.button(tr!("cancel")).ghost().clicked() {
                                    ui.close_popover();
                                }
                                if ui.button(tr!("allow")).primary().clicked() {
                                    updated = Some(danger.to_owned());
                                    ui.close_popover();
                                }
                            });
                    } else if let Some(next) = permission_picker(ui, provider, modes, mode) {
                        let changed = next != mode
                            || (!bot
                                && m.prefs.settings.chat.permission(provider, modes).as_ref()
                                    != Some(&next));
                        if changed
                            && (matches!(
                                next.as_str(),
                                "danger-full-access" | "always-approve" | "auto" | "pi-native"
                            ) || (matches!(provider, "claude" | "antigravity")
                                && next == "native"))
                        {
                            self.confirm = Some((key.clone(), next));
                        } else {
                            updated = changed.then_some(next);
                            ui.close_popover();
                        }
                    }
                });
            if let Some(value) = updated {
                if value == mode {
                    if !bot {
                        m.prefs.remember_permission(provider, value);
                    }
                    return None;
                }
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
            d::composer_button(ui, tr!("read-only"), I::Eye, |btn| {
                if compact { btn.icon_only() } else { btn }
                    .disabled(true)
                    .tooltip(tr!("pi-permissions-need-core"))
                    .response()
            });
        }
        None
    }

    fn filters(&mut self, ui: &mut Ui, m: &Model, scope: &ModelScope) -> bool {
        let mut changed = false;
        if let Some(ModelFilter::Agent(id)) = &self.filter
            && (!scope.includes(m, id) || !m.providers.contains(id))
        {
            self.filter = None;
            changed = true;
        }
        let mut theme = d::icon_button_theme(ui.theme(), d::SEND_ICON);
        // Center the icon without reserving space for a visible label.
        theme.spacing = 0.0;
        theme.secondary = theme
            .surface
            .mix(theme.foreground, if theme.is_dark() { 0.15 } else { 0.09 });
        theme.secondary_foreground = theme.foreground;
        ui.with_theme(theme, |ui| {
            ui.column().w(d::ROW).h_fill().children(|ui| {
                changed |= self.filter_button(
                    ui,
                    ModelFilter::Favorites,
                    tr!("favorites"),
                    I::Star.into(),
                );
                let mut agents = m
                    .providers
                    .iter()
                    .filter(|id| scope.includes(m, id))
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
            if !scope.includes(m, agent)
                || matches!(&self.filter, Some(ModelFilter::Agent(id)) if id != agent)
            {
                continue;
            }
            let matches_agent = agent.contains(&query)
                || provider_name(agent).to_lowercase().contains(&query)
                || (agent == "antigravity"
                    && ("反重力".contains(&query) || "agy".contains(&query)));
            let Some(catalog) = m.catalog(agent, &m.prefs.folder) else {
                show_mock |= agent == "fake"
                    && !favorites
                    && (matches_agent || tr!("mock-model").contains(&query));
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
        if show_mock && ui.menu_item(tr!("mock-model")).icon(I::Cpu).clicked() {
            chosen = Some(Preset {
                provider: "fake".into(),
                ..Default::default()
            });
            ui.close_popover();
        }
        if empty && !loading {
            let desc = if scope.fresh && m.all_agents_hidden() {
                tr!("agents-disabled-hint")
            } else if favorites && query.is_empty() {
                tr!("no-favorites-yet")
            } else if !query.is_empty() {
                tr!("no-matching-models")
            } else {
                error.map_or(tr!("no-local-models-found"), String::as_str)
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
            d::spinner(ui, d::ICON, tr!("loading-models"));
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
                        agent::draw(
                            ui,
                            logo(agent, &model.id, theme.is_dark()),
                            theme.muted_foreground,
                        );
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
                tr!("remove-from-favorites")
            } else {
                tr!("add-model-to-favorites")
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
