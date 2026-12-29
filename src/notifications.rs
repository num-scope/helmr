use crate::Model;
use cpui::{Ui, Waker};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

pub struct Notice {
    pub session: Option<String>,
    pub title: &'static str,
    pub body: String,
}

#[derive(Clone, Copy, Default)]
pub enum Preview {
    #[default]
    Idle,
    Sending,
    Finished(Result<(), &'static str>, Instant),
}

#[derive(Clone, Copy, Default)]
pub struct Feedback {
    pub preview: Preview,
    pub background_error: Option<&'static str>,
}

impl Feedback {
    fn complete(&mut self, preview: bool, result: Result<(), &'static str>) {
        if preview {
            self.preview = Preview::Finished(result, Instant::now() + Duration::from_secs(12));
        } else {
            self.background_error = result.err();
        }
    }
}

#[derive(Default)]
pub struct Center {
    sender: Option<mpsc::SyncSender<(Notice, Waker)>>,
    feedback: Arc<Mutex<Feedback>>,
}

impl Center {
    pub fn dispatch(&mut self, ui: &mut Ui, m: &mut Model, current: bool) {
        if let Some(message) = m.toast.take() {
            ui.toast(message);
        }
        if m.notices.is_empty() {
            return;
        }
        if !ui.window_focused() && m.prefs.settings.attention {
            ui.request_attention(cpui::Attention::Informational);
        }
        let visible = current && ui.window_focused();
        let notices = m
            .notices
            .drain(..)
            .rev()
            .filter(|n| !visible || n.session.as_ref() != Some(&m.prefs.selected))
            .take(3)
            .collect::<Vec<_>>();
        for notice in notices.into_iter().rev() {
            self.send(ui, notice);
        }
    }

    pub fn feedback(&self, ui: &mut Ui) -> Feedback {
        let mut state = self.feedback.lock().unwrap();
        if let Preview::Finished(_, until) = state.preview {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                state.preview = Preview::Idle;
            } else {
                ui.request_repaint_after(remaining);
            }
        }
        *state
    }

    pub fn preview(&mut self, ui: &Ui) {
        {
            let mut state = self.feedback.lock().unwrap();
            if matches!(state.preview, Preview::Sending) {
                return;
            }
            state.preview = Preview::Sending;
            state.background_error = None;
        }
        self.send(
            ui,
            Notice {
                session: None,
                title: tr!("notification-preview"),
                body: tr!("notification-example").into(),
            },
        );
    }

    fn send(&mut self, ui: &Ui, mut notice: Notice) {
        notice.body = notice
            .body
            .chars()
            .filter(|c| !c.is_control())
            .take(180)
            .collect();
        let preview = notice.session.is_none();
        let sender = self.sender.get_or_insert_with(|| {
            let (tx, rx) = mpsc::sync_channel::<(Notice, Waker)>(16);
            let feedback = self.feedback.clone();
            std::thread::spawn(move || {
                for (notice, wake) in rx {
                    let result = platform::deliver(notice.title, &notice.body);
                    feedback
                        .lock()
                        .unwrap()
                        .complete(notice.session.is_none(), result);
                    wake.wake();
                }
            });
            tx
        });
        if sender.try_send((notice, ui.waker())).is_err() {
            self.feedback
                .lock()
                .unwrap()
                .complete(preview, Err(tr!("notification-busy")));
        }
    }
}
