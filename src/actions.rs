//! Project actions target the actual checkout that owns the clicked row.
use crate::{I, Model, Prefs, design as d};
use cpui::{IconSource, Shortcut, Ui};
use std::{path::Path, process::Command};

#[cfg(target_os = "macos")]
fn app_icon(bundle: &str) -> Option<cpui::Bitmap> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSRect, NSSize, NSString};

    let workspace = NSWorkspace::sharedWorkspace();
    let path = workspace
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?
        .path()?;
    // Render just one icon at 4x instead of encoding every size in the macOS icon set.
    let icon = workspace.iconForFile(&path);
    let size = f64::from(crate::design::ICON * 4);
    let draw = block2::RcBlock::new(move |rect: NSRect| {
        icon.drawInRect(rect);
        objc2::runtime::Bool::YES
    });
    let thumbnail =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(size, size), false, &draw);
    let data = thumbnail.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&data)?;
    // SAFETY: An empty dictionary contains no keys or values of an incompatible type.
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?
    };
    cpui::Bitmap::from_png(&png.to_vec()).ok()
}

#[derive(Clone, Copy)]
pub enum Project {
    Editor,
    Folder,
    Copy,
}

impl Project {
    pub fn icon(self, prefs: &Prefs) -> IconSource {
        #[cfg(target_os = "macos")]
        {
            use std::sync::LazyLock;
            const COUNT: usize = crate::editor::Kind::ALL.len();
            static EDITORS: [std::sync::OnceLock<Option<cpui::Bitmap>>; COUNT] =
                [const { std::sync::OnceLock::new() }; COUNT];
            static FINDER: LazyLock<Option<cpui::Bitmap>> =
                LazyLock::new(|| app_icon("com.apple.finder"));
            let bitmap = match self {
                Self::Editor => {
                    let editor = &prefs.settings.editor;
                    EDITORS[editor.kind as usize]
                        .get_or_init(|| app_icon(editor.bundle()))
                        .as_ref()
                }
                Self::Folder => FINDER.as_ref(),
                Self::Copy => None,
            };
            if let Some(image) = bitmap {
                return image.into();
            }
        }
        if matches!(self, Self::Editor)
            && prefs.settings.editor.kind == crate::editor::Kind::Antigravity
        {
            return crate::agent::icon("antigravity", false);
        }
        match self {
            Self::Editor => I::ExternalLink,
            Self::Folder => I::FolderOpen,
            Self::Copy => I::Copy,
        }
        .into()
    }

    pub fn run(self, ui: &mut Ui, path: &str, prefs: &Prefs) {
        if path.is_empty() || !Path::new(path).is_absolute() {
            ui.toast(tr!("project-folder-required"));
            return;
        }
        if matches!(self, Self::Copy) {
            ui.copy_text(path);
            ui.toast(tr!("absolute-path-copied"));
            return;
        }
        if !prefs.host.is_empty() {
            ui.toast(tr!("remote-copy-only"));
            return;
        }
        if matches!(self, Self::Editor) {
            prefs.settings.editor.open(ui, Path::new(path), None);
            return;
        }
        if !Path::new(path).exists() {
            ui.toast(tr!("missing-file-or-folder"));
            return;
        }
        let mut launch = Command::new(if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else if cfg!(windows) {
            "explorer.exe"
        } else {
            "xdg-open"
        });
        if !launch
            .arg(path)
            .status()
            .is_ok_and(|s| cfg!(windows) || s.success())
        {
            ui.toast(tr!("launch-failed"));
        }
    }
}

pub fn project_menu(ui: &mut Ui, path: &str, prefs: &Prefs) {
    let remote = !prefs.host.is_empty();
    for (command, index) in [
        (Project::Editor, 6),
        (Project::Folder, 5),
        (Project::Copy, 4),
    ] {
        if !matches!(command, Project::Copy) && remote {
            continue;
        }
        let shortcut = hint(ui, prefs, path, index);
        if ui
            .menu_item(binding_label(&prefs.settings, index))
            .icon(command.icon(prefs))
            .when_some(shortcut, |item, key| item.shortcut(key))
            .clicked()
        {
            command.run(ui, path, prefs);
        }
    }
}

