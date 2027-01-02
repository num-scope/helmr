mod code;
mod links;
pub(crate) mod patch;
pub(crate) mod selection;
pub(crate) mod visual;
use crate::design::{self as d, Typography, radius, space};
use crate::media::Media;
use code::code;
use cpui::{Align, Color, IconName as Icon, Ui};
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd,
};
use std::cell::OnceCell;
use std::sync::{Arc, LazyLock, OnceLock, mpsc};
use std::time::{Duration, Instant};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};

#[derive(Default, Clone)]
struct Span {
    text: String,
    appeared: Option<Duration>,
    code: bool,
    bold: bool,
    italic: bool,
    strike: bool,
    link: Option<String>,
    icon: Option<char>,
    color: Option<Color>,
    image: bool,
    formula: bool,
}

impl Span {
    fn source(&self) -> &str {
        match (&self.link, self.icon) {
            (Some(url), Some(_)) => url,
            _ => &self.text,
        }
    }
}

enum Block {
    Para {
        runs: Vec<Span>,
        heading: u8,
    },
    List(Vec<ListItem>),
    Code {
        lang: String,
        source: String,
        highlight: Option<Highlight>,
    },
    Table(Vec<Vec<Vec<Span>>>, Vec<Alignment>),
    Attachment {
        src: String,
        alt: String,
        image: bool,
    },
    Formula(String),
    Quote(Option<BlockQuoteKind>, Vec<Block>),
    Rule,
}

struct ListItem {
    marker: String,
    blocks: Vec<Block>,
}

const MAX_NESTING: usize = 8;

struct OpenList {
    next: Option<u64>,
    start: usize,
    items: Vec<ListItem>,
}

#[derive(Default)]
pub struct Document {
    blocks: Vec<Block>,
    stream: Option<Stream>,
}

struct Stream {
    text: String,
    checkpoint: (usize, usize),
    parsed: Instant,
    arrivals: Vec<(usize, Duration)>,
}

const TEXT_FADE: Duration = Duration::from_millis(680);
const MAX_SYNTAX_BYTES: usize = 32_000;

// Loading a grammar and compiling its patterns can take several frames. Draw
// selectable plain text immediately and add colors when the worker finishes.
type HighlightJob = Box<dyn FnOnce() + Send>;

struct Highlight<T = Vec<Span>> {
    dark: bool,
    colors: OnceCell<Arc<OnceLock<T>>>,
}

static HIGHLIGHTER: LazyLock<mpsc::SyncSender<HighlightJob>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::sync_channel::<HighlightJob>(16);
    let _ = std::thread::Builder::new()
        .name("helmr-syntax".into())
        .spawn(move || {
            for highlight in rx {
                highlight();
            }
        });
    tx
});

impl<T: Send + Sync + 'static> Highlight<T> {
    fn new(dark: bool) -> Self {
        Self {
            dark,
            colors: OnceCell::new(),
        }
    }

    fn get(&self, ui: &mut Ui, lang: &str, source: &str, format: fn(Vec<Span>) -> T) -> Option<&T> {
        if let Some(colors) = self.colors.get() {
            return colors.get();
        }
        if lang.is_empty()
            || source.is_empty()
            || (source.len() > MAX_SYNTAX_BYTES && !matches!(lang, "diff" | "patch"))
        {
            return None;
        }
        let colors = Arc::new(OnceLock::new());
        let target = Arc::downgrade(&colors);
        let (lang, source, dark) = (lang.to_owned(), source.to_owned(), self.dark);
        let wake = ui.waker();
        let job = Box::new(move || {
            if let Some(target) = target.upgrade() {
                let runs =
                    std::panic::catch_unwind(|| syntax(&lang, &source, dark)).unwrap_or_default();
                let _ = target.set(format(runs));
                wake.wake();
            }
        });
        if let Err(mpsc::TrySendError::Full(_)) = HIGHLIGHTER.try_send(job) {
            ui.request_repaint_after(Duration::from_millis(100));
            return None;
        }
        self.colors.get_or_init(|| colors).get()
    }
}

fn syntax(lang: &str, source: &str, dark: bool) -> Vec<Span> {
    if matches!(lang, "diff" | "patch") {
        return source
            .split_inclusive('\n')
            .map(|line| {
                let color = match line.as_bytes().first() {
                    Some(b'+') => Some(if dark { 0x85d9a4 } else { 0x11793b }),
                    Some(b'-') => Some(if dark { 0xff9c9c } else { 0xb42632 }),
                    Some(b'@') => Some(if dark { 0x96bdff } else { 0x145caf }),
                    _ => None,
                };
                Span {
                    text: line.into(),
                    color: color.map(Color::hex),
                    ..Default::default()
                }
            })
            .collect();
    }
    static THEMES: OnceLock<ThemeSet> = OnceLock::new();
    static SYNTAX: OnceLock<SyntaxSet> = OnceLock::new();
    let syntax = SYNTAX.get_or_init(SyntaxSet::load_defaults_newlines);
    let Some(kind) = syntax.find_syntax_by_token(lang) else {
        return vec![];
    };
    let set = THEMES.get_or_init(ThemeSet::load_defaults);
    let theme = &set.themes[if dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    }];
    let mut hl = HighlightLines::new(kind, theme);
    let mut runs = vec![];
    for line in source.split_inclusive('\n') {
        let Ok(pieces) = hl.highlight_line(line, syntax) else {
            return vec![];
        };
        for (style, text) in pieces {
            let c = style.foreground;
            runs.push(Span {
                text: text.into(),
                color: Some(Color::hex(u32::from_be_bytes([0, c.r, c.g, c.b]))),
                ..Default::default()
            });
        }
    }
    runs
}

