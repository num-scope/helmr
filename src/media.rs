//! The only automatically decoded paths are attachments selected by the local user.
mod html;
mod remote;
mod viewer;
use crate::editor::{Editor, Position, location};
use crate::{
    I, Model,
    design::{self as d, Typography, radius, space},
    icon,
};
use cpui::{Bitmap, Ui};
use helmr_protocol::{MAX_ATTACHMENTS, image_path};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
};
pub(crate) use viewer::VIEWER;

pub fn code_location(value: &str) -> bool {
    let raw = value.strip_prefix("file://").unwrap_or(value);
    if raw.contains("://")
        || raw.contains(char::is_whitespace)
        || raw.starts_with("//")
        || raw.starts_with(r"\\")
    {
        return false;
    }
    let (file, position) = location(raw);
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
            Some(&target.bot.provider)
        } else if self.prefs.selected.is_empty() {
            self.choice().map(|b| &b.provider)
        } else {
            self.summaries
                .get(&self.prefs.selected)
                .map(|s| &s.provider)
        };
        agent
            .and_then(|a| self.capabilities.get(a))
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

fn load(path: &str, proxy: &crate::proxy::Settings) -> Option<Bitmap> {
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
    if path.extension()?.eq_ignore_ascii_case("svg") {
        return crate::markdown::visual::svg_file(&bytes);
    }
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<Bitmap> {
    let size = imagesize::blob_size(bytes).ok()?;
    if size.width.checked_mul(size.height)? > 24_000_000 {
        return None;
    }
    let map = match imagesize::image_type(bytes).ok()? {
        imagesize::ImageType::Png => Bitmap::from_png(bytes),
        imagesize::ImageType::Jpeg => Bitmap::from_jpeg(bytes),
        imagesize::ImageType::Webp => Bitmap::from_webp(bytes),
        _ => return None,
    }
    .ok()?;
    let (width, height) = map.size();
    if width == 0 || height == 0 {
        return None;
    }
    if width.max(height) <= 1440 {
        return Some(map);
    }
    let scale = 1440.0 / width.max(height) as f32;
    let w = (width as f32 * scale).round().max(1.) as usize;
    let h = (height as f32 * scale).round().max(1.) as usize;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let offset = 4 * ((y * height as usize / h) * width as usize + x * width as usize / w);
            out.extend_from_slice(&map.rgba()[offset..offset + 4]);
        }
    }
    Bitmap::from_rgba(w as u32, h as u32, out)
}

