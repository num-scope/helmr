//! The desktop shares chat defaults. Each project's catalog determines what it can use.
use crate::{
    Model, Prefs, agent,
    bot::Preset,
    design::{self as d, Typography, space},
};
use cpui::Ui;
use helmr_protocol::{Command, ModelOption, ModelSource, RunSettings, TurnOptions};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatDefaults {
    model: Option<(String, String, ModelSource)>,
    effort: Option<String>,
    service_tier: Option<String>,
    // Permission names and their meaning belong to the agent.
    permissions: HashMap<String, String>,
}

impl Prefs {
    pub fn remember_model(&mut self, choice: &Preset) {
        self.settings.chat.model = choice
            .model_source
            .clone()
            .map(|source| (choice.provider.clone(), choice.model.clone(), source));
        self.save();
    }

    pub fn remember_permission(&mut self, provider: &str, mode: String) {
        self.settings.chat.permissions.insert(provider.into(), mode);
        self.save();
    }
}

impl ChatDefaults {
    fn apply(&mut self, provider: &str, changes: &RunSettings) {
        if changes.effort.is_some() {
            self.effort.clone_from(&changes.effort);
        }
        if changes.service_tier.is_some() {
            self.service_tier.clone_from(&changes.service_tier);
        }
        if let Some(mode) = &changes.permission_mode {
            self.permissions.insert(provider.into(), mode.clone());
        }
    }

    pub fn permission(&self, provider: &str, modes: &[String]) -> Option<String> {
        // Native settings may permit edits and commands without asking.
        let default = if matches!(provider, "pi" | "claude" | "antigravity") {
            "on-request"
        } else {
            "native"
        };
        self.permissions
            .get(provider)
            .filter(|mode| modes.contains(mode))
            .or_else(|| modes.iter().find(|mode| *mode == default))
            .cloned()
    }
}

