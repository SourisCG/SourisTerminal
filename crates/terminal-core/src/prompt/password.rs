//! Detection of password/passphrase prompts in terminal output.
//!
//! Detection is intentionally conservative and only runs outside alternate
//! screen and outside the shell prompt editor; TUIs keep raw keyboard input.

use crate::policy::sanitize::sanitize_ui_text;

/// A detected password prompt awaiting input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordPrompt {
    /// Sanitized, truncated prompt text shown in the password composer.
    pub text: String,
    /// Absolute cursor row where the prompt appeared (used to avoid immediate
    /// re-activation after submitting the same prompt).
    pub abs_row: usize,
}

/// Returns `Some(prompt_text)` when `row_text` looks like an interactive
/// password/passphrase prompt in English, Spanish, or common localizations.
pub fn detect_password_prompt(row_text: &str) -> Option<String> {
    let cleaned = sanitize_ui_text(row_text.trim(), 240);
    let trimmed = cleaned.trim_end();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let ends_prompt = trimmed.ends_with(':') || trimmed.ends_with('：');
    if !ends_prompt {
        return None;
    }
    // Avoid false positives on normal shell prompts or log lines ending with ':'.
    if lower.contains("$(") || lower.contains("git:(") {
        return None;
    }
    let keywords = [
        "password",
        "passphrase",
        "passcode",
        "contraseña",
        "contrasena",
        "clave",
        "passwort",
        "mot de passe",
        "senha",
        "wachtwoord",
    ];
    if keywords.iter().any(|kw| lower.contains(kw)) {
        Some(trimmed.to_owned())
    } else {
        None
    }
}
