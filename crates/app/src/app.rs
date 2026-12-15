//! SourisTerminal application bootstrap and GPUI event-loop entrypoint.

#![forbid(unsafe_code)]

pub mod config;
pub mod keybindings;
pub mod platform;

use gpui::{
    App, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use souris_i18n::{I18n, MessageId};
use souris_shell_integration::ShellKind;
use souris_terminal_core::pty::session::PtySessionConfig;
use souris_ui::layout::responsive::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use souris_ui::theme::ThemePreset;
use souris_ui::{RootViewOptions, SourisRootView};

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

    let shell_program = match &cfg.shell {
        Some(shell) if !shell.trim().is_empty() => shell.clone(),
        _ => ShellKind::detect_default().0,
    };

    let session_config = PtySessionConfig {
        scrollback_lines: cfg.scrollback_lines,
        clipboard_policy: cfg.clipboard_policy(),
        ..PtySessionConfig::default()
    };

    let root_options = RootViewOptions {
        theme_preset,
        font_family: cfg.font_family.clone(),
        font_size: cfg.font_size,
        shell_program,
        session_config,
    };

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
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                ..Default::default()
            };

            let root_options = root_options.clone();
            let opening = cx.open_window(options, move |_window, cx| {
                cx.new(|cx| SourisRootView::new(i18n.clone(), root_options, cx))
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
