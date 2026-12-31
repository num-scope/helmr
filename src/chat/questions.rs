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
struct Form {
    fields: HashMap<String, Answer>,
    delivery: Option<String>,
}

#[derive(Default)]
pub(crate) struct Answers {
    forms: HashMap<(String, String), Form>,
}

impl Answers {
    pub fn has_drafts(&self) -> bool {
        self.forms
            .values()
            .any(|form| form.delivery.is_none() && form.fields.values().any(Answer::filled))
    }

    pub fn clear(&mut self, session: &str, action: Option<&str>) {
        self.forms
            .retain(|(s, id), _| s != session || action.is_some_and(|k| k != id));
    }

    pub fn sync(&mut self, session: &str, timeline: &crate::state::Timeline) {
        self.settle(session, timeline);
        self.forms.retain(|(s, id), _| {
            s != session
                || timeline.items.iter().any(|i| {
                    &i.id == id && (i.state == State::Pending || i.kind == Kind::Assistant)
                })
        });
    }

    // A send receipt can precede Codex's acknowledgement or a queue withdrawal.
    pub fn submitted(
        &mut self,
        session: &str,
        id: String,
        receipt: &Value,
        view: Option<&crate::state::Timeline>,
    ) {
        let key = (session.to_owned(), id);
        if (receipt["steering"] == true || receipt["queued"] == true)
            && let Some(message) = receipt["item_id"].as_str()
            && let Some(form) = self.forms.get_mut(&key)
        {
            form.delivery = Some(message.into());
            if let Some(view) = view {
                self.settle(session, view);
            }
        } else {
            self.forms.remove(&key);
        }
    }

    pub fn settle(&mut self, session: &str, view: &crate::state::Timeline) {
        self.forms.retain(|(s, _), form| {
            if s == session
                && let Some(id) = &form.delivery
                && let Some(item) = view.items.iter().rev().find(|i| &i.id == id)
                && item.state != State::Streaming
            {
                if item.kind == Kind::User && item.state == State::Done {
                    return false;
                }
                form.delivery = None;
            }
            true
        });
    }

