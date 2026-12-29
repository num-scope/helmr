//! The installer owns replacement and rollback. Only accept feeds signed by the release job.
use base64::{Engine, engine::general_purpose::STANDARD};
use cpui::Ui;
use ed25519_dalek::{Signature, VerifyingKey};
use helmr_client::updates::{Component, Mode};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, SystemTime},
};
use velopack::{
    Error, UpdateCheck, UpdateInfo, UpdateManager, VelopackAsset, VelopackAssetFeed,
    bundle::Manifest, sources::UpdateSource,
};

mod core;
mod view;

const ENDPOINT: Option<&str> = option_env!("HELMR_UPDATE_URL");
const PUBLIC_KEY: Option<&str> = option_env!("HELMR_UPDATE_PUBLIC_KEY");
const PERIOD: Duration = Duration::from_secs(24 * 3600);

struct SignedSource {
    base: String,
    key: VerifyingKey,
    agent: ureq::Agent,
}

#[derive(serde::Deserialize)]
struct Envelope {
    feed: String,
    signature: String,
}

impl SignedSource {
    fn verify(&self, bytes: &[u8], channel: &str, app: &str) -> Result<VelopackAssetFeed, Error> {
        let envelope: Envelope = serde_json::from_slice(bytes)?;
        let invalid = || Error::InvalidPackage("invalid signed release feed".into());
        let raw = STANDARD.decode(envelope.signature).map_err(|_| invalid())?;
        let signature = Signature::from_slice(&raw).map_err(|_| invalid())?;
        let message = format!("helmr-v1\n{channel}\n{}", envelope.feed);
        self.key
            .verify_strict(message.as_bytes(), &signature)
            .map_err(|_| invalid())?;
        let feed: VelopackAssetFeed = serde_json::from_str(&envelope.feed)?;
        if feed.Assets.len() != 1
            || feed.Assets.iter().any(|asset| {
                asset.PackageId != app
                    || asset.Type != "Full"
                    || asset.Size == 0
                    || asset.SHA256.len() != 64
                    || !asset.SHA256.bytes().all(|b| b.is_ascii_hexdigit())
                    || !asset.FileName.ends_with(".nupkg")
                    || !asset
                        .FileName
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
            })
        {
            return Err(invalid());
        }
        Ok(feed)
    }
}

impl UpdateSource for SignedSource {
    fn get_release_feed(
        &self,
        channel: &str,
        app: &Manifest,
        _: &str,
    ) -> Result<VelopackAssetFeed, Error> {
        let url = format!("{}/latest/{channel}.json", self.base);
        let bytes = self
            .agent
            .get(&url)
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .call()
            .map_err(|e| Error::Other(e.to_string()))?
            .body_mut()
            .with_config()
            .limit(512 * 1024)
            .read_to_vec()
            .map_err(|e| Error::Other(e.to_string()))?;
        self.verify(&bytes, channel, &app.id)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        file: &Path,
        progress: Option<mpsc::Sender<i16>>,
    ) -> Result<(), Error> {
        let url = format!("{}/v{}/{}", self.base, asset.Version, asset.FileName);
        let mut response = self.agent.get(&url).call()?;
        let mut reader = response.body_mut().with_config().limit(asset.Size).reader();
        let mut output = std::fs::File::create(file)?;
        if std::io::copy(&mut reader, &mut output)? != asset.Size {
            return Err(Error::InvalidPackage("unexpected package size".into()));
        }
        if let Some(tx) = progress {
            let _ = tx.send(100);
        }
        Ok(())
    }
}

struct Package {
    manager: UpdateManager,
    info: Box<UpdateInfo>,
    downloaded: bool,
}

fn check(download: bool, proxy: &crate::proxy::Settings) -> Result<Option<Package>, &'static str> {
    let key = PUBLIC_KEY
        .and_then(|v| STANDARD.decode(v).ok())
        .and_then(|b| VerifyingKey::from_bytes(b.as_slice().try_into().ok()?).ok())
        .ok_or(tr!("invalid-update-public-key"))?;
    let base = ENDPOINT
        .filter(|v| v.starts_with("https://"))
        .ok_or(tr!("invalid-update-url"))?
        .trim_end_matches('/');
    let source = SignedSource {
        base: base.to_owned(),
        agent: ureq::Agent::config_builder()
            .proxy(proxy.resolve(base, false)?)
            .https_only(true)
            .build()
            .into(),
        key,
    };
    let manager = UpdateManager::new(source, None, None).map_err(|_| tr!("enable-updates-hint"))?;
    let status = manager.check_for_updates().map_err(|e| match e {
        Error::InvalidPackage(_) => tr!("signature-invalid"),
        _ => tr!("update-check-failed"),
    })?;
    match status {
        UpdateCheck::UpdateAvailable(info) => {
            if download {
                manager
                    .download_updates(&info, None)
                    .map_err(|_| tr!("download-failed"))?;
            }
            Ok(Some(Package {
                manager,
                info,
                downloaded: download,
            }))
        }
        UpdateCheck::NoUpdateAvailable => Ok(None),
        UpdateCheck::RemoteIsEmpty => Err(tr!("release-unavailable")),
    }
}

