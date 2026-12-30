use super::{Mode, PERIOD, Ui};
use helmr_client::updates::{BUNDLED_VERSION, CoreStatus};
use std::{
    process::Command,
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Status,
    Check,
    Install,
    Preserve,
}

// Read the optional timestamp even when linked against an older helmr-client.
#[derive(serde::Deserialize)]
struct Report {
    checked_at: Option<u64>,
    #[serde(flatten)]
    status: CoreStatus,
}

fn run(action: Action, proxy: &crate::proxy::Settings) -> Result<Report, String> {
    let mut cmd = Command::new(helmr_client::core_path().ok_or(tr!("local-core-not-found"))?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.arg("update");
    if action != Action::Status {
        proxy.configure_update(
            &mut cmd,
            super::ENDPOINT.unwrap_or("https://helmr.wu-clan.cc/updates"),
        )?;
    }
    match action {
        Action::Status => {
            cmd.arg("--status");
        }
        Action::Check => {
            cmd.arg("--check");
        }
        Action::Preserve => {
            cmd.arg("--preserve");
        }
        Action::Install => {}
    }
    let output = cmd.output().map_err(|_| tr!("core-update-launch-failed"))?;
    if !output.status.success() {
        let msg = String::from_utf8_lossy(&output.stderr);
        return Err(msg
            .trim()
            .trim_start_matches("Error: ")
            .chars()
            .take(160)
            .collect());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| tr!("core-version-failed").to_owned())
}

pub(super) fn preserve(
    target: Option<&super::BundledCore>,
    proxy: &crate::proxy::Settings,
) -> Result<(), &'static str> {
    if std::env::var_os("HELMR_CORE").is_some() {
        return Ok(());
    }
    let target = target.ok_or(tr!("core-compatibility-unknown"))?;
    if target.protocol != helmr_protocol::VERSION {
        return Err(tr!("core-protocol-change"));
    }
    if target.version != BUNDLED_VERSION {
        run(Action::Preserve, proxy).map_err(|_| tr!("core-preserve-failed"))?;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Core {
    pub mode: Mode,
    pub status: Option<CoreStatus>,
    pub checked: Option<SystemTime>,
    pub error: Option<String>,
    worker: Option<(Action, mpsc::Receiver<Result<Report, String>>)>,
    next: Option<Instant>,
    refreshed: Option<Instant>,
    running: Option<String>,
}

impl Core {
    pub fn observe_version(&mut self, ui: &mut Ui, version: Option<String>) {
        if let Some(version) = version {
            if self
                .running
                .as_ref()
                .is_some_and(|previous| *previous != version)
            {
                ui.toast(tr!("core-updated", v = version.as_str()));
            }
            self.running = Some(version);
        }
    }

    pub fn enabled(&self) -> bool {
        super::PUBLIC_KEY.is_some()
            && std::env::var_os("HELMR_CORE").is_none()
            && self.status.as_ref().is_none_or(|s| s.enabled)
    }

    pub fn action(&self) -> Option<Action> {
        self.worker.as_ref().map(|(action, _)| *action)
    }

    pub fn version<'a>(&'a self, running: Option<&'a str>) -> &'a str {
        running
            .or_else(|| {
                self.status
                    .as_ref()
                    .map(|s| s.running.as_deref().unwrap_or(&s.installed))
            })
            .unwrap_or(BUNDLED_VERSION)
    }

    pub fn available(&self) -> Option<&str> {
        self.status.as_ref()?.available.as_deref()
    }

    pub fn can_start(&self, action: Action) -> bool {
        // A manual check returns a fresh status, so it may supersede a read of the cache.
        self.enabled()
            && match self.action() {
                None => true,
                Some(Action::Status) => action == Action::Check,
                Some(_) => false,
            }
    }

    pub fn start(&mut self, ui: &Ui, action: Action, proxy: &crate::proxy::Settings) {
        if !self.can_start(action) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker = Some((action, rx));
        if action != Action::Status {
            self.error = None;
        }
        let wake = ui.waker();
        let proxy = proxy.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run(action, &proxy));
            wake.wake();
        });
    }

    pub fn tick(&mut self, ui: &mut Ui) {
        if !self.enabled() {
            return;
        }
        let now = Instant::now();
        if let Some((action, worker)) = &self.worker {
            let result = match worker.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(tr!("core-update-interrupted").into()),
                Ok(result) => result,
            };
            let action = *action;
            self.worker = None;
            self.refreshed = Some(now);
            match result {
                Ok(Report { status, checked_at }) => {
                    if let Some(time) = checked_at {
                        self.checked =
                            SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(time));
                    } else if action != Action::Status {
                        self.checked = Some(SystemTime::now());
                    }
                    if let Some(v) = &status.available
                        && action == Action::Status
                        && self.mode != Mode::Off
                        && self.available() != Some(v)
                    {
                        ui.toast(tr!("core-update-available", v = v));
                    }
                    if action != Action::Status || self.status.is_none() {
                        self.error = None;
                    }
                    self.status = Some(status);
                }
                Err(err) => self.error = Some(err),
            }
        }
        // Read the holder's cached offer only. It owns automatic Core network checks.
        let next = self.next.get_or_insert(now + Duration::from_secs(45));
        if now >= *next {
            *next = now + PERIOD;
            self.start(ui, Action::Status, &Default::default());
        }
        ui.request_repaint_after(self.next.unwrap().saturating_duration_since(now));
    }

    pub fn refresh(&mut self, ui: &Ui) {
        if self
            .refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
        {
            self.start(ui, Action::Status, &Default::default());
        }
    }
}