    pub fn payload(&self, item: &Item) -> Option<Value> {
        let fields = &self
            .forms
            .get(&(item.session.clone(), item.id.clone()))?
            .fields;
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

    pub fn reply(&self, item: &Item) -> Option<String> {
        let form = self.forms.get(&(item.session.clone(), item.id.clone()))?;
        if form.delivery.is_some() {
            return None;
        }
        let mut parts = Vec::new();
        for q in item.meta["questions"].as_array()? {
            let answer = form.fields.get(q["id"].as_str()?).filter(|a| a.filled())?;
            let prompt = q["question"].as_str()?.replace('\n', "\n> ");
            // A blank line ends the Markdown blockquote before the answer.
            parts.push(format!(
                "> {prompt}\n\n{}",
                answer.values().collect::<Vec<_>>().join("\n")
            ));
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    pub(super) fn form(&mut self, ui: &mut Ui, item: &Item, disabled: bool) -> (usize, usize) {
        let Some(questions) = item.meta["questions"].as_array().filter(|q| !q.is_empty()) else {
            ui.text(tr!("request-expired")).muted();
            return (0, 0);
        };
        let form = self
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
                    let answer = form.fields.entry(id.into()).or_insert_with(|| Answer {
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

// Message replies have no request ID. Match only full sets of quoted prompts
// following a card, including older replies with no blank line after the quote.
type Pairs<'a> = Vec<(&'a str, &'a str)>;

fn pairs<'a>(item: &'a Item, text: &'a str) -> Option<Pairs<'a>> {
    let questions = item.meta["questions"].as_array()?;
    let mut rest = text.strip_prefix("> ")?;
    let mut result = Vec::new();
    for (i, q) in questions.iter().enumerate() {
        let prompt = q["question"].as_str()?;
        let body = rest
            .strip_prefix(&prompt.replace('\n', "\n> "))
            .or_else(|| rest.strip_prefix(prompt))?;
        let body = body
            .strip_prefix("\n\n")
            .or_else(|| body.strip_prefix('\n'))?;
        let answer = if let Some(next) = questions.get(i + 1) {
            let title = next["question"].as_str()?.split('\n').next()?;
            let boundary = body.find(&format!("\n\n> {title}\n"))?;
            rest = &body[boundary + "\n\n> ".len()..];
            &body[..boundary]
        } else {
            body
        };
        if answer.trim().is_empty() {
            return None;
        }
        result.push((prompt, answer));
    }
    Some(result)
}

#[derive(Default)]
pub(super) struct Replies<'a> {
    pub status: HashMap<&'a str, &'static str>,
    pub messages: HashMap<&'a str, (&'a str, Pairs<'a>)>,
}

pub(super) fn replies(view: &crate::state::Timeline) -> Replies<'_> {
    let mut replies = Replies::default();
    let mut open: HashMap<&str, Vec<&Item>> = HashMap::new();
    for item in &view.items {
        if item.kind == Kind::Assistant && item.state == State::Done {
            if let Some(first) = item.meta["questions"][0]["question"]
                .as_str()
                .and_then(|s| s.lines().next())
            {
                open.entry(first).or_default().push(item);
            }
        } else if item.kind == Kind::User
            && matches!(item.state, State::Done | State::Streaming)
            && let Some(first) = item.text.strip_prefix("> ").and_then(|s| s.lines().next())
            && let Some(cards) = open.get_mut(first)
            && let Some((index, answers)) = cards
                .iter()
                .enumerate()
                .rev()
                .find_map(|(i, card)| pairs(card, &item.text).map(|a| (i, a)))
        {
            let status = if item.state == State::Done {
                tr!("answered")
            } else {
                tr!("sending")
            };
            let card = cards.remove(index);
            replies.status.insert(&card.id, status);
            replies.messages.insert(&item.id, (&card.id, answers));
        }
    }
    for queued in &view.queue {
        if let Some(first) = queued
            .text
            .strip_prefix("> ")
            .and_then(|s| s.lines().next())
            && let Some(cards) = open.get_mut(first)
            && let Some(i) = cards
                .iter()
                .rposition(|card| pairs(card, &queued.text).is_some())
        {
            replies
                .status
                .insert(&cards.remove(i).id, tr!("answer-queued"));
        }
    }
    replies
}

pub(super) fn sent<'a>(
    ui: &mut Ui,
    parts: &Pairs<'a>,
    size: i32,
    media: &mut crate::media::Media,
) -> Option<&'a str> {
    let dark = ui.theme().is_dark();
    let mut clicked = None;
    for (i, &(prompt, answer)) in parts.iter().enumerate() {
        ui.key(i, |ui| {
            if i > 0 {
                ui.row().h(space::XS).children(|_| {});
            }
            if sent_quote(ui, prompt) {
                clicked = Some(prompt);
            }
            let body = ui.local((answer, dark), || {
                std::rc::Rc::new(Document::parse(answer, dark, true))
            });
            body.render(ui, size, media);
        });
    }
    clicked
}

pub(super) fn inline(
    ui: &mut Ui,
    answers: &mut Answers,
    item: &Item,
    mode: Option<SendMode>,
    status: Option<&str>,
    highlighted: Option<&str>,
) -> Option<tasks::Event> {
    if let Some(status) = status {
        let prompts = item.meta["questions"]
            .as_array()?
            .iter()
            .filter_map(|q| q["question"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        ui.row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                ui.text(status).type_style(d::CAPTION).muted();
                if let Some(prompt) = highlighted {
                    let color = ui.theme().accent.alpha(0.30);
                    ui.rich_text::<()>(|t| {
                        t.text(prompt).bg(color);
                    })
                    .text_size(d::LABEL.size)
                    .line_height(d::LABEL.line)
                    .w_fill();
                    return;
                }
                let preview = ui
                    .text(prompts.lines().next().unwrap_or_default())
                    .w_fill()
                    .truncate()
                    .type_style(d::LABEL)
                    .response();
                if preview.hovered() {
                    ui.tooltip(&preview, prompts);
                }
            });
        return None;
    }
    let t = ui.theme();
    ui.column()
        .w_fill()
        .p(space::MD)
        .gap(space::MD)
        .rounded(radius::PANEL)
        .bg(t.muted)
        .children(|ui| {
            let (filled, total) = answers.form(ui, item, mode.is_none());
            let mut label = if mode == Some(SendMode::Queue) {
                tr!("queue-answer")
            } else {
                tr!("submit-answer")
            }
            .to_owned();
            if total > 1 {
                label.push_str(&format!("  {filled}/{total}"));
            }
            ui.row().w_fill().justify_end().children(|ui| {
                task_button(
                    ui,
                    &label,
                    None,
                    mode.is_none() || total == 0 || filled != total,
                )
                .then(|| tasks::Event::Answer(item.clone(), ""))
            })
        })
}
