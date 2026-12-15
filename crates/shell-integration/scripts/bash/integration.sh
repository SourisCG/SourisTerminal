# SourisTerminal bash integration (loaded via --rcfile wrapper; never edits dotfiles).

# Load user's standard startup files first unless skipped by caller.
if [ -z "${SOURIS_SKIP_USER_RC:-}" ]; then
    if [ -f /etc/bash.bashrc ]; then
        # shellcheck disable=SC1091
        . /etc/bash.bashrc
    fi
    if [ -f "${HOME}/.bashrc" ]; then
        # shellcheck disable=SC1091
        . "${HOME}/.bashrc"
    fi
fi

# Guard against double initialization in nested subshells.
if [ -n "${__SOURIS_BASH_INTEGRATION_LOADED:-}" ]; then
    return 0 2>/dev/null || exit 0
fi
__SOURIS_BASH_INTEGRATION_LOADED=1

__souris_first_prompt=1

__souris_osc_cwd() {
    local host="${HOSTNAME:-localhost}"
    local pwd_encoded
    # Minimal safe percent-encoding for spaces without spawning external binaries.
    pwd_encoded="${PWD//%/\%25}"
    pwd_encoded="${pwd_encoded// /%20}"
    printf '\033]7;file://%s%s\007' "$host" "$pwd_encoded"
}

__souris_precmd() {
    local exit_code=$?
    if [ "$__souris_first_prompt" -eq 0 ]; then
        printf '\033]133;D;%s\007' "$exit_code"
    else
        __souris_first_prompt=0
    fi
    printf '\033]7337;shell=bash\007'
    printf '\033]7337;ps2=0\007'
    __souris_osc_cwd
}

# PS0 is expanded by bash 4.4+ right before executing ANY command (including subshells,
# compound commands, and pipelines) without DEBUG trap overhead.
PS0=$'\033]133;C\007'

# Wrap PS1 and PS2 cleanly with OSC 133;A/B and private continuation marker.
__souris_orig_ps1="${PS1:-\$ }"
__souris_orig_ps2="${PS2:-> }"
PS1='\[\033]133;A\007\]'"${__souris_orig_ps1}"'\[\033]133;B\007\]'
PS2='\[\033]7337;ps2=1\007\033]133;A\007\]'"${__souris_orig_ps2}"'\[\033]133;B\007\]'

if declare -p PROMPT_COMMAND 2>/dev/null | grep -q 'declare -a'; then
    PROMPT_COMMAND=(__souris_precmd "${PROMPT_COMMAND[@]}")
elif [ -n "${PROMPT_COMMAND:-}" ]; then
    PROMPT_COMMAND="__souris_precmd; ${PROMPT_COMMAND}"
else
    PROMPT_COMMAND="__souris_precmd"
fi
