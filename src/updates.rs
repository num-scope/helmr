//! The installer owns replacement and rollback. Only accept feeds signed by the release job.
use base64::{Engine, engine::general_purpose::STANDARD};
use cpui::Ui;
use ed25519_dalek::{Signature, VerifyingKey};
use helmr_client::updates::{Component, Mode};
use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, OnceLock, mpsc},
    time::{Duration, Instant, SystemTime},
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
pub(crate) const DIALOG: &str = "restart-for-update";

struct SignedSource {
    base: String,
    key: VerifyingKey,
    agent: ureq::Agent,
    core: Arc<OnceLock<BundledCore>>,
    wake: cpui::Waker,
}

#[derive(Clone, serde::Deserialize)]
struct BundledCore {
    version: String,
    protocol: u32,
}

impl BundledCore {
    fn compatible(&self) -> bool {
        self.protocol == helmr_protocol::VERSION && !self.version.is_empty()
    }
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
        #[derive(serde::Deserialize)]
        struct Metadata {
            #[serde(rename = "Core")]
            core: Option<BundledCore>,
        }
        if let Some(core) = serde_json::from_str::<Metadata>(&envelope.feed)?.core {
            self.core.set(core).map_err(|_| invalid())?;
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
        let reader = response.body_mut().with_config().limit(asset.Size).reader();
        let output = std::fs::File::create(file)?;
        copy_package(reader, output, asset.Size, |percent| {
            if let Some(tx) = &progress
                && tx.send(percent).is_ok()
            {
                self.wake.wake();
            }
        })
    }
}

fn copy_package(
    mut reader: impl Read,
    mut output: impl Write,
    size: u64,
    mut progress: impl FnMut(i16),
) -> Result<(), Error> {
    let mut buf = [0; 64 * 1024];
    let mut received = 0;
    let mut last = 0;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        received += n as u64;
        if received > size {
            return Err(Error::InvalidPackage("unexpected package size".into()));
        }
        output.write_all(&buf[..n])?;
        let percent = (u128::from(received) * 100 / u128::from(size)) as i16;
        if percent != last {
            progress(percent);
            last = percent;
        }
    }
    if received != size {
        return Err(Error::InvalidPackage("unexpected package size".into()));
    }
    Ok(())
}

#[derive(Clone)]
struct Package {
    manager: UpdateManager,
    info: Box<UpdateInfo>,
    core: Option<BundledCore>,
    downloaded: bool,
}

fn prepare(
    selected: Option<Package>,
    progress: mpsc::Sender<i16>,
    wake: cpui::Waker,
    proxy: &crate::proxy::Settings,
) -> Result<Outcome, &'static str> {
    let key = PUBLIC_KEY
        .and_then(|v| STANDARD.decode(v).ok())
        .and_then(|b| VerifyingKey::from_bytes(b.as_slice().try_into().ok()?).ok())
        .ok_or(tr!("invalid-update-public-key"))?;
    let base = ENDPOINT
        .filter(|v| v.starts_with("https://"))
        .ok_or(tr!("invalid-update-url"))?
        .trim_end_matches('/');
    let core = Arc::new(OnceLock::new());
    let source = SignedSource {
        wake,
        core: core.clone(),
        base: base.to_owned(),
        agent: ureq::Agent::config_builder()
            .proxy(proxy.resolve(base, false)?)
            .https_only(true)
            .build()
            .into(),
        key,
    };
    let manager = UpdateManager::new(source, None, None).map_err(|_| tr!("enable-updates-hint"))?;
    let download = selected.is_some();
    let (info, core) = if let Some(package) = selected {
        // Download the exact signed offer shown to the user, using the current proxy.
        (package.info, package.core)
    } else {
        let status = manager.check_for_updates().map_err(|e| match e {
            Error::InvalidPackage(_) => tr!("signature-invalid"),
            _ => tr!("update-check-failed"),
        })?;
        match status {
            UpdateCheck::UpdateAvailable(info) => (info, core.get().cloned()),
            UpdateCheck::NoUpdateAvailable => return Ok(Outcome::Checked(None)),
            UpdateCheck::RemoteIsEmpty => return Err(tr!("release-unavailable")),
        }
    };
    if download {
        manager
            .download_updates(&info, Some(progress))
            .map_err(|_| tr!("download-failed"))?;
    }
    Ok(Outcome::Checked(Some(Package {
        manager,
        info,
        core,
        downloaded: download,
    })))
}