impl Document {
    pub fn parse(text: &str, dark: bool, highlight: bool) -> Self {
        let mut doc = Self::default();
        doc.update(text, dark, highlight);
        doc
    }

    pub fn streaming(&self) -> bool {
        self.stream.is_some()
    }

    pub fn delay(&self) -> Duration {
        self.stream
            .as_ref()
            .filter(|s| s.text.len() > 4096)
            .map_or(Duration::ZERO, |s| {
                Duration::from_millis(40).saturating_sub(s.parsed.elapsed())
            })
    }

    fn update(&mut self, text: &str, dark: bool, highlight: bool) {
        self.update_at(text, dark, highlight, None);
    }

    pub fn update_at(
        &mut self,
        text: &str,
        dark: bool,
        highlight: bool,
        fade_at: Option<Duration>,
    ) {
        // Only reuse complete top-level blocks. Definitions may change earlier links.
        let initial = self.stream.is_none() && self.blocks.is_empty();
        let stream = self.stream.take().filter(|s| text.starts_with(&s.text));
        let (start, keep) = stream
            .as_ref()
            .filter(|_| !highlight && !text.contains("]:"))
            .map_or((0, 0), |s| s.checkpoint);
        self.blocks.truncate(keep);
        let (mut previous, mut arrivals) = stream.map(|s| (s.text, s.arrivals)).unwrap_or_default();
        // Source offsets survive reparsing when Markdown delimiters close.
        if let Some(now) = fade_at {
            arrivals.retain(|&(_, at)| now.saturating_sub(at) < TEXT_FADE);
            if (initial || !previous.is_empty()) && text.len() > previous.len() {
                arrivals.push((previous.len(), now));
            }
        } else {
            arrivals.clear();
        }
        let (offset, count) = self.append(&text[start..], dark, highlight, start, &arrivals);
        if !highlight {
            previous.truncate(start);
            previous.push_str(&text[start..]);
            self.stream = Some(Stream {
                text: previous,
                checkpoint: (start + offset, count),
                parsed: Instant::now(),
                arrivals,
            });
        }
    }

