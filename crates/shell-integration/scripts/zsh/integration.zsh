# SourisTerminal zsh integration (loaded via temporary ZDOTDIR wrapper; never edits dotfiles).

if [[ -n "${__SOURIS_ZSH_INTEGRATION_LOADED:-}" ]]; then
    return 0
fi
__SOURIS_ZSH_INTEGRATION_LOADED=1

__souris_in_command=0
__souris_last_status=0

__souris_percent_encode() {
    local value="$1"
    value="${value//\%/%25}"
    value="${value// /%20}"
    value="${value//;/%3B}"
    value="${value//$'\a'/%07}"
    value="${value//$'\e'/%1B}"
    value="${value//$'\n'/%0A}"
    value="${value//$'\r'/%0D}"
    printf '%s' "$value"
}

__souris_osc_cwd() {
    local host="${HOST:-localhost}"
    local encoded
    encoded="$(__souris_percent_encode "$PWD")"
    builtin print -rn -- $'\e]7;file://'"${host}${encoded}"$'\a'
}

__souris_emit_wsl_metadata() {
    if [[ -n "${SOURIS_WSL_DISTRO:-}" ]]; then
        builtin print -rn -- $'\e]7337;wsl_distro='"${SOURIS_WSL_DISTRO}"$'\a'
        if [[ -n "${HOME:-}" ]]; then
            builtin print -rn -- $'\e]7337;wsl_home='"${HOME}"$'\a'
        fi
        if [[ -n "${PATH:-}" ]]; then
            builtin print -rn -- $'\e]7337;wsl_path='"${PATH}"$'\a'
        fi
    fi
}

__souris_precmd_record() {
    local exit_code=$?
    __souris_last_status=$exit_code
    if (( __souris_in_command == 1 )); then
        builtin print -rn -- $'\e]133;D;'"${exit_code}"$'\a'
        __souris_in_command=0
    fi
}

__souris_precmd() {
    if [[ "${PROMPT-}" != *']133;A'* ]]; then
        PROMPT=$'%{\e]133;A\a%}'"${PROMPT-}"$'%{\e]133;B\a%}'
    fi
    if [[ "${PROMPT2-}" != *']133;A'* ]]; then
        PROMPT2=$'%{\e]7337;ps2=1\a\e]133;A\a%}'"${PROMPT2-> }"$'%{\e]133;B\a%}'
    fi
    builtin print -rn -- $'\e]7337;shell=zsh\a'
    builtin print -rn -- $'\e]7337;ps2=0\a'
    __souris_emit_wsl_metadata
    __souris_osc_cwd
    return $__souris_last_status
}

__souris_preexec() {
    __souris_in_command=1
    local cmd="${1:-}"
    cmd="${cmd//$'\n'/ }"
    cmd="${cmd//$'\r'/ }"
    cmd="${cmd//$'\e'/}"
    cmd="${cmd//$'\a'/}"
    builtin print -rn -- $'\e]133;C;cmdline='"${cmd}"$'\a'
}

# Register record hook first (captures the command's real exit status) and
# wrap hook last (sees PROMPT changes made by user prompt hooks).
typeset -ga precmd_functions
precmd_functions=(${precmd_functions:#__souris_precmd_record})
precmd_functions=(${precmd_functions:#__souris_precmd})
precmd_functions=(__souris_precmd_record $precmd_functions __souris_precmd)
typeset -ga preexec_functions
preexec_functions=(${preexec_functions:#__souris_preexec})
preexec_functions+=__souris_preexec
