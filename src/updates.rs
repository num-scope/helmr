//! The installer owns replacement and rollback. Only accept feeds signed by the release job.
use base64::{Engine, engine::general_purpose::STANDARD};
use cpui::Ui;
use ed25519_dalek::{Signature, VerifyingKey};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use velopack::{
    Error, UpdateCheck, UpdateInfo, UpdateManager, VelopackAsset, VelopackAssetFeed,
    bundle::Manifest,
    sources::{HttpSource, UpdateSource},
};

const ENDPOINT: Option<&str> = option_env!("HELMR_UPDATE_URL");
const PUBLIC_KEY: Option<&str> = option_env!("HELMR_UPDATE_PUBLIC_KEY");
const PERIOD: Duration = Duration::from_secs(6 * 3600);

struct SignedSource {
    base: String,
    key: VerifyingKey,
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
        let bytes = ureq::get(&url)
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
        HttpSource::new(format!("{}/v{}", self.base, asset.Version))
            .download_release_entry(asset, file, progress)
    }
}

type Package = (UpdateManager, Box<UpdateInfo>);

fn download() -> Result<Option<Package>, &'static str> {
    let key = PUBLIC_KEY
        .and_then(|v| STANDARD.decode(v).ok())
        .and_then(|b| VerifyingKey::from_bytes(b.as_slice().try_into().ok()?).ok())
        .ok_or("更新公钥无效")?;
    let source = SignedSource {
        base: ENDPOINT
            .filter(|v| v.starts_with("https://"))
            .ok_or("更新地址无效")?
            .trim_end_matches('/')
            .to_owned(),
        key,
    };
    let manager = UpdateManager::new(source, None, None).map_err(|_| "请使用官方安装包启用更新")?;
    let status = manager.check_for_updates().map_err(|e| match e {
        Error::InvalidPackage(_) => "更新签名或清单无效，已拒绝安装",
        _ => "检查更新失败，请稍后重试",
    })?;
    match status {
        UpdateCheck::UpdateAvailable(info) => {
            manager
                .download_updates(&info, None)
                .map_err(|_| "下载或校验失败，请重试")?;
            Ok(Some((manager, info)))
        }
        UpdateCheck::NoUpdateAvailable => Ok(None),
        UpdateCheck::RemoteIsEmpty => Err("尚未发布适用于当前系统的版本"),
    }
}

fn install((manager, info): &Package) -> Result<(), &'static str> {
    use sha2::{Digest, Sha256};
    use velopack::locator::{LocationContext, auto_locate_app_manifest};

    // Velopack may reuse an already cached file. Recheck it before stopping the daemon.
    let asset = &info.TargetFullRelease;
    let dir = auto_locate_app_manifest(LocationContext::FromCurrentExe)
        .map_err(|_| "无法定位更新目录")?
        .get_packages_dir();
    let mut file =
        std::fs::File::open(dir.join(&asset.FileName)).map_err(|_| "更新包不存在，请重新检查")?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut file, &mut hash).map_err(|_| "无法读取更新包")?;
    drop(file);
    if size != asset.Size || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&asset.SHA256) {
        return Err("更新包校验失败，已取消安装");
    }
    let exe = std::env::current_exe().map_err(|_| "找不到当前程序")?;
    let mut cmd = std::process::Command::new(
        exe.with_file_name(format!("helmr-core{}", std::env::consts::EXE_SUFFIX)),
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if !cmd.arg("stop-if-idle").status().is_ok_and(|s| s.success()) {
        return Err("后台忙或未响应，请在本机任务和审批结束后重试");
    }
    manager
        .apply_updates_and_restart(&**info)
        .map_err(|_| "更新程序启动失败，请重试")
}

#[derive(Default)]
pub struct Updates {
    next: Option<Instant>,
    worker: Option<mpsc::Receiver<Result<Option<Package>, &'static str>>>,
    package: Option<Package>,
    status: Option<&'static str>,
    pub unsaved: bool,
}

impl Updates {
    pub fn tick(&mut self, ui: &mut Ui) {
        if ENDPOINT.is_none() || PUBLIC_KEY.is_none() {
            return;
        }
        if let Some(rx) = &self.worker {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("更新进程中断"),
                Ok(r) => r,
            };
            self.worker = None;
            match result {
                Ok(Some(package)) => {
                    ui.toast(format!(
                        "Helmr {} 已下载，可在设置中重启更新",
                        package.1.TargetFullRelease.Version
                    ));
                    self.package = Some(package);
                    self.status = None;
                }
                Ok(None) => self.status = Some("已是最新版本"),
                Err(message) => self.status = Some(message),
            }
        }
        if self.package.is_some() {
            return;
        }
        let now = Instant::now();
        if self.next.is_none_or(|next| next <= now) {
            self.next = Some(now + PERIOD);
            self.start(ui, false);
        }
        ui.request_repaint_after(self.next.unwrap().saturating_duration_since(now));
    }

    fn start(&mut self, ui: &mut Ui, apply: bool) {
        let package = apply.then(|| self.package.take().unwrap());
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        self.status = Some(if apply {
            "正在准备重启…"
        } else {
            "正在检查并下载更新…"
        });
        let wake = ui.waker();
        std::thread::spawn(move || {
            let result = if let Some(package) = package {
                helmr_client::pause_for_update(true);
                let result = install(&package);
                helmr_client::pause_for_update(false);
                result.map(|()| None)
            } else {
                download()
            };
            let _ = tx.send(result);
            wake.wake();
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        use crate::design::{self as d, Typography, space};
        ui.column().w_fill().gap(space::SM).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(concat!("Helmr ", env!("CARGO_PKG_VERSION")))
                    .font_semibold()
                    .type_style(d::CONTROL);
                ui.spacer();
                if let Some((_, update)) = &self.package {
                    let label = format!("重启更新至 {}", update.TargetFullRelease.Version);
                    if ui.button(label).primary().disabled(self.unsaved).clicked() {
                        self.start(ui, true);
                    }
                } else if ENDPOINT.is_some()
                    && PUBLIC_KEY.is_some()
                    && ui
                        .button("检查更新")
                        .outline()
                        .disabled(self.worker.is_some())
                        .clicked()
                {
                    self.start(ui, false);
                }
            });
            let message = if ENDPOINT.is_none() || PUBLIC_KEY.is_none() {
                "源码构建版本未启用自动更新"
            } else if self.package.is_some() && self.unsaved {
                "重启会清除草稿，请先处理未发送的消息和附件"
            } else if self.package.is_some() {
                "更新已就绪。重启后可从原项目恢复空闲对话"
            } else {
                self.status.unwrap_or("启动时自动检查更新")
            };
            ui.text(message).type_style(d::LABEL).muted().w_fill();
        });
    }
}

#[test]
fn release_feed_is_bound_to_the_platform_and_content() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[41; 32]);
    let source = SignedSource {
        base: String::new(),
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
