use crate::i18n::Language;
use objc2::{ClassType, MainThreadOnly, define_class, rc::Retained, sel};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSObject, NSString};
use std::{
    env, fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default)]
pub struct Menu {
    item: Option<Retained<NSMenuItem>>,
    language: Option<Language>,
}

impl Menu {
    pub fn sync(&mut self, language: Language) {
        if self.language == Some(language) {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if self.item.is_none() {
            // Winit creates the standard application menu during launch, before the first frame.
            let Some(menu) = NSApplication::sharedApplication(mtm)
                .mainMenu()
                .and_then(|bar| bar.itemAtIndex(0))
                .and_then(|app| app.submenu())
            else {
                return;
            };
            let item = NSMenuItem::new(mtm);
            // SAFETY: The class object lives for the entire process and implements this action.
            unsafe {
                item.setTarget(Some(HelmrCliInstaller::class().as_ref()));
                item.setAction(Some(sel!(installHelmr:)));
            }
            menu.insertItem_atIndex(&item, menu.numberOfItems().min(1));
            self.item = Some(item);
        }
        self.item
            .as_ref()
            .unwrap()
            .setTitle(&NSString::from_str(tr!("install-cli-menu")));
        self.language = Some(language);
    }
}

define_class!(
    // SAFETY: Stateless NSObject subclass with a single AppKit menu action.
    #[unsafe(super = NSObject)]
    struct HelmrCliInstaller;

    impl HelmrCliInstaller {
        #[unsafe(method(installHelmr:))]
        fn install(sender: &NSMenuItem) {
            let mtm = sender.mtm();
            if let Err(message) = prompt(mtm) {
                alert(mtm, tr!("install-cli-failed"), &message).runModal();
            }
        }
    }
);

fn alert(mtm: MainThreadMarker, title: &str, detail: &str) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(detail));
    alert
}

const SYSTEM_BIN: &str = "/usr/local/bin";

fn destination(source: &Path) -> PathBuf {
    let system = Path::new(SYSTEM_BIN).join("helmr");
    if let Some(home) = env::home_dir() {
        let bin = home.join(".local/bin");
        let local = bin.join("helmr");
        if fs::read_link(&local).is_ok_and(|p| p == source) {
            return local;
        }
        if !fs::read_link(&system).is_ok_and(|p| p == source)
            && env::var_os("PATH").is_some_and(|path| env::split_paths(&path).any(|p| p == bin))
        {
            return local;
        }
    }
    system
}

fn prompt(mtm: MainThreadMarker) -> Result<(), String> {
    let executable = env::current_exe().map_err(|e| e.to_string())?;
    let source = executable.with_file_name("helmr");
    if !source.ends_with("Contents/MacOS/helmr")
        || !fs::metadata(&source).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    {
        return Err(tr!("install-cli-missing").into());
    }
    let link = destination(&source);
    let path = link.display().to_string();
    if !fs::read_link(&link).is_ok_and(|p| p == source) {
        if link.symlink_metadata().is_ok() {
            return Err(tr!("install-cli-conflict", path = path));
        }
        let confirm = alert(
            mtm,
            tr!("install-cli-title"),
            &tr!("install-cli-detail", path = path.as_str()),
        );
        confirm.addButtonWithTitle(&NSString::from_str(tr!("install-cli-confirm")));
        confirm.addButtonWithTitle(&NSString::from_str(tr!("cancel")));
        if confirm.runModal() != NSAlertFirstButtonReturn {
            return Ok(());
        }
        if !install(&source, &link).map_err(|e| format!("{}\n{e}", link.display()))? {
            return Ok(());
        }
    }
    alert(
        mtm,
        tr!("install-cli-ready"),
        &tr!("install-cli-success", path = path),
    )
    .runModal();
    Ok(())
}

fn install(source: &Path, link: &Path) -> io::Result<bool> {
    let bin = link.parent().unwrap();
    match fs::create_dir_all(bin).and_then(|_| symlink(source, link)) {
        Ok(()) => return Ok(true),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied && bin == Path::new(SYSTEM_BIN) => {}
        Err(e) => return Err(e),
    }

    // Keep the privileged destination fixed. Pass the bundle path as data, never as script text.
    let result = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(r#"on run argv
            try
                do shell script "/bin/mkdir -p /usr/local/bin && /bin/ln -s " & quoted form of (item 1 of argv) & " /usr/local/bin/" with administrator privileges
            on error number -128
                return "cancel"
            end try
        end run"#)
        .arg(source)
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&result.stderr)));
    }
    Ok(result.stdout != b"cancel\n")
}