#[derive(Default)]
pub struct Catalog {
    pub loading: bool,
    pub probing: Option<String>,
    pub models: Vec<ModelOption>,
    pub error: Option<String>,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub(crate) struct Selection {
    pub model: String,
    pub effort: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SelectionChange {
    pub from: Selection,
    pub to: Selection,
}

impl Model {
    pub(crate) fn selection(&self) -> Selection {
        let session = self.summaries.get(&self.prefs.selected);
        let choice = self.choice();
        let provider = session
            .map(|s| s.provider.as_str())
            .or_else(|| choice.map(|c| c.provider.as_str()))
            .unwrap_or_default();
        let model = self.composer_model();
        let effort = self
            .composer_settings(model)
            .and_then(|s| s.effort)
            .or_else(|| model?.controls.default_effort.clone());
        let name = if let Some(m) = model {
            let folder = &self.prefs.folder;
            if self.catalog(provider, folder).is_some_and(|catalog| {
                catalog.models.iter().any(|other| {
                    other.name == m.name && (other.id != m.id || other.source != m.source)
                })
            }) {
                model_label(crate::provider_name(provider), &m.id, Some(&m.source))
            } else if session.is_none()
                && self.providers.iter().any(|p| {
                    p != provider
                        && self.catalog(p, folder).is_some_and(|catalog| {
                            catalog.models.iter().any(|other| other.name == m.name)
                        })
                })
            {
                format!("{} · {}", m.name, crate::provider_name(provider))
            } else {
                m.name.clone()
            }
        } else if provider == "fake" {
            tr!("mock-model").to_owned()
        } else {
            session
                .and_then(|s| s.model.clone())
                .or_else(|| choice.map(|c| c.model.clone()))
                .unwrap_or_default()
        };
        Selection {
            model: name,
            effort,
        }
    }

    pub(crate) fn selection_changed(&mut self, before: Selection) {
        let key = &self.prefs.selected;
        if self
            .timelines
            .get(key)
            .and_then(crate::chat::first_reply_seq)
            .is_none()
        {
            return;
        }
        let to = self.selection();
        if before == to || before.model.is_empty() {
            return;
        }
        // Only the final choice will be sent with the next message.
        let from = self.pending_changes.remove(key).map_or(before, |c| c.from);
        if from != to {
            self.pending_changes
                .insert(key.clone(), SelectionChange { from, to });
        }
    }

    pub fn is_bot_chat(&self) -> bool {
        self.choice().is_some_and(|c| !c.id.is_empty())
            || self
                .summaries
                .get(&self.prefs.selected)
                .is_some_and(|s| s.bot_id.is_some())
    }

    // Only explicit picks become defaults. A session's other settings may come from a bot
    // or a host configuration, including permissions the user never selected here.
    pub fn change_settings(&mut self, provider: &str, model: &ModelOption, changes: RunSettings) {
        if !self.is_bot_chat() {
            self.prefs.settings.chat.apply(provider, &changes);
            self.prefs.save();
            if let Some(draft) = self.current_draft_mut() {
                draft.defaults.apply(provider, &changes);
                return;
            }
        }
        let previous = self.composer_settings(Some(model)).unwrap_or_default();
        self.options.insert(
            self.compose_key().to_owned(),
            TurnOptions {
                model: model.id.clone(),
                source: model.source.clone(),
                settings: RunSettings {
                    effort: changes.effort.or(previous.effort),
                    service_tier: changes.service_tier.or(previous.service_tier),
                    permission_mode: changes.permission_mode.or(previous.permission_mode),
                },
            },
        );
    }

    pub fn composer_settings(&self, model: Option<&ModelOption>) -> Option<RunSettings> {
        let staged = self.options.get(self.compose_key());
        if !self.prefs.selected.is_empty() {
            return staged.map(|o| o.settings.clone()).or_else(|| {
                self.summaries
                    .get(&self.prefs.selected)
                    .map(|s| s.settings.clone())
            });
        }
        let model = model?;
        let draft = self.current_draft()?;
        let choice = draft.choice(self)?;
        if !choice.id.is_empty() {
            return staged
                .filter(|o| o.model == model.id && o.source == model.source)
                .map(|o| o.settings.clone());
        }
        let defaults = &draft.defaults;
        let modes = &model
            .controls
            .capabilities
            .as_ref()
            .or_else(|| self.capabilities.get(&choice.provider))?
            .permission_modes;
        Some(RunSettings {
            effort: defaults
                .effort
                .clone()
                .filter(|v| model.controls.effort_levels.contains(v)),
            service_tier: defaults
                .service_tier
                .clone()
                .filter(|v| model.controls.service_tiers.contains(v)),
            permission_mode: defaults.permission(&choice.provider, modes),
        })
    }

    pub fn composer_model(&self) -> Option<&ModelOption> {
        if self.prefs.selected.is_empty() {
            return self.draft_model(self.choice()?).ok().flatten();
        }
        let session = self.summaries.get(&self.prefs.selected)?;
        let (id, source) = if let Some(option) = self.options.get(&session.id) {
            (&option.model, &option.source)
        } else {
            (session.model.as_ref()?, session.model_source.as_ref()?)
        };
        self.catalog(&session.provider, &self.prefs.folder)?
            .models
            .iter()
            .find(|model| &model.id == id && &model.source == source)
    }

    pub fn composer_capabilities(&self, provider: &str) -> Option<&helmr_protocol::Capabilities> {
        let selected = &self.prefs.selected;
        if let Some(session) = self.summaries.get(selected)
            && session.provider == provider
            && self.options.get(selected).is_none_or(|o| {
                Some(&o.model) == session.model.as_ref()
                    && Some(&o.source) == session.model_source.as_ref()
            })
            && let Some(caps) = self
                .timelines
                .get(selected)
                .and_then(|t| t.capabilities.as_ref())
            && caps.history.is_some()
        {
            return Some(caps);
        }
        let owner = self
            .summaries
            .get(&self.prefs.selected)
            .map(|s| &s.provider)
            .or_else(|| self.choice().map(|c| &c.provider));
        if owner.is_some_and(|v| v == provider)
            && let Some(caps) = self
                .composer_model()
                .and_then(|m| m.controls.capabilities.as_ref())
        {
            return Some(caps);
        }
        self.capabilities.get(provider)
    }

    pub fn preset_capabilities(&self, bot: &Preset) -> Option<&helmr_protocol::Capabilities> {
        self.catalog(&bot.provider, &bot.folder)
            .and_then(|catalog| catalog.models.iter().find(|m| matches_choice(bot, m)))
            .and_then(|model| model.controls.capabilities.as_ref())
            .or_else(|| self.capabilities.get(&bot.provider))
    }

    pub fn catalog(&self, agent: &str, cwd: &str) -> Option<&Catalog> {
        self.catalogs.get(agent)?.get(cwd)
    }

    pub fn is_favorite(&self, agent: &str, model: &ModelOption) -> bool {
        self.prefs
            .favorites
            .iter()
            .any(|(owner, id, source)| owner == agent && *id == model.id && *source == model.source)
    }

    // None means the catalog is still pending. Don't pin a fallback just because it loaded first.
    fn available_models(&self, agent: &str) -> Option<&[ModelOption]> {
        if self.prefs.hidden_agents.contains(agent)
            || !self.capabilities.get(agent).is_some_and(|c| c.model_pick)
            || !self.catalogs.contains_key(agent)
        {
            return Some(&[]);
        }
        let catalog = self.catalog(agent, &self.prefs.folder)?;
        if catalog.loading {
            None
        } else if catalog.error.is_some() {
            Some(&[])
        } else {
            Some(&catalog.models)
        }
    }

    pub fn first_model(&self) -> Option<Preset> {
        if let Some((agent, id, source)) = &self.current_draft()?.defaults.model
            && self.providers.contains(agent)
            && let Some(model) = self
                .available_models(agent)?
                .iter()
                .find(|m| m.id == *id && m.source == *source)
        {
            return Some(model_preset(agent, model));
        }
        for agent in &self.providers {
            // Match the first row when this agent is selected in the picker.
            if let Some(model) = self
                .available_models(agent)?
                .iter()
                .min_by_key(|m| !self.is_favorite(agent, m))
            {
                return Some(model_preset(agent, model));
            }
        }
        None
    }

    pub fn request_models(&mut self, agent: &str, cwd: &str) {
        self.load_models(agent, cwd, false);
    }

    pub fn refresh_models(&mut self, agent: &str, cwd: &str) {
        self.completions.invalidate_commands();
        self.load_models(agent, cwd, self.live_models.contains(agent));
    }

    // Only the selected ACP model needs a second probe. Keep the rest of the picker usable.
    pub fn request_model_controls(&mut self) {
        let Some(model) = self.composer_model().filter(|m| m.controls.needs_probe) else {
            return;
        };
        let id = model.id.clone();
        let Some(agent) = self
            .summaries
            .get(&self.prefs.selected)
            .map(|s| s.provider.clone())
            .or_else(|| self.choice().map(|c| c.provider.clone()))
        else {
            return;
        };
        let cwd = self.prefs.folder.clone();
        if !self.online
            || !self.live_models.contains(&agent)
            || !self
                .catalog(&agent, &cwd)
                .is_some_and(|c| c.probing.is_none() && !c.loading)
        {
            return;
        }
        if self.submit(Command::Models {
            provider: agent.clone(),
            cwd: (!cwd.is_empty()).then(|| cwd.clone()),
            model: Some(id.clone()),
            refresh: false,
        }) && let Some(catalog) = self
            .catalogs
            .get_mut(&agent)
            .and_then(|all| all.get_mut(&cwd))
        {
            catalog.probing = Some(id);
        }
    }

    fn load_models(&mut self, agent: &str, cwd: &str, refresh: bool) {
        if !self.online
            || !self.catalogs.contains_key(agent)
            || self.catalog(agent, cwd).is_some_and(|c| c.loading)
        {
            return;
        }
        let sent = self.submit(Command::Models {
            provider: agent.into(),
            model: None,
            refresh,
            cwd: (!cwd.is_empty()).then(|| cwd.to_owned()),
        });
        if let Some(all) = self.catalogs.get_mut(agent) {
            all.insert(
                cwd.into(),
                Catalog {
                    loading: sent,
                    error: (!sent).then(|| tr!("agent-config-unreadable").into()),
                    ..Default::default()
                },
            );
        }
    }

    pub fn draft_model(&self, choice: &Preset) -> Result<Option<&ModelOption>, &'static str> {
        self.draft_model_in(choice, &self.prefs.folder)
    }

    pub(crate) fn draft_model_in(
        &self,
        choice: &Preset,
        cwd: &str,
    ) -> Result<Option<&ModelOption>, &'static str> {
        if !choice.id.is_empty() {
            if !self.bots_enabled {
                return Err(tr!("host-bots-disabled"));
            }
            if !choice.folder.is_empty() && choice.folder != cwd {
                return Err(tr!("bot-folder-changed"));
            }
            let current = self.bots.iter().find(|b| b.id == choice.id);
            if choice.paused || current.is_some_and(|b| b.paused) {
                return Err(tr!("bot-paused"));
            }
            if current.is_none_or(|b| b.revision != choice.revision) {
                return Err(tr!("bot-reselect"));
            }
        }
        if !self
            .capabilities
            .get(&choice.provider)
            .is_some_and(|c| c.model_pick)
        {
            return Ok(None);
        }
        if !self.catalogs.contains_key(&choice.provider) {
            return Err(tr!("agent-config-unsupported"));
        }
        let Some(catalog) = self.catalog(&choice.provider, cwd).filter(|c| !c.loading) else {
            return Err(tr!("agent-config-loading"));
        };
        if catalog.error.is_some() {
            return Err(tr!("check-agent-config"));
        }
        catalog
            .models
            .iter()
            .find(|model| matches_choice(choice, model))
            .map(Some)
            .ok_or(if !choice.id.is_empty() {
                tr!("bot-reselect-model")
            } else {
                tr!("reselect-model")
            })
    }
}

