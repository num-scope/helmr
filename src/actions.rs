//! Project actions target the actual checkout that owns the clicked row.
use crate::{I, Model, Prefs, design as d};
use cpui::{IconSource, Shortcut, Ui};
use std::{path::Path, process::Command};

const WINC_ID: &str = "com.deeix.winc";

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
    WinC,
    Folder,
    Copy,
}

impl Project {
    pub fn icon(self) -> IconSource {
        #[cfg(target_os = "macos")]
        {
            use std::sync::LazyLock;
            static WINC: LazyLock<Option<cpui::Bitmap>> = LazyLock::new(|| app_icon(WINC_ID));
            static FINDER: LazyLock<Option<cpui::Bitmap>> =
                LazyLock::new(|| app_icon("com.apple.finder"));
            let bitmap = match self {
                Self::WinC => WINC.as_ref(),
                Self::Folder => FINDER.as_ref(),
                Self::Copy => None,
            };
            if let Some(image) = bitmap {
                return image.into();
            }
        }
        match self {
            Self::WinC => I::ExternalLink,
            Self::Folder => I::FolderOpen,
            Self::Copy => I::Copy,
        }
        .into()
    }

    pub fn run(self, ui: &mut Ui, path: &str, remote: bool) {
        if path.is_empty() || !Path::new(path).is_absolute() {
            ui.toast("请先选择项目目录");
            return;
        }
        if matches!(self, Self::Copy) {
            ui.copy_text(path);
            ui.toast("已复制绝对路径");
            return;
        }
        if remote {
            ui.toast("远程目录仅支持复制路径");
            return;
        }
        if !Path::new(path).exists() {
            ui.toast("目录或文件已不存在");
            return;
        }
        let mut launch = Command::new(if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else if cfg!(windows) {
            "explorer.exe"
        } else {
            "xdg-open"
        });
        if matches!(self, Self::WinC) {
            if !cfg!(target_os = "macos") {
                ui.toast("当前系统没有 WinC 绑定");
                return;
            }
            launch.args(["-b", WINC_ID]);
        }
        if !launch
            .arg(path)
            .status()
            .is_ok_and(|s| cfg!(windows) || s.success())
        {
            ui.toast("打开失败，请检查应用是否已安装");
        }
    }
}

pub fn project_menu(ui: &mut Ui, path: &str, prefs: &Prefs) {
    let remote = !prefs.host.is_empty();
    for (command, index) in [(Project::WinC, 6), (Project::Folder, 5), (Project::Copy, 4)] {
        if !matches!(command, Project::Copy)
            && (remote || (index == 6 && !cfg!(target_os = "macos")))
        {
            continue;
        }
        let shortcut = hint(ui, prefs, path, index);
        if ui
            .menu_item(BINDINGS[index].0)
            .icon(command.icon())
            .when_some(shortcut, |item, key| item.shortcut(key))
            .clicked()
        {
            command.run(ui, path, remote);
        }
    }
}

pub const BINDINGS: [(&str, &str); 10] = [
    ("新建对话", "N"),
    ("搜索", "F"),
    ("收起或展开侧栏", "B"),
    ("切换侧栏视图", "⇧A"),
    ("复制绝对路径", "⇧C"),
    (
        if cfg!(target_os = "macos") {
            "在 Finder 中打开"
        } else {
            "在文件夹中打开"
        },
        "⇧O",
    ),
    ("在 WinC 中打开", "⇧E"),
    ("Git 工作树", "⇧G"),
    ("管理机器人", "⇧J"),
    ("搜索", "K"),
];

pub fn key(s: &crate::workspace::Settings, i: usize) -> &str {
    s.keys.get(&i).map(String::as_str).unwrap_or(BINDINGS[i].1)
}

pub fn search_keys(s: &crate::workspace::Settings) -> String {
    format!("⌘{}  /  ⌘{}", key(s, 1), key(s, 9))
}

fn shortcut(s: &crate::workspace::Settings, i: usize) -> Option<Shortcut> {
    let value = key(s, i);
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