fn install(Package { manager, info, .. }: &Package) -> Result<(), &'static str> {
    use sha2::{Digest, Sha256};
    use velopack::locator::{LocationContext, auto_locate_app_manifest};

    // Velopack may reuse an already cached file. Recheck it before stopping the daemon.
    let asset = &info.TargetFullRelease;
    let dir = auto_locate_app_manifest(LocationContext::FromCurrentExe)
        .map_err(|_| tr!("update-folder-missing"))?
        .get_packages_dir();
    let mut file = std::fs::File::open(dir.join(&asset.FileName))
        .map_err(|_| tr!("update-package-missing"))?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut file, &mut hash).map_err(|_| tr!("update-package-unreadable"))?;
    drop(file);
    if size != asset.Size || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&asset.SHA256) {
        return Err(tr!("verification-failed"));
    }
    let exe = std::env::current_exe().map_err(|_| tr!("executable-missing"))?;
    let mut cmd = std::process::Command::new(
        exe.with_file_name(format!("helmr-core{}", std::env::consts::EXE_SUFFIX)),
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if !cmd.arg("stop-if-idle").status().is_ok_and(|s| s.success()) {
        return Err(tr!("core-busy"));
    }
    manager
        .apply_updates_and_restart(&**info)
        .map_err(|_| tr!("updater-launch-failed"))
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Check,
    Download,
    Install,
}

struct Worker {
    action: Action,
    result: mpsc::Receiver<Result<Option<Package>, &'static str>>,
}

#[derive(Default)]
pub struct Updates {
    mode: Mode,
    core: core::Core,
    initialized: bool,
    next: Option<SystemTime>,
    checked: Option<SystemTime>,
    worker: Option<Worker>,
    package: Option<Package>,
    error: Option<&'static str>,
    pub unsaved: bool,
}

impl Updates {
    pub fn tick(&mut self, ui: &mut Ui, proxy: &crate::proxy::Settings) {
        if PUBLIC_KEY.is_none() {
            return;
        }
        if !self.initialized {
            if let Some(home) = helmr_protocol::home() {
                self.mode = Component::Desktop.mode(&home);
                self.core.mode = Component::Core.mode(&home);
            }
            self.initialized = true;
        }
        self.core.tick(ui);
        if ENDPOINT.is_none() {
            return;
        }
        let now = SystemTime::now();
        if let Some(worker) = &self.worker {
            let result = match worker.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(tr!("update-interrupted")),
                Ok(r) => r,
            };
            let action = worker.action;
            self.worker = None;
            match result {
                Ok(package) if action != Action::Install => {
                    self.checked = Some(now);
                    if let Some(new) = &package {
                        let version = &new.info.TargetFullRelease.Version;
                        let previous = self
                            .package
                            .as_ref()
                            .filter(|p| p.info.TargetFullRelease.Version == *version);
                        if previous.is_none_or(|p| !p.downloaded && new.downloaded) {
                            let state = if new.downloaded {
                                tr!("app-downloaded")
                            } else {
                                tr!("app-available")
                            };
                            ui.toast(format!("Helmr {version} {state}"));
                        }
                        if new.downloaded || previous.is_none_or(|p| !p.downloaded) {
                            self.package = package;
                        }
                    } else {
                        self.package = None;
                    }
                }
                Ok(_) => {}
                Err(message) => self.error = Some(message),
            }
        }
        if self.mode == Mode::Off {
            return;
        }
        // Shared by all windows. Opening Settings must never start a second check.
        if self.next.is_none_or(|next| next <= now) {
            self.start(ui, Action::Check, proxy);
        }
        if let Some(next) = self.next {
            ui.request_repaint_after(next.duration_since(now).unwrap_or_default());
        }
    }

    fn start(&mut self, ui: &Ui, action: Action, proxy: &crate::proxy::Settings) {
        if self.worker.is_some() {
            return;
        }
        self.next = Some(SystemTime::now() + PERIOD);
        let download = action == Action::Download || self.mode == Mode::Auto;
        let package = if action == Action::Install {
            self.package.take()
        } else {
            None
        };
        let (tx, result) = mpsc::channel();
        self.worker = Some(Worker { action, result });
        self.error = None;
        let proxy = proxy.clone();
        let wake = ui.waker();
        std::thread::spawn(move || {
            let result = if let Some(package) = package {
                helmr_client::pause_for_update(true);
                let result = install(&package);
                helmr_client::pause_for_update(false);
                result.map(|()| None)
            } else {
                check(download, &proxy)
            };
            let _ = tx.send(result);
            wake.wake();
        });
    }
}

#[test]
fn release_feed_is_bound_to_the_platform_and_content() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[41; 32]);
    let source = SignedSource {
        base: String::new(),
        agent: ureq::Agent::new_with_defaults(),
        key: key.verifying_key(),
    };
    let feed = serde_json::json!({"Assets": [{
        "PackageId": "Helmr", "Type": "Full", "Version": "1.2.3", "FileName": "Helmr-1.2.3-win-x64-full.nupkg",
        "Size": 512, "SHA256": "ab".repeat(32)
    }]}).to_string();
    let message = format!("helmr-v1\nwin-x64\n{feed}");
    let signature = STANDARD.encode(key.sign(message.as_bytes()).to_bytes());
    let data = serde_json::json!({"feed":feed,"signature":signature}).to_string();
    assert!(source.verify(data.as_bytes(), "win-x64", "Helmr").is_ok());
    assert!(
        source
            .verify(data.as_bytes(), "linux-x64", "Helmr")
            .is_err()
    );
    let changed = data.replace("1.2.3", "1.2.4");
    assert!(
        source
            .verify(changed.as_bytes(), "win-x64", "Helmr")
            .is_err()
    );
}