pub fn model_preset(agent: &str, model: &ModelOption) -> Preset {
    Preset {
        provider: agent.to_owned(),
        model: model.id.clone(),
        model_source: Some(model.source.clone()),
        ..Default::default()
    }
}

fn matches_choice(choice: &Preset, model: &ModelOption) -> bool {
    if choice.model.is_empty() {
        model.current
    } else {
        choice.model == model.id
            && choice
                .model_source
                .as_ref()
                .map_or(model.source.profile.is_none(), |source| {
                    source == &model.source
                })
    }
}

pub fn logo(provider: &str, model: &str, dark: bool) -> cpui::IconSource {
    if provider == "claude" {
        return agent::icon(provider, dark);
    }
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
            .unwrap_or(if provider == "antigravity" {
                provider
            } else {
                ""
            })
    };
    agent::icon(family, dark)
}

pub fn model_label(
    agent: &str,
    model: &str,
    source: Option<&helmr_protocol::ModelSource>,
) -> String {
    if let Some(source) = source {
        let key = &source.model_provider;
        if let Some(profile) = &source.profile {
            return format!("{agent} · {key} / {profile} · {model}");
        }
        return format!("{agent} · {key} · {model}");
    }
    format!("{agent} · {model}")
}

pub fn supplier(model: &ModelOption) -> String {
    let key = &model.source.model_provider;
    let mut name = model.provider_name.clone();
    if name != *key {
        name.push_str(&format!(" · {key}"));
    }
    if let Some(profile) = &model.source.profile {
        name.push_str(&format!(" · {profile}"));
    }
    name
}

