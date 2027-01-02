//! The only automatically decoded paths are attachments selected by the local user.
mod html;
mod kind;
mod picture;
mod player;
mod remote;
mod viewer;
use crate::editor::{Editor, Position, location};
use crate::{
    I, Model,
    design::{self as d, Typography, radius, space},
    icon,
};
use cpui::Ui;
use helmr_protocol::MAX_ATTACHMENTS;
use kind::Kind;
use picture::{Picture, decode};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
};
pub(crate) use viewer::VIEWER;

fn inline_image(value: &str) -> Option<&str> {
    let (format, data) = value.strip_prefix("data:image/")?.split_once(',')?;
    format.ends_with(";base64").then_some(data)
}

pub fn code_location(value: &str) -> bool {
    if inline_image(value).is_some() {
        return true;
    }
    if http(value) {
        return !value.contains(char::is_whitespace) && Kind::of(value).is_some();
    }
    let raw = value.strip_prefix("file://").unwrap_or(value);
    if raw.contains("://")
        || raw.contains(char::is_control)
        || raw.starts_with("//")
        || raw.starts_with(r"\\")
    {
        return false;
    }
    let (file, position) = location(raw);
    if Kind::of(&percent_encoding::percent_decode_str(file).decode_utf8_lossy()).is_some() {
        return true;
    }
    if raw.contains(char::is_whitespace) {
        return false;
    }
    let path = Path::new(file);
    let nested = file.contains(['/', '\\']);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if position.is_some() {
        return nested || ext.starts_with(char::is_alphabetic);
    }
    if nested && ext.starts_with(char::is_alphabetic) && ext.chars().all(char::is_alphanumeric) {
        return true;
    }
    // Restrict bare names to familiar files to avoid linking method calls and properties.
    const EXTENSIONS: &[&str] = &[
        "rs", "toml", "go", "ts", "tsx", "js", "jsx", "vue", "py", "cpp", "c", "h", "java",
        "swift", "sh", "md", "json", "yaml", "yml", "html", "css", "txt", "lock", "rb", "kt",
        "sql", "php",
    ];
    EXTENSIONS.contains(&ext)
        || matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some("Makefile" | "Dockerfile" | ".gitignore")
        )
}

impl Model {
    pub fn file_key(&self) -> String {
        self.compose_key().to_owned()
    }
    pub fn can_attach(&self) -> bool {
        let agent = if let Some(target) = self.delegate_target() {
            return self
                .preset_capabilities(&target.bot)
                .is_some_and(|c| c.images);
        } else if self.prefs.selected.is_empty() {
            self.choice().map(|b| &b.provider)
        } else {
            self.summaries
                .get(&self.prefs.selected)
                .map(|s| &s.provider)
        };
        agent
            .and_then(|a| self.composer_capabilities(a))
            .is_some_and(|c| c.images)
    }
}

const MAX_BYTES: u64 = 16 * 1024 * 1024;
fn clipboard_file(image: cpui::ClipboardImage) -> Option<PathBuf> {
    if image.png().len() as u64 > MAX_BYTES {
        return None;
    }
    let folder = helmr_protocol::home()?.join("attachments");
    std::fs::create_dir_all(&folder).ok()?;
    let path = folder.join(tr!("pasted-image", id = uuid::Uuid::new_v4().to_string()));
    let mut file = helmr_protocol::private_file()
        .create_new(true)
        .write(true)
        .open(&path)
        .ok()?;
    file.write_all(image.png()).ok()?;
    Some(path)
}

fn load(path: &str, proxy: &crate::proxy::Settings) -> Option<Picture> {
    if let Some(data) = inline_image(path) {
        return picture::decode_base64(data);
    }
    if http(path) {
        return remote::load(path, proxy);
    }
    let path = Path::new(path);
    let info = path.metadata().ok()?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        return crate::markdown::visual::svg_file(&bytes).map(Into::into);
    }
    decode(&bytes)
}