    fn append(
        &mut self,
        text: &str,
        dark: bool,
        highlight: bool,
        start: usize,
        arrivals: &[(usize, Duration)],
    ) -> (usize, usize) {
        let first = start == 0;
        let mut checkpoint = (0, self.blocks.len());
        let prefix = text
            .trim_start()
            .get(..15)
            .unwrap_or(text.trim_start())
            .to_ascii_lowercase();
        let svg = prefix.starts_with("<svg ")
            || prefix.starts_with("<svg>")
            || prefix.starts_with("<svg\n");
        if first
            && (svg
                || prefix.starts_with("<!doctype html")
                || prefix.starts_with("<html>")
                || prefix.starts_with("<html "))
        {
            let lang = if svg { "svg" } else { "html" };
            self.blocks.push(Block::Code {
                lang: lang.into(),
                source: text.to_owned(),
                highlight: highlight.then(|| Highlight::new(dark)),
            });
            return checkpoint;
        }
        let blocks = &mut self.blocks;
        let mut runs = Vec::new();
        let mut style = Span::default();
        let mut stack = Vec::new();
        let mut alignments = Vec::new();
        let mut image = None::<(String, String)>;
        let mut heading = 0;
        let mut quotes = Vec::new();
        let mut depth = 0usize;
        let mut lists: Vec<OpenList> = vec![];
        let mut table: Vec<Vec<Vec<Span>>> = vec![];
        let mut language = None;
        let mut source = String::new();
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_GFM
            | Options::ENABLE_MATH;
        let normalized = math_delimiters(text, options);
        let events = Parser::new_ext(normalized.as_deref().unwrap_or(text), options);
        // A URL can span adjacent text events, e.g. around underscores and '&'.
        for (event, range) in
            pulldown_cmark::utils::TextMergeWithOffset::new(events.into_offset_iter())
        {
            if !highlight
                && depth == 0
                && matches!(event, Event::Start(_))
                && (text[..range.start].ends_with("\n\n")
                    || text[..range.start].ends_with("\r\n\r\n"))
            {
                checkpoint = (range.start, blocks.len());
            }
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth = depth.saturating_sub(1),
                _ => {}
            }
            macro_rules! flush {
                () => {
                    if runs.len() == 1
                        && is_file_link(&runs[0])
                        && heading == 0
                        && quotes.is_empty()
                        && lists.is_empty()
                    {
                        let span: Span = runs.pop().unwrap();
                        blocks.push(Block::Attachment {
                            src: span.link.unwrap(),
                            alt: span.text,
                            image: false,
                        });
                    } else if !runs.is_empty() {
                        blocks.push(Block::Para {
                            runs: std::mem::take(&mut runs),
                            heading,
                        });
                    }
                };
            }
            if let Some((src, alt)) = image.as_mut() {
                match event {
                    Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                    Event::End(TagEnd::Image) => {
                        if !table.is_empty() {
                            runs.push(Span {
                                text: if alt.is_empty() {
                                    tr!("image").into()
                                } else {
                                    alt.clone()
                                },
                                link: Some(src.clone()),
                                image: true,
                                ..Default::default()
                            });
                        } else {
                            flush!();
                            blocks.push(Block::Attachment {
                                src: std::mem::take(src),
                                alt: std::mem::take(alt),
                                image: true,
                            });
                        }
                        image = None;
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        flush!();
                        heading = level as u8;
                    }
                    Tag::BlockQuote(kind) => {
                        flush!();
                        quotes.push((kind, blocks.len()));
                    }
                    Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } => {
                        stack.push(style.clone());
                        match tag {
                            Tag::Strong => style.bold = true,
                            Tag::Emphasis => style.italic = true,
                            Tag::Strikethrough => style.strike = true,
                            Tag::Link { dest_url, .. } => style.link = Some(dest_url.into_string()),
                            _ => unreachable!(),
                        }
                    }
                    Tag::Image { dest_url, .. } => {
                        image = Some((dest_url.into_string(), String::new()))
                    }
                    Tag::Table(align) => {
                        flush!();
                        alignments = align;
                    }
                    Tag::HtmlBlock => {
                        flush!();
                        language = Some("html".into());
                    }
                    Tag::FootnoteDefinition(label) => {
                        flush!();
                        runs.push(Span {
                            text: format!("[{label}] "),
                            bold: true,
                            ..Default::default()
                        });
                    }
                    Tag::List(next) => {
                        flush!();
                        lists.push(OpenList {
                            next,
                            start: blocks.len(),
                            items: Vec::new(),
                        });
                    }
                    Tag::Item => {
                        let inline = lists.len() + quotes.len() > MAX_NESTING;
                        let Some(list) = lists.last_mut() else {
                            continue;
                        };
                        list.start = blocks.len();
                        let marker = if let Some(n) = &mut list.next {
                            let label = format!("{n}.");
                            *n += 1;
                            label
                        } else {
                            "•".into()
                        };
                        if inline {
                            // Keep the marker without adding more layout depth.
                            runs.push(Span {
                                text: format!("{marker} "),
                                ..Span::default()
                            });
                        } else {
                            list.items.push(ListItem {
                                marker,
                                blocks: vec![],
                            });
                        }
                    }
                    Tag::CodeBlock(kind) => {
                        flush!();
                        language = Some(match kind {
                            CodeBlockKind::Indented => String::new(),
                            CodeBlockKind::Fenced(s) => {
                                s.split_whitespace().next().unwrap_or("").to_owned()
                            }
                        });
                    }
                    Tag::TableHead | Tag::TableRow => table.push(vec![]),
                    _ => {}
                },
                Event::End(tag) => match tag {
                    TagEnd::Paragraph => {
                        flush!();
                    }
                    TagEnd::Item => {
                        flush!();
                        if let Some(list) = lists.last_mut()
                            && let Some(item) = list.items.last_mut()
                        {
                            item.blocks = blocks.split_off(list.start);
                        }
                    }
                    TagEnd::Heading(_) => {
                        flush!();
                        heading = 0;
                    }
                    TagEnd::BlockQuote(_) => {
                        flush!();
                        if let Some((kind, start)) = quotes.pop()
                            && quotes.len() + lists.len() < MAX_NESTING
                        {
                            let children = blocks.split_off(start);
                            blocks.push(Block::Quote(kind, children));
                        }
                    }
                    TagEnd::List(_) => {
                        flush!();
                        if let Some(list) = lists.pop()
                            && !list.items.is_empty()
                        {
                            blocks.push(Block::List(list.items));
                        }
                    }
                    TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link => {
                        style = stack.pop().unwrap_or_default()
                    }
                    TagEnd::CodeBlock | TagEnd::HtmlBlock => {
                        let mut lang = language.take().unwrap_or_default();
                        if lang == "html" && source.trim_start().starts_with("<svg") {
                            lang = "svg".into();
                        }
                        blocks.push(Block::Code {
                            lang,
                            source: std::mem::take(&mut source),
                            highlight: highlight.then(|| Highlight::new(dark)),
                        });
                    }
                    TagEnd::TableCell => {
                        if let Some(row) = table.last_mut() {
                            row.push(std::mem::take(&mut runs));
                        }
                    }
                    TagEnd::Table => blocks.push(Block::Table(
                        std::mem::take(&mut table),
                        std::mem::take(&mut alignments),
                    )),
                    _ => {}
                },
                Event::Text(s) | Event::Html(s) if language.is_some() => source.push_str(&s),
                Event::Text(s)
                    if !arrivals.is_empty()
                        && style.link.is_none()
                        && !s.contains("http")
                        && text.get(range.clone()) == Some(s.as_ref()) =>
                {
                    let base = start + range.start;
                    let mut from = 0;
                    let mut appeared = None;
                    for &(offset, at) in arrivals {
                        let cut = offset.saturating_sub(base);
                        if cut >= s.len() {
                            break;
                        }
                        if cut > from {
                            // A streaming chunk may continue an emoji or a combining mark.
                            let mut cursor =
                                unicode_segmentation::GraphemeCursor::new(cut, s.len(), true);
                            if !cursor.is_boundary(&s, 0).unwrap_or(false) {
                                continue;
                            }
                            runs.push(Span {
                                text: s[from..cut].into(),
                                appeared,
                                ..style.clone()
                            });
                            from = cut;
                        }
                        appeared = Some(at);
                    }
                    runs.push(Span {
                        text: s[from..].into(),
                        appeared,
                        ..style.clone()
                    });
                }
                Event::Text(s) => push_text(&mut runs, &s, &style),
                Event::InlineHtml(s) if matches!(s.as_ref(), "<br>" | "<br/>" | "<br />") => runs
                    .push(Span {
                        text: "\n".into(),
                        ..style.clone()
                    }),
                Event::Html(s) | Event::InlineHtml(s) => runs.push(Span {
                    text: s.into_string(),
                    ..style.clone()
                }),
                Event::FootnoteReference(label) => runs.push(Span {
                    text: format!("[{label}]"),
                    bold: true,
                    ..style.clone()
                }),
                Event::DisplayMath(s) if table.is_empty() => {
                    flush!();
                    blocks.push(Block::Formula(s.into_string()));
                }
                Event::InlineMath(s) | Event::DisplayMath(s) => runs.push(Span {
                    text: s.into_string(),
                    formula: true,
                    ..style.clone()
                }),
                Event::Code(s) => runs.push(Span {
                    link: style
                        .link
                        .clone()
                        .or_else(|| crate::media::code_location(&s).then(|| s.to_string())),
                    text: s.into_string(),
                    code: true,
                    ..style.clone()
                }),
                Event::SoftBreak | Event::HardBreak => runs.push(Span {
                    text: "\n".into(),
                    ..style.clone()
                }),
                Event::TaskListMarker(b) => {
                    let marker = if b { "☑" } else { "☐" };
                    if let Some(item) = lists.last_mut().and_then(|list| list.items.last_mut()) {
                        item.marker = marker.into();
                    } else if let Some(prefix) = runs.first_mut() {
                        prefix.text = format!("{marker} ");
                    }
                }
                Event::Rule => {
                    flush!();
                    blocks.push(Block::Rule);
                }
            }
        }
        if !runs.is_empty() {
            blocks.push(Block::Para { runs, heading });
        }
        checkpoint
    }

    // Model::outgoing_text appends the selection as a separate, explicitly prefixed block.
    pub fn take_composer_quote(&mut self, text: &str) -> Option<String> {
        if !matches!(self.blocks.last(), Some(Block::Quote(None, _))) {
            return None;
        }
        let tail = text.rsplit_once("\n\n").map_or(text, |(_, tail)| tail);
        let quote = tail.strip_prefix("> ")?;
        if !quote.lines().skip(1).all(|line| line.starts_with("> ")) {
            return None;
        }
        let quote = quote.replace("\n> ", "\n");
        if quote.trim().is_empty() {
            return None;
        }
        self.blocks.pop();
        Some(quote)
    }

    pub(crate) fn contains_quote(text: &str, user: bool, quote: &str) -> bool {
        fn matches(blocks: &[Block], quote: &str) -> bool {
            let contains = |runs: &[Span]| {
                runs.iter()
                    .map(Span::display)
                    .collect::<String>()
                    .contains(quote)
            };
            blocks.iter().any(|block| match block {
                Block::Para { runs, .. } => contains(runs),
                Block::Code { source, .. } => source.contains(quote),
                Block::List(items) => items.iter().any(|i| matches(&i.blocks, quote)),
                Block::Quote(_, children) => matches(children, quote),
                Block::Table(rows, _) => rows.iter().flatten().any(|cell| contains(cell)),
                _ => false,
            })
        }
        let mut doc = Self::parse(text, false, false);
        if user {
            doc.take_composer_quote(text);
        }
        matches(&doc.blocks, quote)
    }

    pub fn render(&self, ui: &mut Ui, body_size: i32, media: &mut Media) {
        if !self.blocks.is_empty() {
            Self::render_blocks(ui, &self.blocks, body_size, media, self.streaming(), false);
        }
    }

    fn render_blocks(
        ui: &mut Ui,
        blocks: &[Block],
        body_size: i32,
        media: &mut Media,
        streaming: bool,
        in_item: bool,
    ) {
        let t = ui.theme();
        let delta = body_size - d::BODY.size;
        let scale = |style: d::TypeStyle| d::TypeStyle {
            size: style.size + delta,
            line: style.line + delta * 5 / 3,
        };
        let body = scale(d::TypeStyle {
            size: d::BODY.size,
            line: 24,
        });
        let paragraph = body.line / 2;
        let related = body.line / 3;
        ui.column().w_fill().gap(0).children(|ui| {
            for (i, block) in blocks.iter().enumerate() {
                if i > 0 {
                    let gap = match (&blocks[i - 1], block) {
                        (Block::Para { heading: 1.., .. }, _) => related,
                        (_, Block::Para { heading: 1..=2, .. }) => body.line,
                        (_, Block::Para { heading: 3.., .. }) => paragraph + related,
                        (Block::Rule, _) | (_, Block::Rule) => paragraph + space::XS,
                        (_, Block::List(_)) if in_item => related / 2,
                        (Block::Para { .. }, Block::List(_)) => related,
                        (Block::Formula(_), _) | (_, Block::Formula(_)) => related,
                        _ if in_item => related,
                        _ => paragraph,
                    };
                    ui.row().h(gap).children(|_| {});
                }
                let streaming = streaming && i + 1 == blocks.len();
                ui.key(i, |ui| match block {
                    Block::Rule => {
                        ui.separator();
                    }
                    Block::Para { runs, heading } => {
                        let style = match heading {
                            1 => scale(d::TypeStyle { size: 22, line: 32 }),
                            2 => scale(d::TypeStyle { size: 18, line: 28 }),
                            3 => scale(d::TypeStyle { size: 16, line: 26 }),
                            4 => scale(d::TypeStyle { size: 15, line: 24 }),
                            6 => scale(d::LABEL),
                            _ => body,
                        };
                        rich(ui, runs, style, *heading > 0, Align::Start, media);
                    }
                    Block::List(items) => {
                        // Share a text edge across all markers, widening only for long numbers.
                        let font = cpui::Font::new(d::CHAT_FONT, body_size as f32);
                        let width = items
                            .iter()
                            .filter(|item| item.marker.ends_with('.'))
                            .map(|item| ui.font_system().measure(font, &item.marker).ceil() as i32)
                            .fold(body_size * 2 - space::SM, i32::max);
                        for (n, item) in items.iter().enumerate() {
                            let before = if n == 0 {
                                0
                            } else if items[n - 1].blocks.len() > 1 {
                                related
                            } else if in_item {
                                related / 2
                            } else {
                                paragraph / 2
                            };
                            ui.key(n, |ui| {
                                ui.row()
                                    .w_fill()
                                    .items_start()
                                    .gap(space::SM)
                                    .pt(before)
                                    .children(|ui| {
                                        list_marker(ui, &item.marker, width, body);
                                        Self::render_blocks(
                                            ui,
                                            &item.blocks,
                                            body_size,
                                            media,
                                            streaming && n + 1 == items.len(),
                                            true,
                                        );
                                    });
                            });
                        }
                    }

                    Block::Quote(kind, children) => {
                        let (icon, title, ink) = match kind {
                            Some(BlockQuoteKind::Note) => (
                                Icon::Info,
                                tr!("note"),
                                Color::hex(if t.is_dark() { 0x80b7fa } else { 0x2268bd }),
                            ),
                            Some(BlockQuoteKind::Tip) => (
                                Icon::Lightbulb,
                                tr!("tip"),
                                Color::hex(if t.is_dark() { 0x75d2a1 } else { 0x147342 }),
                            ),
                            Some(BlockQuoteKind::Important) => {
                                (Icon::Alert, tr!("important"), t.accent)
                            }
                            Some(BlockQuoteKind::Warning) => {
                                (Icon::Warning, tr!("warning"), t.warning)
                            }
                            Some(BlockQuoteKind::Caution) => {
                                (Icon::Shield, tr!("caution"), t.danger)
                            }
                            None => (Icon::Info, "", t.border_strong),
                        };
                        let inset = if kind.is_some() {
                            space::MD
                        } else {
                            space::XXS
                        };
                        ui.row()
                            .w_fill()
                            .gap(if kind.is_some() {
                                space::MD
                            } else {
                                body_size * 2 - 3
                            })
                            .rounded(radius::ROW)
                            .bg(ink.alpha(if kind.is_some() { 0.075 } else { 0. }))
                            .children(|ui| {
                                ui.column()
                                    .w(3)
                                    .h_fill()
                                    .bg(ink)
                                    .rounded(space::XXS)
                                    .children(|_| {});
                                ui.column()
                                    .w_fill()
                                    .py(inset)
                                    .pr(inset)
                                    .gap(space::XS)
                                    .children(|ui| {
                                        if kind.is_some() {
                                            ui.row().items_center().gap(space::SM).children(|ui| {
                                                ui.icon(icon).size(d::ICON).text_color(ink);
                                                ui.text(title)
                                                    .type_style(scale(d::CONTROL))
                                                    .font_semibold()
                                                    .text_color(ink);
                                            });
                                        }
                                        Self::render_blocks(
                                            ui, children, body_size, media, streaming, false,
                                        );
                                    });
                            });
                    }
                    Block::Code {
                        source,
                        lang,
                        highlight,
                    } => code(
                        ui,
                        Code::Fence(lang, !streaming),
                        source,
                        highlight.as_ref(),
                        scale(d::CODE),
                        media,
                    ),
                    Block::Table(rows, alignments) => {
                        table(ui, rows, alignments, scale(d::BODY), media)
                    }
                    Block::Attachment { src, alt, image } => {
                        media.card(ui, src, alt, *image, false)
                    }
                    Block::Formula(formula) => {
                        ui.row()
                            .w_fill()
                            .justify_center()
                            .py(space::XS)
                            .children(|ui| {
                                formula_view(ui, formula, scale(d::SECTION), true);
                            });
                    }
                });
            }
        });
    }
}

