//! SourisTerminal application bootstrap and GPUI event-loop entrypoint.

#![forbid(unsafe_code)]

pub mod config;
pub mod keybindings;
pub mod platform;

use std::sync::{Arc, Mutex};

use gpui::{
    App, Bounds, Font, QuitMode, SharedString, TitlebarOptions, WindowBounds, WindowOptions,
    prelude::*, px, size,
};
use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::{CompletionEngine, SpecRegistry};
use souris_i18n::{I18n, MessageId};
use souris_shell_integration::ShellKind;
use souris_terminal_core::pty::session::PtySessionConfig;
use souris_ui::history_config::HistorySettingsPersister;
use souris_ui::layout::responsive::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use souris_ui::prompt::SettingsPersister;
use souris_ui::session_log::SessionJournal;
use souris_ui::terminal::metrics::CellMetrics;
use souris_ui::terminal::text_cache::resolve_monospace_font;
use souris_ui::terminal_config::{TerminalSettingsPersister, WslDistroPersister};
use souris_ui::theme::ThemePreset;
use souris_ui::window_config::{
    WindowChrome, WindowConfig, WindowSettingsPersister, clamp_window_content_size,
    window_content_size_for_grid,
};
use souris_ui::workflows::load_default_workflows;
use souris_ui::{RootViewOptions, SourisRootView};

use crate::config::AppConfig;

fn launch_window_content_size(
    config: WindowConfig,
    font_size: f32,
    advance_ratio: f32,
    scale_factor: f32,
    max_size: Option<(f32, f32)>,
) -> (f32, f32) {
    let metrics = CellMetrics::compute(font_size, advance_ratio, 1.25, scale_factor, 1.0);
    let chrome = WindowChrome::for_font_size(font_size);
    let (width, height) =
        window_content_size_for_grid(config.columns, config.rows, metrics, chrome);
    let (max_width, max_height) = max_size.unwrap_or((0.0, 0.0));
    clamp_window_content_size(
        width,
        height,
        (max_width > 0.0).then_some(max_width),
        (max_height > 0.0).then_some(max_height),
        MIN_WINDOW_WIDTH,
        MIN_WINDOW_HEIGHT,
    )
}

