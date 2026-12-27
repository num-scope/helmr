//! A read-only CPUi sketch. No DOM, scripts, CSS, navigation or external resources.
use crate::{
    I,
    design::{self as d, Typography, radius, space},
};
use cpui::Ui;
use html5gum::{Token, Tokenizer};

#[derive(Default)]
pub(crate) struct Prototype(Vec<Node>);
#[derive(Default)]
struct Node {
    tag: String,
    label: String,
    children: Vec<Node>,
}

impl Prototype {
    pub(crate) fn parse(source: &str) -> Self {
        let mut stack = vec![Node::default()];
        let mut skip = None::<String>;
        for token in Tokenizer::new(source).flatten().take(2048) {
            match token {
                Token::StartTag(tag) if skip.is_none() => {
                    let name = String::from_utf8_lossy(&tag.name).into_owned();
                    let attr = |key: &str| {
                        tag.attributes
                            .iter()
                            .find(|(k, _)| &k[..] == key.as_bytes())
                            .map(|(_, v)| String::from_utf8_lossy(v).into_owned())
                    };
                    if matches!(
                        name.as_str(),
                        "style"
                            | "head"
                            | "script"
                            | "template"
                            | "iframe"
                            | "object"
                            | "noscript"
                            | "svg"
                            | "canvas"
                            | "video"
                            | "audio"
                    ) {
                        if !tag.self_closing {
                            skip = Some(name);
                        }
                        continue;
                    }
                    if matches!(
                        name.as_str(),
                        "meta"
                            | "link"
                            | "source"
                            | "base"
                            | "area"
                            | "embed"
                            | "wbr"
                            | "param"
                            | "col"
                    ) || attr("type").as_deref() == Some("hidden")
                    {
                        continue;
                    }
                    let label = match name.as_str() {
                        "input" | "textarea" => attr("placeholder").unwrap_or_default(),
                        "img" => attr("alt").unwrap_or_else(|| "图片".into()),
                        _ => String::new(),
                    };
                    let terminal =
                        tag.self_closing || matches!(name.as_str(), "br" | "hr" | "input" | "img");
                    stack.push(Node {
                        tag: name,
                        label,
                        children: Vec::new(),
                    });
                    if terminal {
                        close(&mut stack);
                    }
                    if stack.len() > 24 {
                        break;
                    }
                }
                Token::EndTag(tag) => {
                    let name = String::from_utf8_lossy(&tag.name);
                    if let Some(ignored) = &skip {
                        if ignored == &name {
                            skip = None;
                        }
                    } else if let Some(pos) = stack.iter().rposition(|n| n.tag == name)
                        && pos != 0
                    {
                        while stack.len() > pos {
                            close(&mut stack);
                        }
                    }
                }
                Token::String(value) if skip.is_none() => {
                    let label = String::from_utf8_lossy(&value)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !label.is_empty() {
                        stack.last_mut().unwrap().children.push(Node {
                            label,
                            ..Default::default()
                        });
                    }
                }
                _ => {}
            }
        }
        while stack.len() > 1 {
            close(&mut stack);
        }
        Self(stack.pop().unwrap().children)
    }
    pub(crate) fn show(&self, ui: &mut Ui) {
        let t = ui.theme();
        ui.column()
            .w_fill()
            .rounded(radius::ROW)
            .bg(t.background)
            .border(1, t.border)
            .p(space::LG)
            .gap(space::MD)
            .children(|ui| {
                if self.0.is_empty() {
                    ui.text("没有可预览的静态内容").muted().type_style(d::LABEL);
                }
                for item in &self.0 {
                    item.show(ui);
                }
            });
    }
}

fn close(stack: &mut Vec<Node>) {
    let child = stack.pop().unwrap();
    stack.last_mut().unwrap().children.push(child);
}
impl Node {
    fn text(&self) -> String {
        let mut pieces = vec![];
        if !self.label.is_empty() {
            pieces.push(self.label.clone());
        }
        pieces.extend(self.children.iter().map(Node::text));
        pieces.join(" ")
    }
    fn show(&self, ui: &mut Ui) {
        let t = ui.theme();
        match self.tag.as_str() {
            "section" | "article" | "form" | "fieldset" | "aside" => {
                ui.column()
                    .w_fill()
                    .border(1, t.border)
                    .rounded(radius::PANEL)
                    .p(space::MD)
                    .gap(space::SM)
                    .children(|ui| {
                        for child in &self.children {
                            child.show(ui);
                        }
                    });
            }
            "hr" => {
                ui.separator();
            }
            "br" => {
                ui.row().h(space::XS).children(|_| {});
            }
            "button" => {
                ui.row()
                    .bg(t.foreground)
                    .rounded(radius::ROW)
                    .px(space::MD)
                    .py(space::SM)
                    .children(|ui| {
                        ui.text(self.text())
                            .type_style(d::LABEL)
                            .font_semibold()
                            .text_color(t.background)
                            .truncate();
                    });
            }
            "input" | "textarea" | "select" | "img" => {
                ui.row()
                    .w_fill()
                    .items_center()
                    .border(1, t.border_strong)
                    .rounded(radius::ROW)
                    .px(space::MD)
                    .py(space::SM)
                    .gap(space::SM)
                    .children(|ui| {
                        if self.tag == "img" {
                            ui.icon(I::Image).size(d::ICON);
                        }
                        ui.text(self.text())
                            .muted()
                            .type_style(d::LABEL)
                            .w_fill()
                            .truncate();
                    });
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "strong" | "b" | "th" => {
                let style = match self.tag.as_str() {
                    "h1" => d::DISPLAY,
                    "h2" => d::TITLE,
                    "strong" | "b" | "th" => d::CONTROL,
                    _ => d::SECTION,
                };
                ui.text(self.text())
                    .w_fill()
                    .type_style(style)
                    .font_semibold();
            }
            "nav" | "tr" if self.children.len() <= 6 => {
                ui.row().w_fill().gap(space::SM).children(|ui| {
                    for child in &self.children {
                        ui.text(child.text()).type_style(d::LABEL).w_fill();
                    }
                });
            }
            "li" => {
                ui.text(format!("•  {}", self.text()))
                    .w_fill()
                    .type_style(d::BODY);
            }
            "a" => {
                ui.text(self.text())
                    .w_fill()
                    .text_color(t.accent)
                    .type_style(d::CONTROL);
            }
            "" | "p" | "label" | "span" | "code" | "pre" => {
                ui.text(self.text()).w_fill().type_style(d::BODY);
            }
            _ => {
                for child in &self.children {
                    child.show(ui);
                }
            }
        }
    }
}