// Only normalize matched Markdown escapes. Keeping byte lengths intact lets the
// streaming parser use the original message offsets for its checkpoints.
fn math_delimiters(text: &str, options: Options) -> Option<String> {
    if !(text.contains(r"\(") && text.contains(r"\)")
        || text.contains(r"\[") && text.contains(r"\]"))
    {
        return None;
    }
    let mut pending = None;
    let mut output = None;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Text(s) if range.start > 0 && text.as_bytes()[range.start - 1] == b'\\' => {
                let offset = range.start - 1;
                match (pending, s.as_bytes().first()) {
                    (None, Some(b'(')) => pending = Some((offset, b')')),
                    (None, Some(b'[')) => pending = Some((offset, b']')),
                    (Some((start, end)), Some(&close)) if end == close => {
                        let body = output.get_or_insert_with(|| text.to_string());
                        let (left, right) = if close == b')' {
                            ("${", "}$")
                        } else {
                            ("$$", "$$")
                        };
                        body.replace_range(start..start + 2, left);
                        body.replace_range(offset..offset + 2, right);
                        pending = None;
                    }
                    _ => {}
                }
            }
            Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::Heading(_)
                | TagEnd::TableCell
                | TagEnd::CodeBlock,
            ) => pending = None,
            _ => {}
        }
    }
    output
}

