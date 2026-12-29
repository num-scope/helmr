//! The macOS development launcher sends one byte after each successful build.
use crate::Model;
use std::{
    io::Read,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

static LISTEN: Once = Once::new();
static READY: AtomicBool = AtomicBool::new(false);
static RESTART: AtomicBool = AtomicBool::new(false);

pub fn reload<'a>(ui: &mut cpui::Ui, modal: bool, mut hosts: impl Iterator<Item = &'a Model>) {
    LISTEN.call_once(|| {
        if std::env::var_os("HELMR_DEV_RELOAD").is_none() {
            return;
        }
        let wake = ui.waker();
        std::thread::spawn(move || {
            let mut pipe = std::io::stdin().lock();
            while let Ok(1..) = pipe.read(&mut [0; 64]) {
                READY.store(true, Relaxed);
                wake.wake();
            }
        });
    });
    if !READY.load(Relaxed) || modal || !ui.input().preedit.is_empty() {
        return;
    }
    if hosts.any(|m| {
        m.installing
            || m.saving_bot
            || !m.pending.is_empty()
            || !m.quotes.is_empty()
            || m.drafts.values().any(|text| !text.is_empty())
            || m.files.values().any(|paths| !paths.is_empty())
            || m.answers.values().any(|text| !text.is_empty())
    }) {
        return;
    }
    RESTART.store(true, Relaxed);
    ui.quit();
}

pub fn finish() {
    if RESTART.load(Relaxed) {
        // The launcher treats a normal quit as a request to stop watching.
        std::process::exit(75);
    }
}
