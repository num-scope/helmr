//! Configured choices belong to one host, agent and working directory.
use crate::{
    I, Model,
    bot::Preset,
    design::{self as d, Typography, space},
};
use cpui::Ui;
use helmr_protocol::{Command, ModelOption};

#[derive(Default)]
pub struct Catalog {
    pub loading: bool,
    pub models: Vec<ModelOption>,
    pub error: Option<String>,
}

impl Model {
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

    pub fn catalog(&self, agent: &str, cwd: &str) -> Option<&Catalog> {
        self.catalogs.get(agent)?.get(cwd)
    }

    pub fn is_favorite(&self, agent: &str, model: &ModelOption) -> bool {
        self.prefs
            .favorites
            .iter()
            .any(|(owner, id, source)| owner == agent && *id == model.id && *source == model.source)
    }

    pub fn first_model(&self) -> Option<Preset> {
        for agent in &self.providers {
            if !self.capabilities.get(agent).is_some_and(|c| c.model_pick)
                || !self.catalogs.contains_key(agent)
            {
                continue;
            }
            // Wait for earlier providers even if a later one answered first.
            let catalog = self.catalog(agent, &self.prefs.folder)?;
            if catalog.loading {
                return None;
            }
            if catalog.error.is_some() {
                continue;
            }
            // Match the first row when this agent is selected in the picker.
            if let Some(model) = catalog
                .models
                .iter()
                .min_by_key(|m| !self.is_favorite(agent, m))
            {
                return Some(model_preset(agent, model));
            }
        }
        None
    }

    pub fn request_models(&mut self, agent: &str, cwd: &str) {
        if !self.online
            || !self.catalogs.contains_key(agent)
            || self.catalog(agent, cwd).is_some_and(|c| c.loading)
        {
            return;
        }
        let sent = self.submit(Command::Models {
            provider: agent.into(),
            cwd: (!cwd.is_empty()).then(|| cwd.to_owned()),
        });
        if let Some(all) = self.catalogs.get_mut(agent) {
            all.insert(
                cwd.into(),
                Catalog {
                    loading: sent,
                    error: (!sent).then(|| "无法读取智能体配置".into()),
                    ..Default::default()
                },
            );
        }
    }

    pub fn draft_model(&self, choice: &Preset) -> Result<Option<&ModelOption>, &'static str> {
        if !choice.id.is_empty() {
            if !self.bots_enabled {
                return Err("此主机已停用机器人");
            }
            if !choice.folder.is_empty() && choice.folder != self.prefs.folder {
                return Err("工作目录已更改，请重新选择机器人");
            }
            let current = self.bots.iter().find(|b| b.id == choice.id);
            if choice.paused || current.is_some_and(|b| b.paused) {
                return Err("机器人已暂停");
            }
            if current.is_none_or(|b| b.revision != choice.revision) {
                return Err("机器人已更改或删除，请重新选择");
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
            return Err("此主机暂不支持读取智能体配置");
        }
        let Some(catalog) = self
            .catalog(&choice.provider, &self.prefs.folder)
            .filter(|c| !c.loading)
        else {
            return Err("正在读取智能体配置");
        };
        if catalog.error.is_some() {
            return Err("请检查智能体的模型配置");
        }
        catalog
            .models
            .iter()
            .find(|model| matches_choice(choice, model))
            .map(Some)
            .ok_or(if !choice.id.is_empty() {
                "请在机器人中重新选择模型"
            } else {
                "请选择当前配置中的模型"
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

pub fn list(
    ui: &mut Ui,
    catalog: Option<&Catalog>,
    choice: &mut Preset,
    search: Option<&str>,
) -> bool {
    let Some(catalog) = catalog else {
        ui.text("此主机暂不支持读取智能体配置")
            .type_style(d::LABEL)
            .w_fill()
            .muted();
        return false;
    };
    if catalog.loading {
        ui.spinner().aria_label("正在读取智能体配置");
        return false;
    }
    if let Some(message) = &catalog.error {
        ui.text(message).type_style(d::LABEL).w_fill().muted();
        return false;
    }

    let query = search.unwrap_or("").trim().to_lowercase();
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
            let active =
                matches_choice(choice, model) && (search.is_none() || !choice.model.is_empty());
            let glyph = if active { I::Check } else { I::Cpu };
            let clicked = ui.key(
                (
                    &model.source.model_provider,
                    &model.source.profile,
                    &model.id,
                ),
                |ui| {
                    let entry = ui.menu_item(&model.name);
                    let entry = if search.is_some() {
                        entry.icon(I::Cpu).checked(active)
                    } else {
                        entry.icon(glyph)
                    };
                    entry.aria_description(&model.id).clicked()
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
        ui.text("没有匹配的模型").type_style(d::LABEL).muted();
    }
    picked
}