#[derive(Default)]
pub struct Media {
    pub(crate) selection: crate::markdown::selection::Selection,
    pub(crate) can_delegate: bool,
    pub(crate) task_quote: Option<String>,
    viewer: Option<viewer::Viewer>,
    editor: Editor,
    proxy: crate::proxy::Settings,
    remote: bool,
    cwd: PathBuf,
    cache: HashMap<String, Option<Bitmap>>,
    loading: Option<(String, mpsc::Receiver<Option<Bitmap>>)>,
    html_files: HashMap<[u8; 32], tempfile::TempPath>,
    opened: HashSet<String>,
}
impl Media {
    pub fn tool_image(&mut self, ui: &mut Ui, data: &str) {
        use base64::Engine;
        use std::sync::{Arc, OnceLock};
        let key = ("tool-image", data);
        let mut open = ui.local(key, || false);
        if ui
            .button(if open {
                tr!("collapse-image")
            } else {
                tr!("preview-tool-image")
            })
            .icon(I::Image)
            .ghost()
            .small()
            .clicked()
        {
            open = !open;
            ui.local_mut(key, || false, |v| *v = open);
        }
        if !open {
            return;
        }
        let wake = ui.waker();
        let result = ui.local(("tool-bitmap", data), || {
            let slot = Arc::new(OnceLock::new());
            let output = slot.clone();
            let encoded = data.to_owned();
            std::thread::spawn(move || {
                let map = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
                    .and_then(|bytes| decode(&bytes));
                let _ = output.set(map);
                wake.wake();
            });
            slot
        });
        match result.get() {
            Some(Some(map)) => {
                let (w, h) = map.size();
                let scale = (ui.available_width().max(1.) / w as f32)
                    .min(296. / h as f32)
                    .min(1.);
                ui.image(map)
                    .size(w as f32 * scale, h as f32 * scale)
                    .alt(tr!("image-from-tool"));
                if icon(ui, I::Expand, tr!("enlarge-preview")) {
                    self.enlarge(ui, tr!("image-from-tool"), map);
                }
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
        if let Some((path, rx)) = &self.loading {
            let value = match rx.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => None,
            };
            if self.cache.len() >= 12
                && let Some(key) = self.cache.keys().next().cloned()
            {
                self.opened.remove(&key);
                self.cache.remove(&key);
            }
            self.cache.insert(path.clone(), value);
            self.loading = None;
        }
    }
    fn preview(&mut self, ui: &mut Ui, path: &str, alt: &str, small: bool) {
        let max = if small {
            d::WELCOME_MARK as f32
        } else {
            ui.available_width()
        };
        if let Some(entry) = self.cache.get(path) {
            if let Some(map) = entry {
                let (w, h) = map.size();
                let height = if small { max } else { 360. };
                let scale = (max / w as f32).min(height / h as f32).min(1.);
                ui.image(map)
                    .size((w as f32 * scale).max(1.), (h as f32 * scale).max(1.))
                    .alt(alt);
            } else if small {
                ui.icon(I::Image).size(d::ICON);
            } else {
                ui.text(tr!("image-preview-failed"))
                    .type_style(d::CAPTION)
                    .muted();
            }
            return;
        }
        if self.loading.is_none() {
            let file = path.to_owned();
            let proxy = self.proxy.clone();
            let (tx, rx) = mpsc::channel();
            let wake = ui.waker();
            self.loading = Some((file.clone(), rx));
            std::thread::spawn(move || {
                let _ = tx.send(load(&file, &proxy));
                wake.wake();
            });
        }
        d::spinner(ui, d::ICON, tr!("reading-image"));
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
                                if image_path(path) {
                                    self.preview(ui, path, name, true);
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

    pub fn follow(&self, ui: &mut Ui, target: &str) {
        self.follow_markdown(ui, target, false);
    }

    pub fn follow_markdown(&self, ui: &mut Ui, target: &str, code: bool) {
        if target.contains(char::is_control) {
            return;
        }
        if http(target) {
            if webbrowser::open(target).is_err() {
                ui.toast(tr!("open-link-failed"));
            }
        } else if let Some(path) = self.local(target) {
            let pos = location(target).1;
            if !code && pos.is_none() && !self.remote && html::is_html(&path) {
                html::open(ui, &path, target.split_once('#').map(|(_, id)| id));
            } else {
                self.open_file(ui, &path, pos);
            }
        } else {
            ui.toast(tr!("unsupported-link"));
        }
    }

    fn open_file(&self, ui: &mut Ui, path: &Path, pos: Option<Position>) {
        if self.remote {
            if let Some(pos) = pos {
                ui.copy_text(format!("{}:{pos}", path.display()));
            } else {
                ui.copy_text(path.to_string_lossy());
            }
            ui.toast(tr!("remote-path-copied"));
        } else {
            self.editor.open(ui, path, pos);
        }
    }

    pub fn editor_button(&self, ui: &mut Ui, path: &Path, pos: Option<Position>) {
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
        let pos = pos.filter(|p| p.line > 0 && (self.remote || self.editor.supports_position()));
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
        let local_image = image_path(src) || src.to_ascii_lowercase().ends_with(".svg");
        let image = image || local_image;
        let online = http(target);
        let preview = image && (online || (!self.remote && path.is_some() && local_image));
        let open = preview && ((from_user && !online) || self.opened.contains(src));
        let html = path.as_deref().filter(|p| !self.remote && html::is_html(p));
        if from_user && !image && html.is_none() {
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
                if open {
                    self.preview(ui, src, name, false);
                }
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        ui.icon(if image { I::Image } else { I::FileText })
                            .size(d::ICON)
                            .text_color(t.muted_foreground);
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
                        if !image
                            && !self.remote
                            && let Some(path) = path.as_deref()
                        {
                            self.editor_button(ui, path, location(target).1);
                        }
                        if open
                            && let Some(Some(map)) = self.cache.get(src).cloned()
                            && icon(ui, I::Expand, tr!("enlarge-preview"))
                        {
                            self.enlarge(ui, name, &map);
                        }
                        if preview
                            && (!from_user || online)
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
                                self.opened.remove(src);
                            } else {
                                if self.cache.get(src).is_some_and(Option::is_none) {
                                    self.cache.remove(src);
                                }
                                self.opened.insert(src.into());
                            }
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
                        if http(target) {
                            if icon(ui, I::ExternalLink, tr!("open-link")) {
                                self.follow(ui, target);
                            }
                        } else if !self.remote
                            && path.is_some()
                            && icon(ui, I::FolderOpen, tr!("reveal-in-folder"))
                        {
                            self.reveal(ui, Path::new(src));
                        }
                    });
            });
    }
}
fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}
pub fn http(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}
