use super::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Answer {
    selected: Vec<String>,
    text: String,
}

impl Answer {
    fn filled(&self) -> bool {
        !self.selected.is_empty() || !self.text.trim().is_empty()
    }

    fn values(&self) -> impl Iterator<Item = &str> {
        self.selected
            .iter()
            .map(String::as_str)
            .chain((!self.text.trim().is_empty()).then_some(self.text.as_str()))
    }
}

#[derive(Default)]
pub(crate) struct Answers {
    forms: HashMap<(String, String), HashMap<String, Answer>>,
}

impl Answers {
    pub fn has_drafts(&self) -> bool {
        self.forms
            .values()
            .any(|fields| fields.values().any(Answer::filled))
    }

    pub fn clear(&mut self, session: &str, action: Option<&str>) {
        self.forms
            .retain(|(s, id), _| s != session || action.is_some_and(|k| k != id));
    }

    pub fn sync(&mut self, session: &str, timeline: &crate::state::Timeline) {
        self.forms.retain(|(s, id), _| {
            s != session
                || timeline.items.iter().any(|i| {
                    &i.id == id && (i.state == State::Pending || i.kind == Kind::Assistant)
                })
        });
    }

    pub fn payload(&self, item: &Item) -> Option<Value> {
        let fields = self.forms.get(&(item.session.clone(), item.id.clone()))?;
        let questions = item.meta["questions"].as_array()?;
        let mut answers = serde_json::Map::new();
        for q in questions {
            let key = q["id"].as_str()?;
            let answer = fields.get(key).filter(|a| a.filled())?;
            answers.insert(
                key.into(),
                json!({"answers":answer.values().collect::<Vec<_>>()}),
            );
        }
        (!answers.is_empty() && answers.len() == questions.len()).then(|| answers.into())
    }

    pub(super) fn form(&mut self, ui: &mut Ui, item: &Item, disabled: bool) -> (usize, usize) {
        let Some(questions) = item.meta["questions"].as_array().filter(|q| !q.is_empty()) else {
            ui.text(tr!("request-expired")).muted();
            return (0, 0);
        };
        let fields = self
            .forms
            .entry((item.session.clone(), item.id.clone()))
            .or_default();
        let mut filled = 0;
        ui.column()
            .w_fill()
            .gap(space::LG)
            .disabled(disabled)
            .children(|ui| {
                for q in questions {
                    let Some(id) = q["id"].as_str() else {
                        continue;
                    };
                    let answer = fields.entry(id.into()).or_insert_with(|| Answer {
                        text: q["prefill"].as_str().unwrap_or_default().into(),
                        ..Default::default()
                    });
                    ui.key(id, |ui| {
                        ui.column().w_fill().gap(space::SM).children(|ui| {
                            field(ui, q, answer);
                        });
                    });
                    filled += usize::from(answer.filled());
                }
            });
        (filled, questions.len())
    }
}

fn field(ui: &mut Ui, question: &Value, answer: &mut Answer) {
    if let Some(header) = question["header"].as_str().filter(|s| !s.is_empty()) {
        ui.text(header).w_fill().type_style(d::CAPTION).muted();
    }
    let prompt = question["question"]
        .as_str()
        .unwrap_or(tr!("enter-an-answer"));
    ui.text(prompt).font_medium().w_fill().selectable();
    let multi = question["multiSelect"] == true;
    let options = question["options"]
        .as_array()
        .filter(|opts| !opts.is_empty());
    for opt in options.into_iter().flatten() {
        let Some(label) = opt["label"].as_str() else {
            continue;
        };
        // The built-in control labels are single-line. Wrap the entire option in
        // a clickable row so long labels and descriptions fit narrow task cards.
        let selected = answer.selected.iter().any(|s| s == label);
        let (changed, row) = ui.row().w_fill().children_with_response(|ui| {
            let changed = if multi {
                let mut checked = selected;
                ui.checkbox(&mut checked, "").aria_label(label).changed()
            } else {
                ui.radio(&mut answer.selected, vec![label.to_owned()], "")
                    .aria_label(label)
                    .changed()
            };
            ui.column().w_fill().gap(space::XS).children(|ui| {
                ui.text(label).w_fill();
                if let Some(description) = opt["description"].as_str().filter(|s| !s.is_empty()) {
                    ui.text(description).w_fill().type_style(d::CAPTION).muted();
                }
            });
            changed
        });
        if changed || row.clicked() {
            if multi {
                if selected {
                    answer.selected.retain(|s| s != label);
                } else {
                    answer.selected.push(label.into());
                }
            } else {
                answer.selected = vec![label.into()];
                answer.text.clear();
            }
        }
        if answer.selected.iter().any(|s| s == label)
            && let Some(preview) = opt["preview"].as_str().filter(|s| !s.is_empty())
        {
            ui.text(preview)
                .ml(space::XL)
                .w_fill()
                .mono()
                .type_style(d::LABEL)
                .selectable();
        }
    }
    if options.is_none() || question["isOther"] != false {
        let placeholder = question["placeholder"].as_str().unwrap_or_else(|| {
            if options.is_some() {
                tr!("custom-answer")
            } else {
                tr!("type-an-answer")
            }
        });
        let mut input = ui
            .text_input(&mut answer.text)
            .aria_label(prompt)
            .w_fill()
            .placeholder(placeholder);
        if question["isSecret"] == true {
            input = input.password();
        } else if question["multiline"] == true {
            input = input.multiline(4);
        }
        if input.changed() && !multi {
            answer.selected.clear();
        }
    }
}

pub(super) fn history(ui: &mut Ui, item: &Item) {
    let done = item.state == State::Done;
    ui.column().w_fill().gap(space::SM).children(|ui| {
        ui.text(if done {
            tr!("answered")
        } else {
            tr!("request-expired")
        })
        .type_style(d::CAPTION)
        .muted();
        for q in item.meta["questions"].as_array().into_iter().flatten() {
            let Some(prompt) = q["question"].as_str() else {
                continue;
            };
            ui.text(prompt).w_fill().font_medium().selectable();
            if !done {
                continue;
            }
            if q["isSecret"] == true {
                ui.text(tr!("answer-hidden")).muted();
            } else if let Some(id) = q["id"].as_str() {
                for value in item.meta["answers"][id]["answers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    ui.text(value).w_fill().selectable();
                }
            }
        }
    });
}

// Message questions have no pending server request. Let the user review the
// reply in the composer and choose when to send it.
pub(super) fn inline(
    ui: &mut Ui,
    answers: &mut Answers,
    item: &Item,
    disabled: bool,
) -> Option<tasks::Event> {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .p(space::MD)
        .gap(space::MD)
        .rounded(radius::PANEL)
        .bg(t.muted)
        .children(|ui| {
            let (filled, total) = answers.form(ui, item, disabled);
            if !ui
                .button(tr!("draft-answer"))
                .outline()
                .disabled(disabled || total == 0 || filled != total)
                .clicked()
            {
                return None;
            }
            let fields = answers
                .forms
                .remove(&(item.session.clone(), item.id.clone()))?;
            let mut lines = vec![];
            for q in item.meta["questions"].as_array()? {
                let answer = fields.get(q["id"].as_str()?)?;
                lines.push(format!(
                    "> {}\n{}",
                    q["question"].as_str()?,
                    answer.values().collect::<Vec<_>>().join("\n")
                ));
            }
            Some(tasks::Event::Draft(
                item.session.clone(),
                lines.join("\n\n"),
            ))
        })
}