fn list_marker(ui: &mut Ui, marker: &str, width: i32, body: d::TypeStyle) {
    if !matches!(marker, "☑" | "☐") {
        ui.text(marker)
            .type_style(body)
            .w(width)
            .text_align(if marker == "•" {
                Align::Center
            } else {
                Align::End
            });
        return;
    }
    let t = ui.theme();
    let checked = marker == "☑";
    ui.row()
        .w(width)
        .h(body.line)
        .items_center()
        .justify_center()
        .children(|ui| {
            ui.row()
                .w(body.size)
                .h(body.size)
                .border(
                    1,
                    if checked {
                        t.accent
                    } else {
                        t.muted_foreground
                    },
                )
                .rounded(radius::SMALL)
                .items_center()
                .justify_center()
                .children(|ui| {
                    if checked {
                        ui.icon(Icon::Check)
                            .text_color(t.accent)
                            .size(body.size - 2);
                    }
                });
        });
}

fn rich(
    ui: &mut Ui,
    runs: &[Span],
    style: d::TypeStyle,
    strong: bool,
    align: Align,
    media: &mut Media,
) {
    let mut paragraph = |ui: &mut Ui, spans: &[Span], fill| {
        let label = selection::Label {
            style,
            strong,
            mono: false,
            align,
            fill,
        };
        if let Some(span) = label.show(ui, spans, "", &mut media.selection)
            && let Some(target) = &span.link
        {
            media.follow_markdown(ui, target, span.code, span.image);
        }
    };
    if runs.iter().any(|s| s.formula) {
        ui.flow()
            .items_center()
            .w_fill()
            .gap_y(space::XS)
            .children(|ui| {
                for chunk in runs.chunk_by(|a, b| !a.formula && !b.formula) {
                    if chunk[0].formula {
                        formula_view(ui, &chunk[0].text, style, false);
                    } else {
                        paragraph(ui, chunk, false);
                    }
                }
            });
    } else {
        paragraph(ui, runs, true);
    }
}

