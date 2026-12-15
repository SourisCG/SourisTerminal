//! Declarative JSON v1 spec completion source (subcommands, flags, and typed arguments).

use crate::candidate::{CandidateKind, CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;
use crate::ranking::fuzzy_score;
use crate::shell::ShellContext;
use crate::spec::registry::SpecRegistry;
use crate::spec::schema::{ArgSpec, ArgType, ChoiceSpec, FlagSpec, SubcommandSpec};

/// Hints returned alongside spec candidates telling the engine whether the
/// current argument position expects filesystem files, directories, or executables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExpectedArgHint {
    pub files: bool,
    pub directories_only: bool,
    pub executables: bool,
}

/// Evaluates [`SpecRegistry`] for `ctx` and returns matched spec candidates plus
/// any typed-argument hints (e.g. `directory` for `git -C`, `file` for `cargo --manifest-path`).
pub fn query_specs(
    registry: &SpecRegistry,
    ctx: &CompletionContext,
) -> (Vec<CompletionCandidate>, ExpectedArgHint) {
    query_specs_for(registry, ctx, ShellContext::any())
}

/// Shell-aware spec query; filters out shell/platform-specific specs that do
/// not apply to the active pane (e.g. PowerShell cmdlets in bash/zsh).
pub fn query_specs_for(
    registry: &SpecRegistry,
    ctx: &CompletionContext,
    shell: ShellContext,
) -> (Vec<CompletionCandidate>, ExpectedArgHint) {
    let mut out = Vec::new();
    let mut hint = ExpectedArgHint::default();

    // Command position: offer registered spec commands matching current word.
    if ctx.is_command_position {
        if ctx.current_word.is_empty() {
            return (out, hint);
        }
        for spec in registry.all_for_shell(shell) {
            if let Some(score) = fuzzy_score(&ctx.current_word, &spec.command) {
                out.push(CompletionCandidate {
                    label: spec.command.clone(),
                    insert_text: spec.command.clone(),
                    replace_start: ctx.replace_start,
                    replace_end: ctx.replace_end,
                    description: spec.description.clone(),
                    kind: CandidateKind::Subcommand,
                    source: CandidateSource::Spec,
                    usage_count: None,
                    score: u64::from(score),
                });
            }
            for alias in &spec.aliases {
                if let Some(score) = fuzzy_score(&ctx.current_word, alias) {
                    out.push(CompletionCandidate {
                        label: alias.clone(),
                        insert_text: alias.clone(),
                        replace_start: ctx.replace_start,
                        replace_end: ctx.replace_end,
                        description: spec.description.clone(),
                        kind: CandidateKind::Subcommand,
                        source: CandidateSource::Spec,
                        usage_count: None,
                        score: u64::from(score),
                    });
                }
            }
        }
        return (out, hint);
    }

    let Some(cmd_name) = ctx.command.as_deref() else {
        return (out, hint);
    };
    let Some(root_spec) = registry.get_for_shell(cmd_name, shell) else {
        return (out, hint);
    };

    // Walk nested subcommands matching non-flag tokens in `preceding_args`.
    let mut active_flags: &[FlagSpec] = &root_spec.flags;
    let mut active_subcommands = &root_spec.subcommands;
    let mut active_args: &[ArgSpec] = &root_spec.args;
    let mut positional_count = 0usize;
    let mut pending_flag_spec: Option<&FlagSpec> = None;

    for tok in &ctx.preceding_args {
        if let Some(pf) = pending_flag_spec.take() {
            let _ = pf; // Current token consumed as flag's argument value.
            continue;
        }
        if tok.starts_with('-') {
            if let Some(f) =
                find_flag(active_flags, tok).or_else(|| find_flag(&root_spec.flags, tok))
                && f.arg != ArgType::None
            {
                pending_flag_spec = Some(f);
            }
            continue;
        }
        if let Some(sub) = active_subcommands.get(tok) {
            active_flags = &sub.flags;
            active_subcommands = &sub.subcommands;
            active_args = &sub.args;
            positional_count = 0;
        } else {
            positional_count += 1;
        }
    }

    // Case 1: Previous flag expects an explicit typed argument value.
    if let Some(flag_spec) = pending_flag_spec {
        apply_arg_type(flag_spec.arg, &flag_spec.choices, ctx, &mut out, &mut hint);
        return (out, hint);
    }

    // Case 2: Typing a flag (`-` / `--...`, or `/opt` in cmd.exe).
    let cmd_slash_flag =
        matches!(shell.shell, crate::shell::ShellFlavor::Cmd) && ctx.current_word.starts_with('/');
    if ctx.is_flag_position || cmd_slash_flag {
        collect_flag_candidates(active_flags, ctx, &mut out);
        if !std::ptr::eq(active_flags, root_spec.flags.as_slice()) {
            collect_flag_candidates(&root_spec.flags, ctx, &mut out);
        }
        return (out, hint);
    }

    // Case 3: Subcommands available at current level.
    if !active_subcommands.is_empty() && positional_count == 0 {
        collect_subcommand_candidates(active_subcommands, ctx, &mut out);
    }

    // Case 4: Positional argument spec (if any).
    if let Some(arg_spec) = active_args
        .get(positional_count)
        .or_else(|| active_args.last())
    {
        apply_arg_type(
            arg_spec.arg_type,
            &arg_spec.choices,
            ctx,
            &mut out,
            &mut hint,
        );
    }

    // Also include flags when cursor is right after command/subcommand with empty current word.
    if ctx.current_word.is_empty() && out.is_empty() {
        collect_flag_candidates(active_flags, ctx, &mut out);
    }

    (out, hint)
}