type Binding = (fn() -> &'static str, &'static str);
// Indices are saved in Settings.keys. Append new bindings to keep existing overrides valid.
pub const SEND_OR_STEER: usize = 10;
pub const NEW_LINE: usize = 11;
pub const QUEUE_ONLY: usize = 12;
pub const COMPOSER_KEYS: [usize; 3] = [SEND_OR_STEER, NEW_LINE, QUEUE_ONLY];

pub const BINDINGS: [Binding; 13] = [
    (|| tr!("new-chat"), "N"),
    (|| tr!("search"), "F"),
    (|| tr!("toggle-sidebar"), "B"),
    (|| tr!("switch-sidebar-view"), "⇧A"),
    (|| tr!("copy-absolute-path"), "⇧C"),
    (
        || {
            if cfg!(target_os = "macos") {
                tr!("show-in-finder")
            } else {
                tr!("show-in-folder")
            }
        },
        "⇧O",
    ),
    (|| tr!("open-in-external-editor"), "⇧E"),
    (|| tr!("git-worktrees"), "⇧G"),
    (|| tr!("open-bots-sidebar"), "⇧J"),
    (|| tr!("search"), "K"),
    (|| tr!("send-or-steer"), "mod-enter"),
    (|| tr!("new-line"), "shift-enter"),
    (|| tr!("queue-only"), "alt-enter"),
];

pub fn binding_label(s: &crate::workspace::Settings, index: usize) -> String {
    if index == 6 {
        s.editor.label()
    } else {
        (BINDINGS[index].0)().to_owned()
    }
}

pub fn key(s: &crate::workspace::Settings, i: usize) -> &str {
    s.keys.get(&i).map(String::as_str).unwrap_or(BINDINGS[i].1)
}

pub fn key_label(s: &crate::workspace::Settings, i: usize) -> String {
    if cfg!(target_os = "macos") && !COMPOSER_KEYS.contains(&i) {
        return format!("⌘ {}", key(s, i));
    }
    shortcut(s, i).map_or_else(String::new, |sc| sc.to_string().replace('↩', " Enter"))
}

pub fn search_shortcut(s: &crate::workspace::Settings) -> Option<Shortcut> {
    shortcut(s, 9).or_else(|| shortcut(s, 1))
}

pub fn shortcut(s: &crate::workspace::Settings, i: usize) -> Option<Shortcut> {
    let value = key(s, i);
    if COMPOSER_KEYS.contains(&i) {
        return Shortcut::parse(value);
    }
    let letter = value.chars().last().filter(char::is_ascii_alphanumeric)?;
    let shortcut = Shortcut::command(letter.to_ascii_lowercase());
    Some(if value.starts_with('⇧') {
        shortcut.shift()
    } else {
        shortcut
    })
}

pub fn hint(ui: &Ui, prefs: &Prefs, path: &str, i: usize) -> Option<Shortcut> {
    // Global keyboard actions always target the selected checkout.
    // Reserve space for the adjoining submenu at the smallest window sizes.
    if path != prefs.folder || ui.window_size().0 < (d::SIDEBAR_MIN + d::CHAT_MIN) as f32 {
        return None;
    }
    shortcut(&prefs.settings, i)
}

pub fn pressed(ui: &mut Ui, m: &Model, i: usize) -> bool {
    let s = &m.prefs.settings;
    let Some(shortcut) = shortcut(s, i) else {
        return false;
    };
    // CPUI reserves Cmd+A and Cmd+C for editors even when Shift is pressed.
    let value = key(s, i);
    if matches!(value, "⇧A" | "⇧C") && ui.input().shortcuts.contains(&shortcut) {
        ui.take_key(if value == "⇧A" {
            cpui::Key::SelectAll
        } else {
            cpui::Key::Copy
        });
        return true;
    }
    ui.shortcut_pressed(shortcut)
}
