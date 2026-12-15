# SourisTerminal zsh integration (loaded via temporary ZDOTDIR wrapper; never edits dotfiles).

if [[ -n "${__SOURIS_ZSH_INTEGRATION_LOADED:-}" ]]; then
    return 0
fi
__SOURIS_ZSH_INTEGRATION_LOADED=1

__souris_in_command=0

__souris_osc_cwd() {
    local host="${HOST:-localhost}"
    local encoded="${PWD//\%/%25}"
    encoded="${encoded// /%20}"
    builtin print -n -- $'\e]7;file://'"${host}${encoded}"$'\a'
}

__souris_precmd() {
    local exit_code=$?
    if (( __souris_in_command == 1 )); then
        builtin print -n -- $'\e]133;D;'"${exit_code}"$'\a'
        __souris_in_command=0
    fi
    if [[ "$PROMPT" != *']133;A'* ]]; then
        PROMPT=$'%{\e]133;A\a%}'"${PROMPT}"$'%{\e]133;B\a%}'
    fi
    if [[ "$PROMPT2" != *']133;A'* ]]; then
        PROMPT2=$'%{\e]7337;ps2=1\a\e]133;A\a%}'"${PROMPT2}"$'%{\e]133;B\a%}'
    fi
    builtin print -n -- $'\e]7337;shell=zsh\a'
    builtin print -n -- $'\e]7337;ps2=0\a'
    __souris_osc_cwd
}

__souris_preexec() {
    __souris_in_command=1
    local cmd="${1:-}"
    cmd="${cmd//$'\n'/ }"
    cmd="${cmd//$'\r'/ }"
    cmd="${cmd//$'\e'/}"
    builtin print -n -- $'\e]133;C;cmdline='"${cmd}"$'\a'
}

autoload -Uz add-zsh-hook
add-zsh-hook precmd __souris_precmd
add-zsh-hook preexec __souris_preexec

PROMPT=$'%{\e]133;A\a%}'"${PROMPT}"$'%{\e]133;B\a%}'
PROMPT2=$'%{\e]7337;ps2=1\a\e]133;A\a%}'"${PROMPT2}"$'%{\e]133;B\a%}'