pub fn list(ui: &mut Ui, catalog: Option<&Catalog>, choice: &mut Preset, search: &str) -> bool {
    let Some(catalog) = catalog else {
        ui.text(tr!("agent-config-unsupported"))
            .type_style(d::LABEL)
            .w_fill()
            .muted();
        return false;
    };
    if catalog.loading {
        d::spinner(ui, d::ICON, tr!("agent-config-loading"));
        return false;
    }
    if let Some(message) = &catalog.error {
        ui.text(message).type_style(d::LABEL).w_fill().muted();
        return false;
    }

    let dark = ui.theme().is_dark();
    let query = search.trim().to_lowercase();
    let mut any = false;
    let mut picked = false;
    for group in catalog.models.chunk_by(|a, b| a.source == b.source) {
        let title = supplier(&group[0]);
        let mut first = true;
        for model in group {
            if !query.is_empty()
                && !format!("{title} {} {}", model.name, model.id)
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            if first {
                if any {
                    ui.separator();
                }
                ui.row()
                    .w_fill()
                    .h(d::SMALL_CONTROL)
                    .px(space::XS)
                    .items_center()
                    .children(|ui| {
                        ui.text(&title)
                            .type_style(d::CAPTION)
                            .muted()
                            .w_fill()
                            .truncate();
                    });
                first = false;
                any = true;
            }
            let active = !choice.model.is_empty() && matches_choice(choice, model);
            let clicked = ui.key(
                (
                    &model.source.model_provider,
                    &model.source.profile,
                    &model.id,
                ),
                |ui| {
                    ui.menu_item(&model.name)
                        .icon(logo(&choice.provider, &model.id, dark))
                        .checked(active)
                        .aria_description(&model.id)
                        .clicked()
                },
            );
            if clicked {
                choice.model = model.id.clone();
                choice.model_source = Some(model.source.clone());
                picked = true;
            }
        }
    }
    if !any {
        ui.text(tr!("no-matching-models"))
            .type_style(d::LABEL)
            .muted();
    }
    picked
}

