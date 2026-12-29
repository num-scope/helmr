use crate::workspace::Settings;
use cpui::{Container, Motion, Ui};
use std::hash::Hash;

// CPUI shares both themes between windows, including scroll, popup and control motion.
pub fn sync(ui: &mut Ui, settings: &Settings) {
    let reduced = settings.reduce_motion.unwrap_or_else(|| system(ui));
    let appearance = (settings.accent, reduced);
    let changed = ui.local_mut(
        "motion-theme",
        || None,
        |last| last.replace(appearance) != Some(appearance),
    );
    if changed {
        let theme = |dark| {
            let mut theme = crate::theme(dark, settings.accent);
            if reduced {
                theme.motion = 0.;
            }
            theme
        };
        ui.set_themes(theme(false), theme(true));
    }
}

#[cfg(target_os = "macos")]
fn system(_: &mut Ui) -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(windows)]
fn system(ui: &mut Ui) -> bool {
    use windows::UI::ViewManagement::UISettings;
    ui.local("ui-settings", || UISettings::new().ok())
        .and_then(|settings| settings.AnimationsEnabled().ok())
        == Some(false)
}

#[cfg(target_os = "linux")]
fn system(ui: &mut Ui) -> bool {
    use std::sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    };
    use zbus::{
        blocking::{Proxy, connection::Builder},
        zvariant::OwnedValue,
    };

    // Keep portal I/O off the UI thread. Avoid moving anything until the first reply.
    static START: Once = Once::new();
    static REDUCED: AtomicBool = AtomicBool::new(true);
    fn watch(wake: &cpui::Waker) -> zbus::Result<()> {
        let bus = Builder::session()?
            .method_timeout(std::time::Duration::from_secs(2))
            .build()?;
        let proxy = Proxy::new(
            &bus,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        let changes = proxy.receive_signal("SettingChanged")?;
        let read = |key| -> zbus::Result<OwnedValue> {
            // Older portals expose only Read, which returns a nested variant.
            proxy
                .call("ReadOne", &key)
                .or_else(|_| proxy.call("Read", &key))
        };
        let standard = ("org.freedesktop.appearance", "reduced-motion");
        let gnome = ("org.gnome.desktop.interface", "enable-animations");
        let (key, value) = match read(standard) {
            Ok(value) => (standard, value),
            Err(_) => (gnome, read(gnome)?),
        };
        let update = |value: OwnedValue| {
            let reduced = if key == standard {
                value.downcast_ref::<u32>() == Ok(1)
            } else {
                value.downcast_ref::<bool>() == Ok(false)
            };
            if REDUCED.swap(reduced, Ordering::Relaxed) != reduced {
                wake.wake();
            }
        };
        update(value);
        for signal in changes {
            if let Ok((group, name, value)) =
                signal.body().deserialize::<(&str, &str, OwnedValue)>()
                && (group, name) == key
            {
                update(value);
            }
        }
        Ok(())
    }
    START.call_once(|| {
        let wake = ui.waker();
        std::thread::spawn(move || {
            if watch(&wake).is_err() {
                REDUCED.store(false, Ordering::Relaxed);
                wake.wake();
            }
        });
    });
    REDUCED.load(Ordering::Relaxed)
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn system(_: &mut Ui) -> bool {
    false
}

pub fn state(ui: &mut Ui, key: impl Hash, on: bool) -> f32 {
    ui.animate(key, f32::from(on))
}

// A new CPUI animation normally starts at its target. Prime an entering subtree
// once, then let CPUI advance it across layout passes and stop at rest.
pub fn enter(ui: &mut Ui, key: impl Hash) -> f32 {
    let key = ("enter", key);
    if ui.local_mut(&key, || true, std::mem::take) {
        ui.animate_with(&key, 0., Motion::new(0.));
    }
    ui.animate_with(key, 1., Motion::new(0.18))
}

pub fn page<'u, 'a>(ui: &'u mut Ui<'a>, key: impl Hash) -> Container<'u, 'a> {
    let progress = enter(ui, key);
    ui.column()
        .opacity(0.4 + 0.6 * progress)
        .translate(0, 6. * (1. - progress))
}

#[test]
fn reducing_motion_finishes_transitions_and_keeps_progress_accessible() {
    struct Preview {
        settings: Settings,
        progress: f32,
    }
    impl cpui::App for Preview {
        fn ui(&mut self, ui: &mut Ui) {
            sync(ui, &self.settings);
            self.progress = enter(ui, "panel");
            crate::design::spinner(ui, 16, "Loading");
        }
    }

    let mut preview = Preview {
        settings: serde_json::from_str("{}").unwrap(),
        progress: 0.,
    };
    assert_eq!(preview.settings.reduce_motion, None);
    let mut ctx = cpui::Context::new(cpui::Theme::light());
    let mut screen = cpui::Offscreen::new(160., 80., 1.).unwrap();
    preview.settings.reduce_motion = Some(false);
    assert!(ctx.frame(&mut screen, &mut preview).repaint);
    assert!(preview.progress < 1.);
    preview.settings.reduce_motion = Some(true);
    ctx.frame(&mut screen, &mut preview);
    assert_eq!(preview.progress, 1.);
    assert!(!ctx.frame(&mut screen, &mut preview).repaint);
    assert!(ctx.accessibility().nodes.iter().any(|(_, node)| {
        node.role() == cpui::accesskit::Role::ProgressIndicator && node.label() == Some("Loading")
    }));
    preview.settings.reduce_motion = Some(false);
    assert!(ctx.frame(&mut screen, &mut preview).repaint);
    assert_eq!(preview.progress, 1.);
}