#[derive(Default)]
pub struct Media {
    pub(crate) selection: crate::markdown::selection::Selection,
    pub(crate) can_delegate: bool,
    pub(crate) task_quote: Option<String>,
    viewer: Option<viewer::Viewer>,
    player: Option<player::Player>,
    editor: Editor,
    proxy: crate::proxy::Settings,
    remote: bool,
    cwd: PathBuf,
    cache: HashMap<String, Option<Picture>>,
    loading: Option<(String, mpsc::Receiver<Option<Picture>>)>,
    html_files: HashMap<[u8; 32], tempfile::TempPath>,
    // Keep disclosure state across virtual list scrolling, independent of the bitmap cache.
    opened: HashSet<cpui::Id>,
}
impl Media {
    pub fn tool_image(&mut self, ui: &mut Ui, data: &str, inline: bool) {
        if inline {
            // The enclosing image-view disclosure already controls this preview.
            self.encoded_thumbnail(ui, data, tr!("image-from-tool"), true);
        } else {
            self.encoded_image(ui, data, tr!("image-from-tool"), tr!("preview-tool-image"));
        }
    }

    fn encoded_image(&mut self, ui: &mut Ui, data: &str, name: &str, label: &str) {
        let key = ("tool-image", data);
        let mut open = ui.local(key, || false);
        if ui
            .button(if open { tr!("collapse-image") } else { label })
            .icon(I::Image)
            .ghost()
            .small()
            .clicked()
        {
            open = !open;
            ui.local_mut(key, || false, |v| *v = open);
        }
        if open {
            self.encoded_thumbnail(ui, data, name, false);
        }
    }

    fn encoded_thumbnail(&mut self, ui: &mut Ui, data: &str, name: &str, inline: bool) {
        use std::sync::{Arc, OnceLock};
        if data.len() as u64 > MAX_BYTES.div_ceil(3) * 4 {
            ui.text(tr!("image-limit")).muted().type_style(d::CAPTION);
            return;
        }
        let wake = ui.waker();
        let result = ui.local(("tool-bitmap", data), || {
            let slot = Arc::new(OnceLock::new());
            let output = slot.clone();
            let encoded = data.to_owned();
            std::thread::spawn(move || {
                let map = picture::decode_base64(&encoded);
                let _ = output.set(map);
                wake.wake();
            });
            slot
        });
        match result.get() {
            Some(Some(picture)) => {
                let width = ui.available_width();
                let (w, h) = if inline {
                    (width.min(156.), 112.)
                } else {
                    (width, 296.)
                };
                self.thumbnail(ui, picture, name, w, h);
            }
            Some(None) => {
                ui.text(tr!("tool-image-decode-failed"))
                    .muted()
                    .type_style(d::CAPTION);
            }
            None => {
                d::spinner(ui, d::ICON, tr!("loading-image"));
            }
        }
    }

    pub fn enter(&mut self, m: &Model) {
        self.editor.clone_from(&m.prefs.settings.editor);
        if self.proxy != m.prefs.settings.proxy {
            self.proxy.clone_from(&m.prefs.settings.proxy);
            self.cache
                .retain(|path, image| !http(path) || image.is_some());
            if self.loading.as_ref().is_some_and(|(path, _)| http(path)) {
                self.loading = None;
            }
        }
        self.remote = !m.prefs.host.is_empty();
        self.cwd = m
            .summaries
            .get(&m.prefs.selected)
            .map_or(&m.prefs.folder, |s| &s.cwd)
            .into();
    }