fn install(
    package: &Package,
    proxy: &crate::proxy::Settings,
    allow_core_change: bool,
) -> Result<Outcome, &'static str> {
    use sha2::{Digest, Sha256};
    use velopack::locator::{LocationContext, auto_locate_app_manifest};

    // Velopack may reuse an already cached file. Recheck it before stopping the daemon.
    let asset = &package.info.TargetFullRelease;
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
    if !allow_core_change && let Err(reason) = core::preserve(package.core.as_ref(), proxy) {
        return Ok(Outcome::ConfirmCore(reason));
    }
    let exe = std::env::current_exe().map_err(|_| tr!("executable-missing"))?;
    let bundled = exe.with_file_name(format!("helmr-core{}", std::env::consts::EXE_SUFFIX));
    let compatible =
        !allow_core_change && package.core.as_ref().is_some_and(BundledCore::compatible);
    helmr_client::pause_for_update(true);
    let result = core::prepare_restart(&bundled, compatible).and_then(|()| {
        package
            .manager
            .apply_updates_and_restart(&*package.info)
            .map(|()| Outcome::Restarting)
            .map_err(|_| tr!("updater-launch-failed"))
    });
    helmr_client::pause_for_update(false);
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Check,
    Automatic,
    Download,
    Install,
    InstallWithCore,
}

impl Action {
    fn installing(self) -> bool {
        matches!(self, Self::Install | Self::InstallWithCore)
    }
}

enum Outcome {
    Checked(Option<Package>),
    ConfirmCore(&'static str),
    Restarting,
}

struct Worker {
    action: Action,
    progress: mpsc::Receiver<i16>,
    percent: i16,
    result: mpsc::Receiver<Result<Outcome, &'static str>>,
}

#[derive(Default)]
pub struct Updates {
    mode: Mode,
    core: core::Core,
    initialized: bool,
    next: Option<SystemTime>,
    checked: Option<SystemTime>,
    last_manual_check: Option<SystemTime>,
    worker: Option<Worker>,
    package: Option<Package>,
    error: Option<&'static str>,
    reminder: Option<(String, Instant)>,
    confirm_core: Option<&'static str>,
    blocked: Option<&'static str>,
}

impl Updates {
    pub fn tick(&mut self, ui: &mut Ui, current: &crate::Model, peers: &crate::machines::Peers) {
        if PUBLIC_KEY.is_none() {
            return;
        }
        let local = if current.prefs.host.is_empty() {
            Some(current)
        } else {
            peers.get("")
        };
        self.core
            .observe_version(ui, local.and_then(|m| m.client.server_version()));
        self.poll(ui, &current.prefs.settings.proxy);
        if self.package.as_ref().is_some_and(|p| p.downloaded)
            && (ui.window() == crate::settings::window()
                || self
                    .reminder
                    .as_ref()
                    .is_some_and(|(_, at)| *at <= Instant::now()))
        {
            self.check_restart(current, peers);
        }
    }

    pub(crate) fn check_restart(&mut self, current: &crate::Model, peers: &crate::machines::Peers) {
        use helmr_protocol::Status;
        let compatible = self.confirm_core.is_none()
            && self
                .package
                .as_ref()
                .and_then(|p| p.core.as_ref())
                .is_some_and(BundledCore::compatible);
        self.blocked = std::iter::once(current)
            .chain(peers.values())
            .find_map(|model| {
                if !model.pending.is_empty()
                    || model.saving_bot
                    || !model.quotes.is_empty()
                    || model.drafts.values().any(|text| !text.trim().is_empty())
                    || model.answers.has_drafts()
                    || model.files.values().any(|files| !files.is_empty())
                {
                    return Some(tr!("pending-drafts-warning"));
                }
                if !compatible
                    && model.prefs.host.is_empty()
                    && model.online
                    && model
                        .summaries
                        .values()
                        .any(|s| matches!(s.status, Status::Working | Status::Blocked))
                {
                    return Some(tr!("restart-tasks-warning"));
                }
                None
            });
    }

    fn restart_blocker(&self) -> Option<&'static str> {
        self.blocked
            .or_else(|| self.core.action().map(|_| tr!("restart-wait-for-core")))
    }

    pub(crate) fn downloaded(&mut self, version: &str) {
        self.reminder = Some((version.to_owned(), Instant::now()));
    }