fn find_flag<'a>(flags: &'a [FlagSpec], token: &str) -> Option<&'a FlagSpec> {
    flags.iter().find(|f| f.names.iter().any(|n| n == token))
}

fn collect_flag_candidates(
    flags: &[FlagSpec],
    ctx: &CompletionContext,
    out: &mut Vec<CompletionCandidate>,
) {
    for flag in flags {
        for name in &flag.names {
            if let Some(score) = fuzzy_score(&ctx.current_word, name) {
                out.push(CompletionCandidate {
                    label: name.clone(),
                    insert_text: name.clone(),
                    replace_start: ctx.replace_start,
                    replace_end: ctx.replace_end,
                    description: flag.description.clone(),
                    kind: CandidateKind::Flag,
                    source: CandidateSource::Spec,
                    usage_count: None,
                    score: u64::from(score),
                });
            }
        }
    }
}

fn collect_subcommand_candidates(
    subcommands: &std::collections::BTreeMap<String, SubcommandSpec>,
    ctx: &CompletionContext,
    out: &mut Vec<CompletionCandidate>,
) {
    for (name, sub) in subcommands {
        if let Some(score) = fuzzy_score(&ctx.current_word, name) {
            out.push(CompletionCandidate {
                label: name.clone(),
                insert_text: name.clone(),
                replace_start: ctx.replace_start,
                replace_end: ctx.replace_end,
                description: sub.description.clone(),
                kind: CandidateKind::Subcommand,
                source: CandidateSource::Spec,
                usage_count: None,
                score: u64::from(score),
            });
        }
    }
}

fn apply_arg_type(
    arg_type: ArgType,
    choices: &[ChoiceSpec],
    ctx: &CompletionContext,
    out: &mut Vec<CompletionCandidate>,
    hint: &mut ExpectedArgHint,
) {
    match arg_type {
        ArgType::None | ArgType::String => {}
        ArgType::File => {
            hint.files = true;
        }
        ArgType::Directory => {
            hint.files = true;
            hint.directories_only = true;
        }
        ArgType::Executable => {
            hint.executables = true;
        }
        ArgType::Choice => {
            for choice in choices {
                if let Some(score) = fuzzy_score(&ctx.current_word, &choice.value) {
                    out.push(CompletionCandidate {
                        label: choice.value.clone(),
                        insert_text: choice.value.clone(),
                        replace_start: ctx.replace_start,
                        replace_end: ctx.replace_end,
                        description: choice.description.clone(),
                        kind: CandidateKind::Choice,
                        source: CandidateSource::Spec,
                        usage_count: None,
                        score: u64::from(score),
                    });
                }
            }
        }
    }
}