/// Initializes tracing, loads config + i18n + history + completion specs,
/// and launches the GPUI window.
pub fn run_application(cfg: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    platform::init_platform();

    let locale_override = if cfg.locale.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(cfg.locale.as_str())
    };
    let i18n = I18n::new(locale_override)?;
    let theme_preset = ThemePreset::from_id(&cfg.theme);
    let window_title = cfg.window_title();

    let shell_program = match &cfg.shell {
        Some(shell) if !shell.trim().is_empty() => shell.clone(),
        _ => ShellKind::detect_default().0,
    };

    let history_settings = cfg.history_settings();
    let history = Arc::new(
        match HistoryStore::open(HistoryConfig {
            enabled: history_settings.enabled,
            db_path: None,
            max_entries: history_settings.max_entries,
        }) {
            Ok(store) => store,
            Err(err) => {
                tracing::warn!(error = %err, "command history unavailable; falling back to session-only memory");
                HistoryStore::disabled()
            }
        },
    );

    let user_specs_dir = SpecRegistry::default_user_specs_dir();
    let (spec_registry, spec_errors) = SpecRegistry::load_with_user_dir(user_specs_dir.as_deref());
    for err in &spec_errors {
        let localized = i18n.t_args(
            MessageId::ErrorSpecInvalid,
            &[
                ("file", err.file_name().to_owned()),
                ("reason", err.to_string()),
            ],
        );
        tracing::warn!("{localized}");
    }
    let completion = Arc::new(CompletionEngine::new(spec_registry, spec_errors));

    let session_config = PtySessionConfig {
        scrollback_lines: cfg.scrollback_lines,
        clipboard_policy: cfg.clipboard_policy(),
        ..PtySessionConfig::default()
    };

    let config_path = AppConfig::default_path();
    let persisted_config = Arc::new(Mutex::new(cfg.clone()));
    let prompt_persist_state = Arc::clone(&persisted_config);
    let prompt_persist_path = config_path.clone();
    let settings_persister = SettingsPersister::new(Arc::new(move |prompt| {
        let mut updated = match prompt_persist_state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        updated.prompt = prompt.clone();
        if let Ok(mut guard) = prompt_persist_state.lock() {
            guard.prompt = prompt.clone();
        }
        if let Some(path) = &prompt_persist_path
            && let Err(err) = updated.save_to_path(path)
        {
            tracing::warn!(error = %err, "failed to persist prompt settings");
        }
    }));
    let window_persist_state = Arc::clone(&persisted_config);
    let window_persist_path = config_path.clone();
    let window_settings_persister = WindowSettingsPersister::new(Arc::new(move |window_cfg| {
        let mut updated = match window_persist_state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        updated.window = *window_cfg;
        if let Ok(mut guard) = window_persist_state.lock() {
            guard.window = *window_cfg;
        }
        if let Some(path) = &window_persist_path
            && let Err(err) = updated.save_to_path(path)
        {
            tracing::warn!(error = %err, "failed to persist window settings");
        }
    }));

    let terminal_persist_state = Arc::clone(&persisted_config);
    let terminal_persist_path = config_path.clone();
    let terminal_settings_persister =
        TerminalSettingsPersister::new(Arc::new(move |terminal_cfg| {
            let mut updated = match terminal_persist_state.lock() {
                Ok(guard) => guard.clone(),
                Err(_) => return,
            };
            updated.terminal = *terminal_cfg;
            if let Ok(mut guard) = terminal_persist_state.lock() {
                guard.terminal = *terminal_cfg;
            }
            if let Some(path) = &terminal_persist_path
                && let Err(err) = updated.save_to_path(path)
            {
                tracing::warn!(error = %err, "failed to persist terminal settings");
            }
        }));

    let wsl_persist_state = Arc::clone(&persisted_config);
    let wsl_persist_path = config_path.clone();
    let wsl_distro_persister = WslDistroPersister::new(Arc::new(move |distro| {
        let mut updated = match wsl_persist_state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        updated.wsl_distro = distro.clone();
        if let Ok(mut guard) = wsl_persist_state.lock() {
            guard.wsl_distro = distro.clone();
        }
        if let Some(path) = &wsl_persist_path
            && let Err(err) = updated.save_to_path(path)
        {
            tracing::warn!(error = %err, "failed to persist WSL distribution setting");
        }
    }));

    let history_persist_state = Arc::clone(&persisted_config);
    let history_persist_path = config_path.clone();
    let history_settings_persister = HistorySettingsPersister::new(Arc::new(move |settings| {
        let mut updated = match history_persist_state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        updated.history_enabled = settings.enabled;
        updated.history_max_entries = settings.max_entries;
        updated.history_autosuggest = settings.autosuggest;
        if let Ok(mut guard) = history_persist_state.lock() {
            guard.history_enabled = settings.enabled;
            guard.history_max_entries = settings.max_entries;
            guard.history_autosuggest = settings.autosuggest;
        }
        if let Some(path) = &history_persist_path
            && let Err(err) = updated.save_to_path(path)
        {
            tracing::warn!(error = %err, "failed to persist history settings");
        }
    }));

    let session_journal = Arc::new(SessionJournal::load_default());
    let workflows = load_default_workflows();
    let root_options = RootViewOptions {
        theme_preset,
        font_family: cfg.font_family.clone(),
        font_size: cfg.font_size,
        shell_program,
        wsl_distro: cfg.wsl_distro.clone(),
        session_config,
        history,
        history_settings,
        history_settings_persister: Some(history_settings_persister),
        completion,
        session_journal,
        workflows,
        keymap: cfg.keymap.clone(),
        prompt: cfg.prompt.clone(),
        settings_persister: Some(settings_persister),
        window: cfg.window.sanitized(),
        window_settings_persister: Some(window_settings_persister),
        terminal: cfg.terminal.sanitized(),
        terminal_settings_persister: Some(terminal_settings_persister),
        wsl_distro_persister: Some(wsl_distro_persister),
        home_directory: directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf()),
    };

    let initial_window: WindowConfig = cfg.window.sanitized();
    let initial_font_family = root_options.font_family.clone();
    let initial_font_size = root_options.font_size;

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let available_fonts = cx.text_system().all_font_names();
            let resolved_font = resolve_monospace_font(&initial_font_family, &available_fonts);
            let font = Font {
                family: SharedString::from(resolved_font),
                ..Default::default()
            };
            let font_id = cx.text_system().resolve_font(&font);
            let measured = cx
                .text_system()
                .advance(font_id, px(initial_font_size), '0')
                .map(|advance| f32::from(advance.width))
                .unwrap_or(0.0);
            let ratio = if measured > 0.5 && initial_font_size > 0.0 {
                (measured / initial_font_size).clamp(0.45, 0.85)
            } else {
                0.6
            };
            let display_max_size = cx.primary_display().map(|display| {
                let visible = display.visible_bounds();
                (
                    f32::from(visible.size.width),
                    f32::from(visible.size.height),
                )
            });
            let (width, height) = launch_window_content_size(
                initial_window,
                initial_font_size,
                ratio,
                1.0,
                display_max_size,
            );
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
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
            let opening = cx.open_window(options, move |window, cx| {
                let display_max_size = cx.primary_display().map(|display| {
                    let visible = display.visible_bounds();
                    (
                        f32::from(visible.size.width),
                        f32::from(visible.size.height),
                    )
                });
                let (width, height) = launch_window_content_size(
                    initial_window,
                    initial_font_size,
                    ratio,
                    window.scale_factor(),
                    display_max_size,
                );
                window.resize(size(px(width), px(height)));
                cx.new(|cx| SourisRootView::new(i18n.clone(), root_options, window, cx))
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