    fn poll(&mut self, ui: &mut Ui, proxy: &crate::proxy::Settings) {
        if !self.initialized {
            if let Some(home) = helmr_protocol::home() {
                self.mode = Component::Desktop.mode(&home);
                self.core.mode = Component::Core.mode(&home);
            }
            self.initialized = true;
        }
        if !self.worker.as_ref().is_some_and(|w| w.action.installing()) {
            self.core.tick(ui);
        }
        if ENDPOINT.is_none() {
            return;
        }
        let now = SystemTime::now();
        if let Some(worker) = &mut self.worker {
            if let Some(percent) = worker.progress.try_iter().last() {
                worker.percent = percent;
            }
            let result = match worker.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(tr!("update-interrupted")),
                Ok(r) => r,
            };
            let action = worker.action;
            self.worker = None;
            match result {
                Ok(Outcome::Checked(package)) => {
                    if action != Action::Download {
                        self.checked = Some(now);
                    }
                    if let Some(new) = &package {
                        let version = &new.info.TargetFullRelease.Version;
                        let previous = self
                            .package
                            .as_ref()
                            .filter(|p| p.info.TargetFullRelease.Version == *version)
                            .map(|p| p.downloaded);
                        if new.downloaded && previous != Some(true) {
                            self.downloaded(version);
                            ui.waker().wake();
                        } else if !new.downloaded && previous.is_none() {
                            self.reminder = None;
                            if action == Action::Automatic && self.mode == Mode::Notify {
                                ui.toast(format!("Helmr {version} {}", tr!("app-available")));
                            }
                        }
                        if new.downloaded || previous != Some(true) {
                            self.package = package;
                        }
                        // Keep the offer available for a manual retry if auto-download fails.
                        if action == Action::Automatic && self.mode == Mode::Auto {
                            self.start(ui, Action::Download, proxy);
                        }
                    } else {
                        self.reminder = None;
                        self.package = None;
                    }
                }
                Ok(Outcome::ConfirmCore(reason)) => {
                    self.confirm_core = Some(reason);
                    self.reminder = self
                        .package
                        .as_ref()
                        .map(|p| (p.info.TargetFullRelease.Version.clone(), Instant::now()));
                    ui.waker().wake();
                }
                Ok(Outcome::Restarting) => {}
                Err(message) => {
                    self.error = Some(message);
                    if action.installing() || action == Action::Download {
                        ui.toast(message);
                    }
                }
            }
        }
        if self.mode == Mode::Off || self.confirm_core.is_some() {
            return;
        }
        // Shared by all windows. Opening Settings must never start a second check.
        if self.next.is_none_or(|next| next <= now) {
            self.next = Some(now + PERIOD);
            self.start(ui, Action::Automatic, proxy);
        }
        if let Some(next) = self.next {
            ui.request_repaint_after(next.duration_since(now).unwrap_or_default());
        }
    }

    fn start(&mut self, ui: &Ui, action: Action, proxy: &crate::proxy::Settings) {
        if self.worker.is_some() {
            return;
        }
        let package = if action == Action::Download {
            let Some(package) = self.package.as_ref().filter(|p| !p.downloaded) else {
                return;
            };
            Some(package.clone())
        } else if action.installing() {
            if self.restart_blocker().is_some() {
                return;
            }
            let Some(package) = self.package.as_ref().filter(|p| p.downloaded) else {
                return;
            };
            self.reminder = None;
            self.confirm_core = None;
            // Keep the verified package available for retry if Core is busy.
            Some(package.clone())
        } else {
            None
        };
        let (tx, result) = mpsc::channel();
        let (progress_tx, progress) = mpsc::channel();
        self.worker = Some(Worker {
            action,
            progress,
            percent: 0,
            result,
        });
        self.error = None;
        let proxy = proxy.clone();
        let wake = ui.waker();
        if action == Action::Download {
            wake.wake();
        }
        std::thread::spawn(move || {
            let result = match package {
                Some(p) if action.installing() => {
                    install(&p, &proxy, action == Action::InstallWithCore)
                }
                selected => prepare(selected, progress_tx, wake.clone(), &proxy),
            };
            let _ = tx.send(result);
            wake.wake();
        });
    }
}

#[test]
fn download_reports_bytes_written_and_rejects_incomplete_packages() {
    let data = vec![7u8; 256 * 1024];
    let mut output = Vec::new();
    let mut progress = Vec::new();
    copy_package(&data[..], &mut output, data.len() as u64, |p| {
        progress.push(p)
    })
    .unwrap();
    assert_eq!(output, data);
    assert!(progress[0] > 0 && progress[0] < 100);
    assert!(progress.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(progress.last(), Some(&100));
    for size in [data.len() - 1, data.len() + 1] {
        assert!(copy_package(&data[..], std::io::sink(), size as u64, |_| {}).is_err());
    }
}

#[test]
fn release_feed_is_bound_to_the_platform_and_content() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[41; 32]);
    let source = SignedSource {
        base: String::new(),
        wake: cpui::Waker::new(|| {}),
        core: Default::default(),
        agent: ureq::Agent::new_with_defaults(),
        key: key.verifying_key(),
    };
    let feed = serde_json::json!({"Core":{"version":"1.1.0","protocol":1},"Assets": [{
        "PackageId": "Helmr", "Type": "Full", "Version": "1.2.3", "FileName": "Helmr-1.2.3-win-x64-full.nupkg",
        "Size": 512, "SHA256": "ab".repeat(32)
    }]}).to_string();
    let message = format!("helmr-v1\nwin-x64\n{feed}");
    let signature = STANDARD.encode(key.sign(message.as_bytes()).to_bytes());
    let data = serde_json::json!({"feed":feed,"signature":signature}).to_string();
    assert!(source.verify(data.as_bytes(), "win-x64", "Helmr").is_ok());
    assert_eq!(source.core.get().unwrap().version, "1.1.0");
    let altered = data.replace("1.1.0", "2.0.0");
    assert!(
        source
            .verify(altered.as_bytes(), "win-x64", "Helmr")
            .is_err()
    );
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
