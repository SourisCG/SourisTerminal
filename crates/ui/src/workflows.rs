//! Local Warp-Drive-style command workflows/snippets with `{{parameter}}`
//! placeholders, stored as validated JSON in the user's config directory.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use gpui::{AnyElement, Context, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use souris_i18n::{I18n, MessageId};

use crate::components::button::ghost_icon_button;
use crate::theme::Theme;

/// Maximum workflows loaded from one file.
pub const MAX_WORKFLOWS: usize = 100;
/// Maximum command template characters.
pub const MAX_WORKFLOW_COMMAND_CHARS: usize = 4096;
/// Maximum workflow name characters.
pub const MAX_WORKFLOW_NAME_CHARS: usize = 48;

/// One local workflow template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub command: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct WorkflowFile {
    #[serde(default)]
    workflows: Vec<Workflow>,
}

/// Sanitizes and validates one workflow definition.
pub fn sanitize_workflow(workflow: Workflow) -> Option<Workflow> {
    let name: String = workflow
        .name
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_WORKFLOW_NAME_CHARS)
        .collect();
    if name.is_empty() {
        return None;
    }
    let description: String = workflow
        .description
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(160)
        .collect();
    let command: String = workflow
        .command
        .trim()
        .chars()
        .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
        .take(MAX_WORKFLOW_COMMAND_CHARS)
        .collect();
    if command.trim().is_empty() {
        return None;
    }
    Some(Workflow {
        name,
        description,
        command,
    })
}

/// Returns the default workflows.json path for the current platform.
pub fn default_workflows_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let dirs = ProjectDirs::from("", "", "SourisTerminal")?;
    #[cfg(not(target_os = "windows"))]
    let dirs = ProjectDirs::from("", "", "souris-terminal")?;
    Some(dirs.config_dir().join("workflows.json"))
}

/// Loads and validates workflows from `path`. Missing files yield an empty list.
pub fn load_workflows(path: &Path) -> Result<Vec<Workflow>, String> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text =
        fs::read_to_string(path).map_err(|err| format!("failed to read workflows: {err}"))?;
    let parsed: WorkflowFile =
        serde_json::from_str(&text).map_err(|err| format!("invalid workflows JSON: {err}"))?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for workflow in parsed.workflows.into_iter().take(MAX_WORKFLOWS) {
        let Some(clean) = sanitize_workflow(workflow) else {
            continue;
        };
        let key = clean.name.to_lowercase();
        if seen.insert(key) {
            out.push(clean);
        }
    }
    Ok(out)
}

/// Loads default workflows, logging warnings and returning an empty list on error.
pub fn load_default_workflows() -> Vec<Workflow> {
    let Some(path) = default_workflows_path() else {
        return Vec::new();
    };
    match load_workflows(&path) {
        Ok(workflows) => workflows,
        Err(err) => {
            tracing::warn!(error = %err, "workflows unavailable");
            Vec::new()
        }
    }
}

/// Extracts unique `{{parameter}}` placeholder names in appearance order.
pub fn workflow_parameters(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = command;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let name = after[..end].trim();
        if !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
            && !out.iter().any(|existing| existing == name)
        {
            out.push(name.to_owned());
        }
        rest = &after[end + 2..];
    }
    out
}

/// Expands `{{parameter}}` placeholders using `values` (name, value) pairs.
/// Returns `None` if any placeholder has no supplied value or expansion is empty.
pub fn expand_workflow(command: &str, values: &[(String, String)]) -> Option<String> {
    let params = workflow_parameters(command);
    if params.is_empty() {
        return Some(command.to_owned());
    }
    let mut expanded = command.to_owned();
    for param in params {
        let value = values
            .iter()
            .find(|(name, _)| name == &param)
            .map(|(_, value)| value.as_str())?;
        let clean: String = value.chars().filter(|ch| !ch.is_control()).collect();
        if clean.trim().is_empty() {
            return None;
        }
        expanded = expanded.replace(&format!("{{{{{param}}}}}"), &clean);
    }
    let trimmed = expanded.trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Interactive prompt state for filling one workflow's `{{parameter}}` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowPromptState {
    pub workflow: Workflow,
    pub params: Vec<String>,
    pub values: Vec<String>,
    pub active: usize,
}

impl WorkflowPromptState {
    /// Creates a prompt when the workflow declares placeholders.
    pub fn new(workflow: Workflow) -> Option<Self> {
        let params = workflow_parameters(&workflow.command);
        if params.is_empty() {
            return None;
        }
        let values = vec![String::new(); params.len()];
        Some(Self {
            workflow,
            params,
            values,
            active: 0,
        })
    }

    /// Expands the workflow using the current field values.
    pub fn expanded_command(&self) -> Option<String> {
        let pairs: Vec<(String, String)> = self
            .params
            .iter()
            .cloned()
            .zip(self.values.iter().cloned())
            .collect();
        expand_workflow(&self.workflow.command, &pairs)
    }
}

/// Renders the workflow parameter overlay above the terminal area.
#[allow(clippy::too_many_arguments)]
pub fn render_workflow_prompt<V: 'static>(
    state: &WorkflowPromptState,
    x: f32,
    y: f32,
    width: f32,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_focus: impl Fn(&mut V, usize, &mut Context<V>) + Copy + 'static,
    on_cancel: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let title = i18n.t_args(
        MessageId::WorkflowPromptTitle,
        &[("name", state.workflow.name.clone())],
    );
    let placeholder = i18n.t(MessageId::WorkflowPromptPlaceholder);
    let hint = i18n.t(MessageId::WorkflowPromptHintKeys);
    let close_label = i18n.t(MessageId::ActionClose);
    let mut panel = div()
        .id("workflow-prompt")
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(10.0))
        .rounded(px(12.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.accent.opacity(0.45))
        .shadow_xl()
        .occlude()
        .text_size(px(12.0))
        .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .w_full()
                .child(
                    div()
                        .flex_none()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(theme.accent),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(11.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(title),
                )
                .child(ghost_icon_button(
                    ("workflow-prompt-close", 0u64),
                    "×",
                    close_label,
                    false,
                    theme,
                    cx,
                    move |view, _ev, _win, cx| on_cancel(view, cx),
                )),
        );
    for (idx, (param, value)) in state.params.iter().zip(state.values.iter()).enumerate() {
        let active = idx == state.active;
        let value_text = if value.is_empty() {
            placeholder.clone()
        } else {
            format!("{value}▏")
        };
        panel = panel.child(
            div()
                .id(("workflow-prompt-field", idx))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .cursor_text()
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    on_focus(view, idx, cx);
                }))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.foreground_muted)
                        .child(format!("{{{{{param}}}}}")),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(if active {
                            theme.accent.opacity(0.75)
                        } else {
                            theme.border
                        })
                        .text_size(px(12.0))
                        .text_color(if value.is_empty() {
                            theme.foreground_muted
                        } else {
                            theme.foreground
                        })
                        .child(value_text),
                ),
        );
    }
    panel
        .child(
            div()
                .w_full()
                .pt(px(2.0))
                .border_t_1()
                .border_color(theme.border.opacity(0.5))
                .text_size(px(10.5))
                .text_color(theme.foreground_muted)
                .child(hint),
        )
        .into_any_element()
}
