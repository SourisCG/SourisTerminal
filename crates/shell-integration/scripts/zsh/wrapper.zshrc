# SourisTerminal temporary ZDOTDIR .zshrc wrapper (never edits user dotfiles).
__souris_integration_dir="${ZDOTDIR}"

# Restore user's original ZDOTDIR before sourcing user rc files.
if [[ -n "${SOURIS_ORIG_ZDOTDIR:-}" ]]; then
    export ZDOTDIR="${SOURIS_ORIG_ZDOTDIR}"
    unset SOURIS_ORIG_ZDOTDIR
else
    unset ZDOTDIR
fi

if [[ -z "${SOURIS_SKIP_USER_RC:-}" ]]; then
    __souris_user_zdotdir="${ZDOTDIR:-$HOME}"
    if [[ -f "${__souris_user_zdotdir}/.zshrc" ]]; then
        source "${__souris_user_zdotdir}/.zshrc"
    fi
    unset __souris_user_zdotdir
fi

if [[ -f "${__souris_integration_dir}/integration.zsh" ]]; then
    source "${__souris_integration_dir}/integration.zsh"
fi
unset __souris_integration_dir