    fn picture(&mut self, ui: &mut Ui, path_to_show: &str) -> Option<Option<Picture>> {
        if let Some((path, rx)) = &self.loading {
            let value = match rx.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => return self.cache.get(path_to_show).cloned(),
                Err(_) => None,
            };
            if self.cache.len() >= 12
                && let Some(key) = self.cache.keys().next().cloned()
            {
                self.cache.remove(&key);
            }
            self.cache.insert(path.clone(), value);
            self.loading = None;
        }
        if let Some(entry) = self.cache.get(path_to_show) {
            return Some(entry.clone());
        }
        let file = path_to_show.to_owned();
        let proxy = self.proxy.clone();
        let (tx, rx) = mpsc::channel();
        let wake = ui.waker();
        self.loading = Some((file.clone(), rx));
        std::thread::spawn(move || {
            let _ = tx.send(load(&file, &proxy));
            wake.wake();
        });
        None
    }

    fn preview(&mut self, ui: &mut Ui, path: &str, alt: &str, small: bool) {
        // Keep visible previews alive even when there are more than 12 of them.
        // Otherwise each completed load can evict another image still on screen.
        let key = ("visible-picture", path);
        let picture = ui.local(key, || None).or_else(|| {
            let loaded = self.picture(ui, path)?;
            ui.local_mut(key, || None, |slot| *slot = Some(loaded.clone()));
            Some(loaded)
        });
        match picture {
            Some(Some(picture)) => {
                let size = d::WELCOME_MARK as f32;
                let (w, h) = if small {
                    (size, size)
                } else {
                    (ui.available_width(), 360.)
                };
                self.thumbnail(ui, &picture, alt, w, h);
            }
            Some(None) if small => {
                ui.icon(I::Image).size(d::ICON);
            }
            Some(None) => {
                ui.text(tr!("image-preview-failed"))
                    .type_style(d::CAPTION)
                    .muted();
            }
            None => d::spinner(ui, d::ICON, tr!("reading-image")),
        }
    }

    fn thumbnail(&mut self, ui: &mut Ui, picture: &Picture, name: &str, width: f32, height: f32) {
        let (w, h) = picture.poster.size();
        let scale = (width / w as f32).min(height / h as f32).min(1.);
        let map = picture.frame(ui, !ui.is_dialog_open(VIEWER));
        if viewer::clicked(ui, &map, name, w as f32 * scale, h as f32 * scale) {
            self.enlarge(ui, name, picture.clone());
        }
    }

    pub fn paste(&mut self, ui: &mut Ui, m: &mut Model) {
        if !m.can_attach() || m.pending.contains(&m.prefs.selected) {
            return;
        }
        let files = m.files.entry(m.file_key()).or_default();
        if let Some(image) = ui.clipboard_image() {
            if files.len() == MAX_ATTACHMENTS {
                ui.toast(tr!("add-up-to-8-attachments-at"));
            } else if let Some(path) = clipboard_file(image) {
                files.push(path.to_string_lossy().into_owned());
                ui.request_repaint();
            } else {
                ui.toast(tr!("pasted-image-failed"));
            }
        }
    }
    pub fn draft(&mut self, ui: &mut Ui, m: &mut Model, modal: bool) {
        let disabled = modal || m.pending.contains(&m.prefs.selected);
        let key = m.file_key();
        let supported = m.can_attach();
        let files = m.files.entry(key.clone()).or_default();
        if !disabled {
            if supported && ui.files_hovering() {
                ui.text(tr!("drop-to-attach")).type_style(d::LABEL).muted();
            }
            let mut added = ui
                .file_dialog_result(("attach", &key))
                .unwrap_or_default()
                .to_vec();
            added.extend_from_slice(ui.dropped_files());
            if !added.is_empty() && !supported {
                ui.toast(tr!("local-files-require-agent"));
            } else {
                for path in added {
                    if files.len() >= MAX_ATTACHMENTS {
                        ui.toast(tr!("add-up-to-8-attachments-at"));
                        break;
                    }
                    let Some(file) = path.to_str().filter(|s| {
                        !s.contains(char::is_control)
                            && s.len() <= 4096
                            && path.is_absolute()
                            && path.is_file()
                    }) else {
                        ui.toast(tr!("choose-a-valid-local-file"));
                        continue;
                    };
                    if !files.iter().any(|f| f == file) {
                        self.cache.remove(file);
                        files.push(file.into());
                    }
                }
            }
        }
        if files.is_empty() {
            return;
        }
        let mut remove = None;
        let t = ui.theme();
        ui.scroll()
            .flex_row()
            .w_fill()
            .h(d::DETAIL_ROW + space::SM)
            .gap(space::SM)
            .children(|ui| {
                for (index, path) in files.iter().enumerate() {
                    ui.key(path, |ui| {
                        let shown = crate::motion::enter(ui, "attachment");
                        ui.row()
                            .w(204)
                            .opacity(shown)
                            .translate(0, 4. * (1. - shown))
                            .h(d::DETAIL_ROW)
                            .items_center()
                            .gap(space::SM)
                            .rounded(radius::ROW)
                            .border(1, t.border)
                            .px(space::SM)
                            .children(|ui| {
                                let name = file_name(path);
                                if Kind::of(path) == Some(Kind::Image) {
                                    self.preview(ui, path, name, true);
                                } else if let Some(kind) = Kind::of(path) {
                                    if !disabled && icon(ui, I::Play, kind.label()) {
                                        self.play(ui, path, kind);
                                    }
                                } else {
                                    ui.icon(I::FileText)
                                        .size(d::ICON)
                                        .text_color(t.muted_foreground);
                                }
                                ui.text(name).type_style(d::LABEL).w_fill().truncate();
                                if !disabled
                                    && d::remove_icon(ui, I::Close, tr!("remove-attachment"))
                                {
                                    remove = Some(index)
                                }
                            });
                    });
                }
            });
        if let Some(i) = remove {
            files.remove(i);
        }
        if !supported {
            ui.text(tr!("attachments-need-support"))
                .type_style(d::CAPTION)
                .muted();
        }
    }

    pub fn follow(&mut self, ui: &mut Ui, target: &str) {
        self.follow_markdown(ui, target, false, false);
    }

    pub fn follow_markdown(&mut self, ui: &mut Ui, target: &str, code: bool, image: bool) {
        if target.contains(char::is_control) {
            return;
        }
        if inline_image(target).is_some() {
            self.open_picture(ui, target);
        } else if http(target) {
            if let Some(kind) = Kind::of(target).or(image.then_some(Kind::Image)) {
                self.open_media(ui, target, kind);
            } else if webbrowser::open(target).is_err() {
                ui.toast(tr!("open-link-failed"));
            }
        } else if let Some(path) = self.local(target) {
            let pos = location(target).1;
            if image && !self.remote {
                self.open_picture(ui, &path.to_string_lossy());
            } else if !code && pos.is_none() && !self.remote && html::is_html(&path) {
                html::open(ui, &path, target.split_once('#').map(|(_, id)| id));
            } else {
                self.open_file(ui, &path, pos);
            }
        } else {
            ui.toast(tr!("unsupported-link"));
        }
    }

    fn open_media(&mut self, ui: &mut Ui, src: &str, kind: Kind) {
        match kind {
            Kind::Image => self.open_picture(ui, src),
            _ => self.play(ui, src, kind),
        }
    }

    fn open_file(&mut self, ui: &mut Ui, path: &Path, pos: Option<Position>) {
        if self.remote {
            if let Some(pos) = pos {
                ui.copy_text(format!("{}:{pos}", path.display()));
            } else {
                ui.copy_text(path.to_string_lossy());
            }
            ui.toast(tr!("remote-path-copied"));
        } else if let Some(src) = path.to_str()
            && let Some(kind) = Kind::of(src)
        {
            self.open_media(ui, src, kind);
        } else {
            self.editor.open(ui, path, pos);
        }
    }

    pub fn file_button(&mut self, ui: &mut Ui, path: &Path, pos: Option<Position>) {
        let raw = path.to_string_lossy();
        if raw.is_empty()
            || raw == tr!("file-changes")
            || raw.contains("://")
            || raw.starts_with("//")
            || raw.starts_with(r"\\")
            || raw.contains(char::is_control)
        {
            return;
        }
        if !self.remote
            && let Some(kind) = Kind::of(&raw)
        {
            let glyph = if kind == Kind::Image { I::Eye } else { I::Play };
            if icon(ui, glyph, kind.label()) {
                self.open_file(ui, &self.cwd.join(path), None);
            }
            return;
        }
        let pos = pos.filter(|p| p.line > 0);
        let label = if self.remote {
            tr!("copy-remote-location").to_owned()
        } else {
            self.editor.label()
        };
        let title = if let Some(pos) = pos {
            tr!("open-at-line", label = label, line = pos.line)
        } else {
            label
        };
        let button = ui
            .button(pos.map_or_else(String::new, |pos| tr!("line-number", line = pos.line)))
            .icon(if self.remote {
                I::Copy
            } else {
                I::ExternalLink
            })
            .small()
            .ghost()
            .aria_label(&title)
            .tooltip(&title);
        let button = if pos.is_some() {
            button
        } else {
            button.icon_only()
        };
        if button.clicked() {
            self.open_file(ui, &self.cwd.join(path), pos);
        }
    }

    fn reveal(&self, ui: &mut Ui, path: &Path) {
        if path.exists() {
            #[cfg(target_os = "macos")]
            let status = std::process::Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn();
            #[cfg(windows)]
            let status = std::process::Command::new("explorer.exe")
                .arg(path.parent().unwrap_or(path))
                .spawn();
            #[cfg(target_os = "linux")]
            let status = std::process::Command::new("xdg-open")
                .arg(path.parent().unwrap_or(path))
                .spawn();
            if status.is_err() {
                ui.toast(tr!("reveal-failed"));
            }
        } else {
            ui.toast(tr!("file-not-found"));
        }
    }
    fn local(&self, target: &str) -> Option<PathBuf> {
        let raw = target.strip_prefix("file://").unwrap_or(target);
        if raw.is_empty()
            || raw.starts_with("//")
            || raw.starts_with('#')
            || raw.contains(char::is_control)
        {
            return None;
        }
        let path = percent_encoding::percent_decode_str(location(raw).0)
            .decode_utf8()
            .ok()?;
        let mut path = path.as_ref();
        if path.starts_with("//") || path.contains(char::is_control) {
            return None;
        }
        if cfg!(windows)
            && !self.remote
            && target.starts_with("file:///")
            && path.as_bytes().get(2) == Some(&b':')
        {
            path = &path[1..];
        }
        let drive = cfg!(windows)
            && !self.remote
            && path.as_bytes().get(1) == Some(&b':')
            && Path::new(path).is_absolute();
        if path.is_empty()
            || path.starts_with(r"\\")
            || path[if drive { 2 } else { 0 }..].contains(':')
        {
            return None;
        }
        Some(self.cwd.join(path).components().collect())
    }
    pub fn card(&mut self, ui: &mut Ui, target: &str, caption: &str, image: bool, from_user: bool) {
        if let Some(data) = inline_image(target) {
            let name = if caption.is_empty() {
                tr!("image")
            } else {
                caption
            };
            self.encoded_image(ui, data, name, tr!("preview-image"));
            return;
        }
        let path = if from_user {
            Some(PathBuf::from(target))
        } else {
            self.local(target)
        };
        let src = path.as_ref().and_then(|p| p.to_str()).unwrap_or(target);
        let name = if caption.is_empty() {
            file_name(src)
        } else {
            caption
        };
        let online = http(target);
        let kind = Kind::of(src).or(image.then_some(Kind::Image));
        let image = kind == Some(Kind::Image);
        let preview = image && (online || (!self.remote && path.is_some()));
        let automatic = preview && from_user && !online;
        let toggleable = preview && !automatic;
        let html = path
            .as_deref()
            .filter(|p| kind.is_none() && !self.remote && html::is_html(p));
        if from_user && kind.is_none() && html.is_none() {
            let max = (ui.available_width() * 0.84).max(100.);
            let count = ((max - 45.) / d::LABEL.size as f32).max(4.) as usize;
            let label = if name.chars().count() > count {
                format!(
                    "{}…{}",
                    name.chars().take(count / 2).collect::<String>(),
                    name.chars()
                        .skip(name.chars().count() - count / 2)
                        .collect::<String>()
                )
            } else {
                name.to_string()
            };
            let file = ui
                .button(&label)
                .outline()
                .icon(I::FileText)
                .aria_label(name)
                .response();
            if file.clicked() {
                self.follow(ui, target);
            }
            ui.context_menu(&file).children(|ui| {
                if ui.menu_item(tr!("copy-path")).icon(I::Copy).clicked() {
                    ui.copy_text(src);
                    ui.toast(tr!("path-copied"));
                }
                if !self.remote
                    && ui
                        .menu_item(self.editor.label())
                        .icon(I::ExternalLink)
                        .clicked()
                {
                    self.follow(ui, target);
                }
                if !self.remote
                    && ui
                        .menu_item(tr!("reveal-in-folder"))
                        .icon(I::FolderOpen)
                        .clicked()
                {
                    self.reveal(ui, Path::new(src));
                }
            });
            return;
        }
        let t = ui.theme();
        ui.column()
            .w_fill()
            .max_w(if from_user && html.is_none() {
                280
            } else {
                420
            })
            .rounded(radius::PANEL)
            .border(1, t.border)
            .px(space::MD)
            .py(space::SM)
            .gap(space::SM)
            .children(|ui| {
                if automatic {
                    self.preview(ui, src, name, false);
                }
                let open = ui
                    .row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        // Scope the source to this card. A changed URL needs a new click.
                        let id = ui.key(src, |ui| {
                            ui.icon(kind.map_or(I::FileText, Kind::icon))
                                .size(d::ICON)
                                .text_color(t.muted_foreground)
                                .response()
                                .id()
                        });
                        ui.column().w_fill().gap(space::XXS).children(|ui| {
                            ui.text(name)
                                .type_style(d::LABEL)
                                .font_semibold()
                                .w_fill()
                                .truncate();
                            let url = online
                                .then(|| target.parse::<ureq::http::Uri>().ok())
                                .flatten();
                            let detail = url
                                .as_ref()
                                .and_then(|u| u.host())
                                .unwrap_or_else(|| file_name(src));
                            if name != detail {
                                ui.text(detail)
                                    .type_style(d::CAPTION)
                                    .muted()
                                    .w_fill()
                                    .truncate();
                            }
                        });
                        if let Some(path) = html
                            && icon(ui, I::Globe, tr!("open-in-default-browser"))
                        {
                            let fragment = if from_user || location(target).1.is_some() {
                                None
                            } else {
                                target.split_once('#').map(|(_, id)| id)
                            };
                            html::open(ui, path, fragment);
                        }
                        if !image && (online || !self.remote) {
                            if let Some(kind) = kind {
                                if icon(ui, I::Play, kind.label()) {
                                    self.play(ui, src, kind);
                                }
                            } else if let Some(path) = path.as_deref() {
                                self.file_button(ui, path, location(target).1);
                            }
                        }
                        let mut open = toggleable && self.opened.contains(&id);
                        if toggleable
                            && icon(
                                ui,
                                if open { I::ChevronUp } else { I::Eye },
                                if open {
                                    tr!("collapse-image")
                                } else if online {
                                    tr!("load-remote-image")
                                } else {
                                    tr!("preview-image")
                                },
                            )
                        {
                            if open {
                                self.opened.remove(&id);
                            } else {
                                if self.cache.get(src).is_some_and(Option::is_none) {
                                    self.cache.remove(src);
                                }
                                self.opened.insert(id);
                            }
                            open = !open;
                            ui.request_repaint();
                        }
                        if icon(
                            ui,
                            I::Copy,
                            if http(target) {
                                tr!("copy-link")
                            } else {
                                tr!("copy-path")
                            },
                        ) {
                            ui.copy_text(src);
                            ui.toast(tr!("copied"));
                        }
                        if online {
                            if kind.is_none() && icon(ui, I::ExternalLink, tr!("open-link")) {
                                self.follow(ui, target);
                            }
                        } else if !self.remote
                            && path.is_some()
                            && icon(ui, I::FolderOpen, tr!("reveal-in-folder"))
                        {
                            self.reveal(ui, Path::new(src));
                        }
                        open
                    });
                if open {
                    self.preview(ui, src, name, false);
                }
            });
    }
}
fn file_name(path: &str) -> &str {
    if inline_image(path).is_some() {
        return tr!("image");
    }
    let path = if http(path) {
        path.split(['?', '#']).next().unwrap_or(path)
    } else {
        path
    };
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}
pub fn http(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}