fn formula_view(ui: &mut Ui, source: &str, style: d::TypeStyle, display: bool) {
    let width = ui.available_width().max(1.);
    match visual::request(ui, visual::Kind::Math { display }, source, style.size) {
        visual::Preview::Ready(graphic) => {
            let scale = (width / graphic.width).min(1.);
            ui.image(&graphic.bitmap)
                .size(graphic.width * scale, graphic.height * scale)
                .alt(source);
        }
        visual::Preview::Pending => {
            d::spinner(ui, style.size, tr!("rendering-formula"));
        }
        visual::Preview::Unavailable => {
            ui.text(source).mono().type_style(style).selectable();
        }
    }
}

impl Span {
    fn display(&self) -> std::borrow::Cow<'_, str> {
        if self.image {
            format!("▧ {}", self.text).into()
        } else {
            self.text.as_str().into()
        }
    }
}

fn styled<'a>(
    ui: &mut Ui,
    runs: &'a [Span],
    label: selection::Label,
    mark: Option<&std::ops::Range<usize>>,
) -> (Option<&'a Span>, cpui::Response) {
    let selection::Label {
        style,
        strong,
        mono,
        align,
        fill,
    } = label;
    let theme = ui.theme();
    let now = ui.elapsed();
    let mut fading = false;
    let text = ui
        .rich_text(|t| {
            let mut offset = 0;
            for run in runs {
                let value = run.display();
                let mut draw = |s: &str, highlighted: bool| {
                    let mut r = if let Some(icon) = run.icon {
                        t.link(format_args!("{icon}\u{a0}{s}"), run)
                    } else if run.link.is_some() || run.image {
                        t.link(s, run)
                    } else if run.code {
                        t.code(s)
                    } else {
                        t.text(s)
                    };
                    if highlighted {
                        r = r.bg(theme.accent.alpha(0.30));
                    }
                    if mono || (run.code && run.link.is_some()) {
                        r = r.mono();
                    }
                    if strong || run.bold {
                        r = r.font_bold();
                    }
                    if run.italic {
                        r = r.italic();
                    }
                    if run.strike {
                        r = r.line_through();
                    }
                    if let Some(color) = run.color {
                        r.text_color(color);
                    } else if theme.motion > 0.
                        && let Some(at) = run.appeared
                    {
                        let age = now.saturating_sub(at);
                        if age < TEXT_FADE {
                            let progress = age.as_secs_f32() / TEXT_FADE.as_secs_f32();
                            r.text_color(theme.foreground.alpha(progress));
                            fading = true;
                        }
                    }
                };
                let end = offset + value.len();
                if let Some(range) = mark.filter(|r| r.start < end && r.end > offset) {
                    // Keep inline code padding and link icons on a single run.
                    if run.code || run.icon.is_some() {
                        draw(&value, true);
                    } else {
                        let start = range.start.saturating_sub(offset);
                        let stop = range.end.min(end) - offset;
                        if start > 0 {
                            draw(&value[..start], false);
                        }
                        draw(&value[start..stop], true);
                        if stop < value.len() {
                            draw(&value[stop..], false);
                        }
                    }
                } else {
                    draw(&value, false);
                }
                offset = end;
            }
        })
        .text_size(style.size)
        .text_align(align)
        .line_height(style.line)
        .selectable();
    let clicked = if fill { text.w_fill() } else { text }.key_with_response();
    if fading {
        ui.request_repaint_after(Duration::from_millis(16));
    }
    clicked
}

#[derive(Clone, Copy, Hash)]
pub enum Code<'a> {
    Fence(&'a str, bool),
    Arguments,
    Command,
    Output,
    Error,
}

