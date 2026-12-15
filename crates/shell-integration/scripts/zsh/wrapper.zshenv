# SourisTerminal temporary ZDOTDIR .zshenv wrapper (preserves user ZDOTDIR cleanly).
__souris_integration_dir="${ZDOTDIR}"

if [[ -n "${SOURIS_ORIG_ZDOTDIR:-}" ]]; then
    export ZDOTDIR="${SOURIS_ORIG_ZDOTDIR}"
    if [[ -f "${SOURIS_ORIG_ZDOTDIR}/.zshenv" ]]; then
        builtin source "${SOURIS_ORIG_ZDOTDIR}/.zshenv"
    fi
else
    unset ZDOTDIR
    if [[ -f "${HOME}/.zshenv" ]]; then
        builtin source "${HOME}/.zshenv"
    fi
fi

# Remember the user's effective ZDOTDIR (which may have been changed by .zshenv)
# and force zsh to read our .zshrc wrapper next.
if [[ -n "${ZDOTDIR:-}" ]]; then
    export SOURIS_USER_ZDOTDIR="${ZDOTDIR}"
else
    export SOURIS_USER_ZDOTDIR="${HOME}"
fi
export ZDOTDIR="${__souris_integration_dir}"
