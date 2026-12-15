//! SourisTerminal application bootstrap and GPUI event-loop entrypoint.

#![forbid(unsafe_code)]

pub mod config;
pub mod keybindings;
pub mod platform;

use gpui::{
    App, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use souris_i18n::{I18n, MessageId};
use souris_ui::SourisRootView;
use souris_ui::theme::ThemePreset;

use crate::config::AppConfig;

/// Initializes tracing, loads config + i18n, and launches the GPUI window.
pub fn run_application(cfg: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    platform::init_platform();

    let locale_override = if cfg.locale.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(cfg.locale.as_str())
    };
    let i18n = I18n::new(locale_override)?;
    let theme_preset = ThemePreset::from_id(&cfg.theme);
    let window_title = i18n.t(MessageId::AppTitle);

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1024.0), px(680.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.clone().into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(360.0), px(240.0))),
                ..Default::default()
            };

            let opening = cx.open_window(options, move |_window, cx| {
                cx.new(|_cx| SourisRootView::new(i18n.clone(), theme_preset))
            });

            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    tracing::error!(error = %err, "failed to open SourisTerminal window");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });

    Ok(())
}