pub fn literal(ui: &mut Ui, kind: Code<'_>, text: &str) {
    let dark = ui.theme().is_dark();
    let highlight = (!matches!(kind, Code::Output | Code::Error)).then(|| {
        ui.local((kind, text, dark), || {
            std::rc::Rc::new(Highlight::new(dark))
        })
    });
    code(
        ui,
        kind,
        text,
        highlight.as_deref(),
        d::CODE,
        &mut Media::default(),
    );
}

fn is_file_link(s: &Span) -> bool {
    !s.code
        && s.link.as_ref().is_some_and(|v| {
            let file = v
                .strip_prefix("file://")
                .unwrap_or(v)
                .split('#')
                .next()
                .unwrap_or("");
            !crate::media::http(file)
                && !file.contains("://")
                && !file.starts_with('#')
                && (file.starts_with('/')
                    || file.starts_with("./")
                    || file.starts_with("../")
                    || std::path::Path::new(file).extension().is_some())
        })
}

fn push_text(runs: &mut Vec<Span>, mut text: &str, style: &Span) {
    if style.link.as_deref() == Some(text) && crate::media::http(text) {
        runs.push(links::span(text, style));
        return;
    }
    if style.link.is_none() {
        while let Some(idx) = text.find("http") {
            let rest = &text[idx..];
            if idx > 0 {
                runs.push(Span {
                    text: text[..idx].into(),
                    ..style.clone()
                });
            }
            if !crate::media::http(rest) {
                runs.push(Span {
                    text: "http".into(),
                    ..style.clone()
                });
                text = &rest[4..];
                continue;
            }
            let target = rest
                .split(|c: char| c.is_whitespace() || "<>，。；、！？（）【】".contains(c))
                .next()
                .unwrap_or(rest)
                .trim_end_matches(['.', ',', ';', ':', '!', ')', ']', '?']);
            runs.push(links::span(target, style));
            text = &rest[target.len()..];
        }
    }
    if !text.is_empty() {
        runs.push(Span {
            text: text.into(),
            ..style.clone()
        });
    }
}

