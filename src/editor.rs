//! External editor preferences are local to the desktop. File names are always arguments.
use cpui::Ui;
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command};

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    #[serde(alias = "cursor", alias = "custom")]
    Winc,
    Code,
    Antigravity,
    Zed,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Winc, Self::Code, Self::Antigravity, Self::Zed];

    pub fn name(self) -> &'static str {
        match self {
            Self::Winc => "WinC",
            Self::Code => "VS Code",
            Self::Antigravity => "Antigravity IDE",
            Self::Zed => "Zed",
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Editor {
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Position {
    pub line: usize,
    pub column: Option<usize>,
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.line)?;
        if let Some(column) = self.column {
            write!(f, ":{column}")?;
        }
        Ok(())
    }
}

pub fn location(target: &str) -> (&str, Option<Position>) {
    let (mut path, fragment) = target.split_once('#').unwrap_or((target, ""));
    let positive = |v: &str| v.parse::<usize>().ok().filter(|n| *n > 0);
    let mut suffix = None;
    for _ in 0..2 {
        if let Some((base, n)) = path.rsplit_once(':')
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
        {
            path = base;
            suffix = positive(n).map(|line| Position {
                line,
                column: suffix.map(|p: Position| p.line),
            });
        } else {
            break;
        }
    }
    let mut anchor = fragment
        .trim_start_matches('L')
        .split('-')
        .next()
        .unwrap_or_default()
        .split(['C', ':']);
    let pos = anchor.next().and_then(positive).map(|line| Position {
        line,
        column: anchor.next().and_then(positive),
    });
    (path, pos.or(suffix))
}

impl Editor {
    pub fn name(&self) -> &str {
        self.kind.name()
    }

    pub fn label(&self) -> String {
        tr!("open-in-editor", editor = self.name())
    }

    #[cfg(target_os = "macos")]
    pub fn bundle(&self) -> &'static str {
        match self.kind {
            Kind::Winc => "com.deeix.winc",
            Kind::Code => "com.microsoft.VSCode",
            Kind::Antigravity => "com.google.antigravity-ide",
            Kind::Zed => "dev.zed.Zed",
        }
    }

    pub fn open(&self, ui: &mut Ui, path: &Path, pos: Option<Position>) {
        if !path.is_absolute() {
            ui.toast(tr!("path-resolution-failed"));
            return;
        }
        let Ok(meta) = path.metadata() else {
            ui.toast(tr!("file-or-directory-missing"));
            return;
        };
        if !(meta.is_file() || meta.is_dir()) {
            ui.toast(tr!("unsupported-file-type"));
            return;
        }
        let pos = pos.filter(|p| p.line > 0 && meta.is_file());
        if !self.launch(path, pos) && (pos.is_none() || !self.launch(path, None)) {
            ui.toast(tr!("editor-open-failed", editor = self.name()));
        }
    }

    #[cfg(target_os = "macos")]
    fn launch(&self, path: &Path, pos: Option<Position>) -> bool {
        let mut cmd = Command::new("/usr/bin/open");
        cmd.args(["-b", self.bundle()]);
        if let Some(pos) = pos {
            let scheme = match self.kind {
                Kind::Winc => "winc",
                Kind::Code => "vscode",
                Kind::Antigravity => {
                    let cli = Path::new(
                        "/Applications/Antigravity IDE.app/Contents/Resources/app/bin/antigravity-ide",
                    );
                    return self.launch_cli(cli, path, Some(pos))
                        || self.launch_cli(Path::new("agy-ide"), path, Some(pos));
                }
                Kind::Zed => "zed",
            };
            cmd.arg(file_url(scheme, path, pos));
        } else {
            cmd.arg(path);
        }
        cmd.status().is_ok_and(|s| s.success())
    }

    #[cfg(not(target_os = "macos"))]
    fn launch(&self, path: &Path, pos: Option<Position>) -> bool {
        let program = match self.kind {
            Kind::Winc => "winc",
            Kind::Code => "code",
            Kind::Zed => "zed",
            Kind::Antigravity => "antigravity-ide",
        };
        self.launch_cli(Path::new(program), path, pos)
            || (self.kind == Kind::Antigravity && self.launch_cli(Path::new("agy-ide"), path, pos))
    }

    fn launch_cli(&self, program: &Path, path: &Path, pos: Option<Position>) -> bool {
        let mut cmd = Command::new(program);
        if let Some(position) = pos {
            if self.kind != Kind::Zed {
                cmd.arg("--goto");
            }
            cmd.arg(format!("{}:{position}", path.display()));
        } else {
            cmd.arg(path);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                let started = std::time::Instant::now();
                let fallback = pos.map(|_| {
                    let mut plain = Command::new(program);
                    plain.arg(path);
                    plain
                });
                std::thread::spawn(move || {
                    // Retry rejected CLI arguments without reopening a later closed editor.
                    if let Ok(status) = child.wait()
                        && status.code().is_some_and(|code| code != 0)
                        && started.elapsed() < std::time::Duration::from_secs(3)
                        && let Some(mut plain) = fallback
                    {
                        let _ = plain.status();
                    }
                });
                true
            }
            Err(_) => false,
        }
    }
}

#[cfg(any(test, target_os = "macos"))]
fn file_url(scheme: &str, path: &Path, pos: Position) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    const PATH: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    let path = path.to_string_lossy();
    let escaped = utf8_percent_encode(&path, PATH);
    format!("{scheme}://file{escaped}:{pos}")
}

#[test]
fn file_positions_accept_markdown_anchors_and_cli_suffixes() {
    let pos = Position {
        line: 18,
        column: Some(4),
    };
    for input in ["src/main.rs:18:4", "src/main.rs#L18C4-L20"] {
        assert_eq!(location(input), ("src/main.rs", Some(pos)));
    }
    assert_eq!(location("note.rs#section"), ("note.rs", None));
    assert_eq!(location("note.rs:0"), ("note.rs", None));
    assert_eq!(
        file_url("winc", Path::new("/源/a b#1%.rs"), pos),
        "winc://file/%E6%BA%90/a%20b%231%25.rs:18:4"
    );
}

#[test]
fn removed_editors_load_as_default_while_supported_editors_round_trip() {
    for kind in ["cursor", "custom", "zed", "antigravity"] {
        let value = serde_json::json!({"kind": kind, "program": "/old/editor", "format": "goto"});
        let editor: Editor = serde_json::from_value(value).unwrap();
        let expected = if matches!(kind, "cursor" | "custom") {
            "winc"
        } else {
            kind
        };
        assert_eq!(
            serde_json::to_value(editor).unwrap(),
            serde_json::json!({"kind": expected})
        );
    }
}
