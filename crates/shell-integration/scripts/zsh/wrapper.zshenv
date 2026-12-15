# SourisTerminal temporary ZDOTDIR .zshenv wrapper (restores user ZDOTDIR cleanly).
if [[ -n "${SOURIS_ORIG_ZDOTDIR:-}" ]]; then
    if [[ -f "${SOURIS_ORIG_ZDOTDIR}/.zshenv" ]]; then
        source "${SOURIS_ORIG_ZDOTDIR}/.zshenv"
    fi
elif [[ -f "${HOME}/.zshenv" ]]; then
    source "${HOME}/.zshenv"
fi
