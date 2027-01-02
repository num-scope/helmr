use cpui::{Options, Ui};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MIN_SIZE: (u32, u32) = (740, 500);
const MAX_DIMENSION: u32 = 16_384;
const SAVE_DELAY: Duration = Duration::from_millis(400);
const RETRY_DELAY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Placement {
    size: (u32, u32),
    position: Option<(f32, f32)>,
    maximized: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            size: (1240, 800),
            position: None,
            maximized: false,
        }
    }
}

// The main window belongs to this desktop, independent of the active SSH host.
#[derive(Default)]
pub struct MainWindow {
    home: Option<PathBuf>,
    placement: Placement,
    restoring: bool,
    save_at: Option<Instant>,
}

impl MainWindow {
    pub fn load(home: Option<PathBuf>) -> Self {
        let placement = home
            .as_ref()
            .and_then(|dir| std::fs::read(dir.join("window.json")).ok())
            .and_then(|data| serde_json::from_slice::<Placement>(&data).ok())
            .filter(|p| {
                (MIN_SIZE.0..=MAX_DIMENSION).contains(&p.size.0)
                    && (MIN_SIZE.1..=MAX_DIMENSION).contains(&p.size.1)
                    && p.position
                        .is_none_or(|(x, y)| x.is_finite() && y.is_finite())
            })
            .unwrap_or_default();
        Self {
            home,
            placement,
            restoring: placement.position.is_some(),
            save_at: None,
        }
    }

    pub fn options(&self) -> Options {
        let p = self.placement;
        let mut options = Options::new("Helmr")
            .size(p.size.0, p.size.1)
            .min_size(MIN_SIZE.0, MIN_SIZE.1)
            .maximized(p.maximized);
        if let Some((x, y)) = p.position {
            options = options.position(x, y);
        }
        options
    }

    pub fn track(&mut self, ui: &mut Ui) {
        if self.home.is_none() {
            return;
        }
        // On macOS the integrated title bar disappears in native full screen.
        #[cfg(target_os = "macos")]
        if ui.title_bar_insets().height == 0. {
            return;
        }
        let mut next = self.placement;
        next.maximized = ui.window_maximized();
        if !next.maximized {
            // UI zoom affects layout size, but not the OS window or its position.
            let (w, h) = ui.window_size();
            let size = (
                (w * ui.zoom()).round() as u32,
                (h * ui.zoom()).round() as u32,
            );
            if size.0 < MIN_SIZE.0 || size.1 < MIN_SIZE.1 {
                return;
            }
            next.size = size;
            next.position = ui.window_position();
            if self.restoring {
                self.restoring = false;
                next.ensure_visible(ui);
            }
        }
        if self.placement != next {
            self.placement = next;
            self.save_at = Some(Instant::now() + SAVE_DELAY);
        }
        if self.save_at.is_some_and(|at| at <= Instant::now()) {
            self.save();
        }
        if let Some(at) = self.save_at {
            ui.request_repaint_after(at.saturating_duration_since(Instant::now()));
        }
    }

    pub fn save(&mut self) {
        let (Some(_), Some(home)) = (self.save_at, &self.home) else {
            return;
        };
        if let Ok(file) = tempfile::NamedTempFile::new_in(home)
            && serde_json::to_writer(&file, &self.placement).is_ok()
            && file.persist(home.join("window.json")).is_ok()
        {
            self.save_at = None;
        } else {
            self.save_at = Some(Instant::now() + RETRY_DELAY);
        }
    }
}

impl Drop for MainWindow {
    fn drop(&mut self) {
        self.save();
    }
}

impl Placement {
    // Check once on restore so a disconnected monitor cannot strand the title bar.
    fn ensure_visible(&mut self, ui: &mut Ui) {
        let Some((x, y)) = self.position else { return };
        let monitors = ui.monitors();
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let title = cpui::Rect::new(x, y, w, 32.);
        let visible = monitors.iter().any(|m| {
            let visible = m.work_area.intersect(title);
            visible.w >= 80. && visible.h >= 16.
        });
        if visible
            && (monitors.len() != 1 || (w <= monitors[0].bounds.w && h <= monitors[0].bounds.h))
        {
            return;
        }
        let Some(primary) = monitors.iter().find(|m| m.primary).or(monitors.first()) else {
            return;
        };
        let area = primary.work_area;
        // Filling the work area exactly can turn a restored window into a maximized one.
        let width = w.min((area.w - 32.).max(MIN_SIZE.0 as f32));
        let height = h.min((area.h - 32.).max(MIN_SIZE.1 as f32));
        if width < w || height < h {
            ui.set_window_size(width, height);
            self.size = (width as u32, height as u32);
        }
        let x = area.x + (area.w - width).max(0.) / 2.;
        let y = area.y + (area.h - height).max(0.) / 2.;
        ui.set_window_position(x, y);
        self.position = Some((x, y));
    }
}

#[test]
fn restarting_maximized_keeps_the_unzoomed_restore_bounds() {
    struct TestWindow(MainWindow);
    impl cpui::App for TestWindow {
        fn ui(&mut self, ui: &mut Ui) {
            self.0.track(ui);
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let home = Some(dir.path().to_owned());
    let mut app = TestWindow(MainWindow::load(home.clone()));
    let mut ctx = cpui::Context::new(cpui::Theme::light());
    ctx.set_title_bar_insets(cpui::TitleBarInsets::new(78., 0., 32.));
    ctx.set_zoom(1.25);
    ctx.set_window_position(Some((-1100., 80.)));
    let mut target = cpui::Offscreen::new(980., 610., 1.).unwrap();
    ctx.frame(&mut target, &mut app);
    ctx.set_window_position(Some((-1440., 0.)));
    ctx.set_window_maximized(true);
    ctx.frame(&mut target, &mut app);
    drop(app);

    let options = MainWindow::load(home).options();
    assert_eq!(options.size, (980., 610.));
    assert_eq!(options.position, Some((-1100., 80.)));
    assert!(options.maximized);
}

#[test]
fn failed_window_save_is_retried_on_exit() {
    let dir = tempfile::tempdir().unwrap();
    let home = Some(dir.path().to_owned());
    let path = dir.path().join("window.json");
    std::fs::create_dir(&path).unwrap();
    let mut window = MainWindow::load(home.clone());
    window.placement.position = Some((100., 200.));
    window.save_at = Some(Instant::now());
    window.save();
    assert!(window.save_at.unwrap() > Instant::now());

    std::fs::remove_dir(path).unwrap();
    drop(window);
    assert_eq!(
        MainWindow::load(home).options().position,
        Some((100., 200.))
    );
}
