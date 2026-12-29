//! HTML previews leave the app only on a user click. Never render a page in the chat.
use super::Media;
use cpui::Ui;
use sha2::{Digest, Sha256};
use std::{
    collections::hash_map::Entry,
    io::{self, Write},
    path::Path,
};

pub(super) fn is_html(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

pub(super) fn open(ui: &mut Ui, path: &Path, fragment: Option<&str>) {
    if !path.is_file() {
        ui.toast(tr!("file-not-found"));
        return;
    }
    let result = std::path::absolute(path).and_then(|path| {
        let mut url = url::Url::from_file_path(path).map_err(|_| io::ErrorKind::InvalidInput)?;
        url.set_fragment(fragment);
        webbrowser::open(url.as_str())
    });
    if result.is_err() {
        ui.toast(tr!("html-preview-failed"));
    }
}

impl Media {
    pub fn preview_html(&mut self, ui: &mut Ui, source: &str) {
        match self.html_file(source) {
            Ok(path) => open(ui, path, None),
            Err(_) => {
                ui.toast(tr!("html-preview-failed"));
            }
        }
    }

    // Keep the file alive for browser reloads. TempPath removes it when Media is dropped.
    fn html_file(&mut self, source: &str) -> io::Result<&Path> {
        let key = Sha256::digest(source).into();
        let file = match self.html_files.entry(key) {
            Entry::Occupied(entry) if entry.get().is_file() => entry.into_mut(),
            entry => {
                let mut file = tempfile::Builder::new()
                    .prefix("helmr-")
                    .suffix(".html")
                    .tempfile()?;
                // A fragment without a charset declaration must still display UTF-8.
                if !source.starts_with('\u{feff}') {
                    file.write_all(b"\xef\xbb\xbf")?;
                }
                file.write_all(source.as_bytes())?;
                entry.insert_entry(file.into_temp_path()).into_mut()
            }
        };
        Ok(file)
    }
}

#[test]
fn html_preview_preserves_utf8_and_lasts_until_the_media_is_dropped() {
    let mut media = Media::default();
    let source = "<h1>搜索设置</h1>";
    let path = media.html_file(source).unwrap().to_owned();
    assert!(is_html(&path));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("\u{feff}{source}")
    );
    assert_eq!(media.html_file(source).unwrap(), path);
    drop(media);
    assert!(!path.exists());
}