#[cfg(all(test, feature = "scenes"))]
#[test]
fn new_drafts_restore_compatible_choices_across_projects() {
    use helmr_protocol::{Capabilities, ModelControls};

    let preferred = ModelOption {
        id: "shared".into(),
        name: "Shared".into(),
        provider_name: "OpenAI".into(),
        source: ModelSource {
            model_provider: "openai".into(),
            profile: Some("work".into()),
        },
        current: false,
        controls: ModelControls {
            effort_levels: vec!["high".into()],
            service_tiers: vec!["fast".into()],
            ..Default::default()
        },
    };
    let mut fallback = preferred.clone();
    fallback.source.profile = None;
    fallback.controls = Default::default();
    let saved = RunSettings {
        effort: Some("high".into()),
        service_tier: Some("fast".into()),
        permission_mode: Some("danger-full-access".into()),
    };
    let mut prefs = Prefs::default();
    prefs.settings.chat.model = Some((
        "codex".into(),
        preferred.id.clone(),
        preferred.source.clone(),
    ));
    prefs.settings.chat.apply("codex", &saved);
    let restored = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    let mut m = Model::new(crate::client::Client::start(String::new(), || {}), restored);
    m.online = true;
    m.providers = vec!["pi".into(), "codex".into()];
    for agent in &m.providers {
        m.capabilities.insert(
            agent.clone(),
            Capabilities {
                model_pick: true,
                permission_modes: vec!["on-request".into(), "danger-full-access".into()],
                ..Default::default()
            },
        );
        m.catalogs.entry(agent.clone()).or_default().insert(
            "one".into(),
            Catalog {
                models: vec![fallback.clone()],
                ..Default::default()
            },
        );
    }

    m.prefs.folder = "one".into();
    m.ensure_draft();
    assert_eq!(m.choice().unwrap().provider, "pi");
    assert_eq!(
        m.composer_settings(m.composer_model()).unwrap(),
        RunSettings {
            permission_mode: Some("on-request".into()),
            ..Default::default()
        }
    );

    m.prefs.folder = "two".into();
    m.ensure_draft();
    assert!(m.choice().is_none());
    m.catalogs.get_mut("codex").unwrap().insert(
        "two".into(),
        Catalog {
            models: vec![fallback, preferred.clone()],
            ..Default::default()
        },
    );
    m.ensure_draft();
    assert_eq!(m.composer_model().unwrap().source, preferred.source);
    assert_eq!(m.composer_settings(m.composer_model()), Some(saved));
}
