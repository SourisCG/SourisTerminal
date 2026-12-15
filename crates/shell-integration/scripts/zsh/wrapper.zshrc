# SourisTerminal temporary ZDOTDIR .zshrc wrapper (never edits user dotfiles).
__souris_integration_dir="${ZDOTDIR}"

if [[ -n "${SOURIS_USER_ZDOTDIR:-}" ]]; then
    __souris_user_zdotdir="${SOURIS_USER_ZDOTDIR}"
elif [[ -n "${SOURIS_ORIG_ZDOTDIR:-}" ]]; then
    __souris_user_zdotdir="${SOURIS_ORIG_ZDOTDIR}"
else
    __souris_user_zdotdir="${HOME}"
fi

# Restore the user's ZDOTDIR environment before sourcing their rc files.
if [[ -n "${SOURIS_ORIG_ZDOTDIR:-}" || "${__souris_user_zdotdir}" != "${HOME}" ]]; then
    export ZDOTDIR="${__souris_user_zdotdir}"
else
    unset ZDOTDIR
fi

if [[ -z "${SOURIS_SKIP_USER_RC:-}" ]]; then
    if [[ -f "${__souris_user_zdotdir}/.zprofile" && -o login ]]; then
        builtin source "${__souris_user_zdotdir}/.zprofile"
    fi
    if [[ -f "${__souris_user_zdotdir}/.zshrc" ]]; then
        builtin source "${__souris_user_zdotdir}/.zshrc"
    fi
fi

if [[ -f "${__souris_integration_dir}/integration.zsh" ]]; then
    builtin source "${__souris_integration_dir}/integration.zsh"
fi
unset __souris_integration_dir
