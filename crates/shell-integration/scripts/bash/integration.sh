# SourisTerminal bash integration (loaded via --rcfile wrapper; never edits dotfiles).

# Source the user's normal interactive startup files unchanged (no dotfile edits).
if [ -z "${SOURIS_SKIP_USER_RC:-}" ]; then
    if [ -f /etc/bash.bashrc ]; then
        builtin source /etc/bash.bashrc
    fi
    if [ -f "${HOME}/.bashrc" ]; then
        builtin source "${HOME}/.bashrc"
    elif [ -f "${HOME}/.bash_profile" ]; then
        builtin source "${HOME}/.bash_profile"
    elif [ -f "${HOME}/.bash_login" ]; then
        builtin source "${HOME}/.bash_login"
    elif [ -f "${HOME}/.profile" ]; then
        builtin source "${HOME}/.profile"
    fi
fi

# Guard against double initialization in nested subshells.
if [ -n "${__SOURIS_BASH_INTEGRATION_LOADED:-}" ]; then
    return 0 2>/dev/null || exit 0
fi
__SOURIS_BASH_INTEGRATION_LOADED=1

__souris_first_prompt=1
__souris_in_command=0

# Preserve any user PROMPT_COMMAND (string or array) without losing exit statuses
# or comments inside the original command string.
if declare -p PROMPT_COMMAND 2>/dev/null | grep -q 'declare -a'; then
    __SOURIS_USER_PC=("${PROMPT_COMMAND[@]}")
    __SOURIS_USER_PC_STR=""
else
    __SOURIS_USER_PC=()
    __SOURIS_USER_PC_STR="${PROMPT_COMMAND:-}"
fi

__souris_status() {
    return "$1"
}

__souris_percent_encode() {
    local value="$1"
    value="${value//%/%25}"
    value="${value// /%20}"
    value="${value//;/%3B}"
    value="${value//$'\a'/%07}"
    value="${value//$'\e'/%1B}"
    value="${value//$'\n'/%0A}"
    value="${value//$'\r'/%0D}"
    printf '%s' "$value"
}

__souris_osc_cwd() {
    local host="${HOSTNAME:-localhost}"
    local encoded
    encoded="$(__souris_percent_encode "$PWD")"
    printf '\033]7;file://%s%s\007' "$host" "$encoded"
}

__souris_emit_wsl_metadata() {
    if [ -n "${SOURIS_WSL_DISTRO:-}" ]; then
        printf '\033]7337;wsl_distro=%s\007' "$SOURIS_WSL_DISTRO"
        if [ -n "${HOME:-}" ]; then
            printf '\033]7337;wsl_home=%s\007' "$HOME"
        fi
        if [ -n "${PATH:-}" ]; then
            printf '\033]7337;wsl_path=%s\007' "$PATH"
        fi
    fi
}

__souris_precmd_emit() {
    local exit_code="$1"
    if [ "$__souris_first_prompt" -eq 0 ]; then
        printf '\033]133;D;%s\007' "$exit_code"
    fi
    __souris_first_prompt=0
    printf '\033]7337;shell=bash\007'
    printf '\033]7337;ps2=0\007'
    __souris_emit_wsl_metadata
    __souris_osc_cwd
}

# Compatibility entry point (also used by array PROMPT_COMMAND setups).
__souris_precmd() {
    local exit_code=$?
    __souris_precmd_emit "$exit_code"
    return "$exit_code"
}

__souris_wrap_ps0() {
    case "${PS0-}" in
        *']133;C'*) ;;
        *) PS0=$'\033]133;C\007'"${PS0-}" ;;
    esac
}

__souris_wrap_ps1() {
    local exit_code=$?
    case "${PS1-}" in
        *']133;A'*) ;;
        *) PS1='\[\033]133;A\007\]'"${PS1:-\$ }"'\[\033]133;B\007\]' ;;
    esac
    case "${PS2-}" in
        *']133;A'*) ;;
        *) PS2='\[\033]7337;ps2=1\007\033]133;A\007\]'"${PS2:-> }"'\[\033]133;B\007\]' ;;
    esac
    __souris_wrap_ps0
    return "$exit_code"
}

__souris_run_user_prompt_command() {
    local run_code="$1"
    local i
    if [ "${#__SOURIS_USER_PC[@]}" -gt 0 ]; then
        for i in "${!__SOURIS_USER_PC[@]}"; do
            __souris_status "$run_code"
            eval "${__SOURIS_USER_PC[$i]}"
            run_code=$?
        done
    elif [ -n "${__SOURIS_USER_PC_STR:-}" ]; then
        __souris_status "$run_code"
        eval "$__SOURIS_USER_PC_STR"
    fi
}

__souris_prompt_command() {
    local saved_code=$?
    __souris_precmd_emit "$saved_code"
    __souris_run_user_prompt_command "$saved_code"
    __souris_wrap_ps1
    return "$saved_code"
}

__souris_ble_prompt_command() {
    local saved_code=$?
    __souris_precmd_emit "$saved_code"
    __souris_wrap_ps1
    return "$saved_code"
}

__souris_wrap_ps1
__souris_wrap_ps0

if [[ ${_ble_attached-} ]]; then
    # ble.sh (if already installed/attached by user profile) owns readline and
    # prompt rendering. Hook into its prompt command chain after user hooks
    # such as oh-my-posh so OSC 133 markers wrap the final rendered prompt.
    if ble/is-array _ble_edit_PROMPT_COMMAND 2>/dev/null; then
        _ble_edit_PROMPT_COMMAND+=(__souris_ble_prompt_command)
    else
        _ble_edit_PROMPT_COMMAND="${_ble_edit_PROMPT_COMMAND:+${_ble_edit_PROMPT_COMMAND}; }__souris_ble_prompt_command"
    fi
    # Force ble.sh to rebuild the initial prompt with the new hook installed.
    _ble_prompt_hash=
    ble/textarea#invalidate
    ble/textarea#redraw
    ble/util/buffer.flush
else
    PROMPT_COMMAND=__souris_prompt_command
fi

# Mark command execution start right before bash executes any command line (bash 4.4+).
# If a user prompt modifies PROMPT_COMMAND later, __souris_wrap_ps1 still keeps PS1 markers.
if [ -n "${PS0+x}" ] || [ "${BASH_VERSINFO[0]:-0}" -ge 4 ]; then
    __souris_wrap_ps0
fi
