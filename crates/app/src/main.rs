//! Binary entry point for `souris-terminal`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use souris_app::config::AppConfig;
use souris_app::platform::platform_backend_name;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!(
            "souris-terminal {} ({})",
            env!("CARGO_PKG_VERSION"),
            platform_backend_name()
        );
        return ExitCode::SUCCESS;
    }

    let cfg = match AppConfig::default_path() {
        Some(path) => match AppConfig::load_or_default(&path) {
            Ok(cfg) => cfg,
            Err(err) => {
                tracing::warn!(error = %err, "using default configuration after load failure");
                AppConfig::default()
            }
        },
        None => AppConfig::default(),
    };

    if args.iter().any(|a| a == "--check-config") {
        println!(
            "OK locale={} theme={} font_size={}",
            cfg.locale, cfg.theme, cfg.font_size
        );
        return ExitCode::SUCCESS;
    }

    match souris_app::run_application(cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "fatal startup error");
            ExitCode::FAILURE
        }
    }
}