fn table(
    ui: &mut Ui,
    rows: &[Vec<Vec<Span>>],
    alignments: &[Alignment],
    style: d::TypeStyle,
    media: &mut Media,
) {
    let cols = alignments.len();
    if cols == 0 {
        return;
    }
    let t = ui.theme();
    let available = ui.available_width().max(1.) as i32;
    let mut widths = vec![72; cols];
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            let units = cell
                .iter()
                .flat_map(|s| s.text.chars())
                .take(80)
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<i32>();
            *w = (*w).max((units * style.size / 2 + space::XXL).min(260));
        }
    }
    let natural = widths.iter().sum::<i32>();
    let tools = d::SMALL_CONTROL + space::XS;
    let total = available.max((cols as i32 * 96).min(natural) + tools);
    let mut room = total - tools;
    let mut weight = natural;
    for w in &mut widths {
        let width = ((room as i64 * *w as i64) / weight as i64) as i32;
        room -= width;
        weight -= *w;
        *w = width;
    }
    ui.scroll().flex_row().w_fill().children(|ui| {
        ui.column().w(total).gap(0).children(|ui| {
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    let line = if i == 1 {
                        t.border
                    } else {
                        t.border.alpha(0.45)
                    };
                    ui.row().w_fill().h(1).bg(line).children(|_| {});
                }
                ui.row()
                    .w_fill()
                    .gap(0)
                    .items_center()
                    .py(if i == 0 {
                        space::XS
                    } else {
                        space::SM + space::XXS
                    })
                    .children(|ui| {
                        for (index, cell) in row.iter().take(cols).enumerate() {
                            let align = match alignments[index] {
                                Alignment::Center => Align::Center,
                                Alignment::Right => Align::End,
                                _ => Align::Start,
                            };
                            let left = if index == 0 { 0 } else { space::SM };
                            ui.column()
                                .w(widths[index])
                                .pl(left)
                                .pr(space::SM)
                                .children(|ui| {
                                    if cell.is_empty() {
                                        ui.text(" ").type_style(style);
                                    } else {
                                        rich(ui, cell, style, i == 0, align, media);
                                    }
                                });
                        }
                        if i == 0 && crate::icon(ui, Icon::Copy, tr!("copy-table")) {
                            let tsv = rows
                                .iter()
                                .map(|row| {
                                    row.iter()
                                        .map(|cell| {
                                            cell.iter().map(Span::source).collect::<String>()
                                        })
                                        .collect::<Vec<_>>()
                                        .join("\t")
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.copy_text(tsv);
                            ui.toast(tr!("table-copied"));
                        }
                    });
            }
            ui.row()
                .w_fill()
                .h(1)
                .bg(t.border.alpha(0.45))
                .children(|_| {});
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_text_is_literal_and_unclosed_fences_stay_local() {
        let doc = Document::parse("## 说明\n\n```rust\n// **literal**\n", false, false);
        assert!(matches!(doc.blocks[0], Block::Para { heading: 2, .. }));
        assert!(
            matches!(&doc.blocks[1],Block::Code{lang,source,..} if lang=="rust" && source=="// **literal**\n")
        );
        let next = Document::parse("| 项目 | 状态 |\n|---|---|\n| A | **OK** |", true, true);
        assert!(
            matches!(&next.blocks[0],Block::Table(rows,_) if rows.len()==2 && rows[1][1][0].bold)
        );
    }
    #[test]
    fn only_plain_web_addresses_get_compact_labels() {
        let doc = Document::parse(
            "https://github.com/org/my_repo/pull/12，[文档](https://github.com/org/my_repo) \
             <https://github.com.example.org/other> https://host.test/a.png?x=1 `https://example.org`",
            false,
            false,
        );
        let Block::Para { runs, .. } = &doc.blocks[0] else {
            panic!()
        };
        let links: Vec<_> = runs.iter().filter(|r| r.link.is_some()).collect();
        assert_eq!(links.len(), 4);
        assert_eq!(links[0].text, "org/my_repo PR #12");
        assert_eq!(links[0].source(), "https://github.com/org/my_repo/pull/12");
        assert_eq!(links[1].text, "文档");
        assert!(links[1].icon.is_none());
        assert!(links[2].text.starts_with("github.com.example.org"));
        assert_ne!(links[0].icon, links[2].icon);
        assert!(links[3].icon.is_none());
        assert!(runs.last().unwrap().code);
    }

    #[test]
    fn markdown_keeps_images_and_task_markers_separate_from_text() {
        let doc = Document::parse(
            "- [x] 测试\n\n![截图](./demo.png)\n\n[文件](./a.md)\n\n`![a](fake.jpg)`",
            true,
            false,
        );
        let Block::List(items) = &doc.blocks[0] else {
            panic!("missing task list")
        };
        assert_eq!(items[0].marker, "☑");
        assert!(matches!(&items[0].blocks[0], Block::Para { runs, .. } if runs[0].text == "测试"));
        assert!(
            matches!(&doc.blocks[1],Block::Attachment{src,alt,image:true} if src=="./demo.png"&&alt=="截图")
        );
        assert!(matches!(&doc.blocks[2],Block::Attachment{src,image:false,..} if src=="./a.md"));
        assert!(matches!(&doc.blocks[3],Block::Para{runs,..} if runs[0].code));
    }

    #[test]
    fn list_items_keep_their_nested_blocks_during_streaming() {
        let text =
            "99. 检查输入\n    - 清空\n\n    ~~~rust\n    reset();\n    ~~~\n\n100. 复测\n\n完成";
        let mut doc = Document::parse("99. 检查输入\n    - 清空", true, false);
        doc.update(text, true, false);
        let [Block::List(items), Block::Para { .. }] = &doc.blocks[..] else {
            panic!("expected a list followed by a paragraph")
        };
        assert_eq!(items[1].marker, "100.");
        assert!(matches!(
            &items[0].blocks[..],
            [Block::Para { .. }, Block::List(_), Block::Code { .. }]
        ));
    }

    #[test]
    fn streaming_keeps_arrival_times_and_graphemes_across_updates() {
        let mut doc = Document::parse("进度 ", false, false);
        let first = Some(Duration::from_millis(20));
        let next = Some(Duration::from_millis(60));
        doc.update_at("进度 👍", false, false, first);
        doc.update_at("进度 👍🏽", false, false, next);
        doc.update_at("进度 👍🏽 **完成**", false, false, next);
        let Block::Para { runs, .. } = &doc.blocks[0] else {
            panic!()
        };
        assert_eq!(runs[0].appeared, None);
        assert_eq!(runs[1].text, "👍🏽");
        assert_eq!(runs[1].appeared, first);
        assert!(runs.last().is_some_and(|s| s.bold && s.appeared == next));
        doc.update_at("重新生成", false, false, next);
        assert!(matches!(&doc.blocks[0], Block::Para { runs, .. } if runs[0].appeared.is_none()));
    }

    #[test]
    fn streaming_reuses_top_level_blocks_and_resolves_late_references() {
        let prefix = "> [!TIP]\n> 说明\n>\n> 继续\n\n";
        let mut text = format!("{prefix}查看 [说明][doc]");
        let mut doc = Document::parse(&text, true, false);
        assert_eq!(doc.stream.as_ref().unwrap().checkpoint, (prefix.len(), 1));
        text.push_str("\n\n~~~rust\nfn main() {}");
        doc.update(&text, true, false);
        assert!(
            matches!(&doc.blocks[0], Block::Quote(Some(BlockQuoteKind::Tip), parts) if parts.len() == 2)
        );
        assert!(matches!(
            &doc.blocks[2],
            Block::Code {
                highlight: None,
                ..
            }
        ));
        text.push_str("\n~~~\n\n[doc]: ./doc.md");
        doc.update(&text, true, false);
        assert!(
            matches!(&doc.blocks[1], Block::Para { runs, .. } if runs.iter().any(|s| s.link.as_deref() == Some("./doc.md")))
        );
        doc.update(&text, true, true);
        assert!(matches!(
            &doc.blocks[2],
            Block::Code {
                highlight: Some(_),
                ..
            }
        ));
        doc.update("重新生成 $x^2$", false, false);
        assert!(matches!(&doc.blocks[..], [Block::Para { runs, .. }] if runs[1].formula));
        let mixed = r"计算 \(x^2\) 和 `\(x^2\)`

\[\frac{a}{b}\]

~~~text
\[保留源码\]
~~~";
        doc.update(mixed, true, true);
        assert!(matches!(&doc.blocks[0], Block::Para { runs, .. }
            if runs.iter().any(|s| s.formula) && runs.iter().any(|s| s.code && s.text == r"\(x^2\)")));
        assert!(matches!(&doc.blocks[1], Block::Formula(s) if s == r"\frac{a}{b}"));
        assert!(
            matches!(&doc.blocks[2], Block::Code { source, .. } if source.trim() == r"\[保留源码\]")
        );
    }
}
