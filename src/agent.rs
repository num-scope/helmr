//! Agent identity comes from the core provider ID, independent of model or endpoint.
use crate::{I, design as d, provider_name};
use cpui::{Bitmap, Color, IconSource, Ui};
use std::sync::LazyLock;

pub fn icon(provider: &str, dark: bool) -> IconSource {
    // Clones share pixels and CPUI's scaled image cache across windows and frames.
    macro_rules! logo {
        ($file:literal) => {{
            static IMAGE: LazyLock<Bitmap> = LazyLock::new(|| {
                Bitmap::from_png(include_bytes!(concat!("../assets/agents/", $file)))
                    .expect(concat!("invalid bundled agent logo: ", $file))
            });
            IconSource::from(&*IMAGE)
        }};
    }
    match provider {
        "openai" if dark => logo!("dark-openai.png"),
        "openai" => logo!("light-openai.png"),
        "deepseek" => logo!("light-deepseek-color.png"),
        "minimax" => logo!("light-minimax-color.png"),
        "qwen" => logo!("light-qwen-color.png"),
        "codex" => logo!("codex.png"),
        "antigravity" => logo!("antigravity.png"),
        "grok" if dark => logo!("grok-dark.png"),
        "grok" => logo!("grok-light.png"),
        "pi" if dark => logo!("pi-dark.png"),
        "pi" => logo!("pi-light.png"),
        "claude" | "claude-code" => logo!("claude.png"),
        _ => I::Cpu.into(),
    }
}

pub fn menu_item(ui: &mut Ui, provider: &str, selected: bool) -> bool {
    let mark = icon(provider, ui.theme().is_dark());
    ui.menu_item(provider_name(provider))
        .icon(mark)
        .checked(selected)
        .clicked()
}

pub fn mark(ui: &mut Ui, provider: &str) {
    let t = ui.theme();
    draw(ui, icon(provider, t.is_dark()), t.muted_foreground);
}

pub fn draw(ui: &mut Ui, source: IconSource, color: Color) {
    match source {
        IconSource::Bitmap(image) => {
            ui.image(&image).size(d::ICON, d::ICON);
        }
        IconSource::Named(name) => {
            ui.icon(name).size(d::ICON).text_color(color);
        }
        _ => {}
    }
}
