//! Shell command-line tokenizer and completion context extractor.

use crate::shell::{ShellContext, ShellSyntax};

/// Single tokenized word with byte offsets inside the input prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

/// Analyzed completion context derived from the full prompt line up to the cursor.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CompletionContext {
    /// Entire prompt text from index 0 up to the cursor (used for literal history prefix).
    pub raw_prefix: String,
    /// Current command segment after the last `|`, `&&`, `||`, or `;`.
    pub segment_prefix: String,
    /// Command token (first word of the current command segment), if completed or being typed.
    pub command: Option<String>,
    /// Tokens strictly between the command and the current word being typed.
    pub preceding_args: Vec<String>,
    /// The token currently being typed at the cursor (empty if cursor follows whitespace).
    pub current_word: String,
    /// Byte start offset in `raw_prefix` where `current_word` begins.
    pub replace_start: usize,
    /// Byte end offset in `raw_prefix` (equal to cursor offset).
    pub replace_end: usize,
    /// `true` when completing the command name (first token of the current segment).
    pub is_command_position: bool,
    /// `true` when `current_word` starts with `-`.
    pub is_flag_position: bool,
    /// Immediately preceding flag token if it may expect an argument value.
    pub previous_flag: Option<String>,
}

impl CompletionContext {
    /// Parses `line` at `cursor_byte` into a structured [`CompletionContext`].
    ///
    /// This understands leading `VAR=value` assignments and common command
    /// wrappers such as `sudo`, `doas`, `env`, `command`, `exec`, `nohup`,
    /// `time`, `nice`, `ionice`, `timeout`, `stdbuf` and `xargs`, so
    /// `sudo dnf inst` resolves the effective command as `dnf`.
    pub fn parse(line: &str, cursor_byte: usize) -> Self {
        Self::parse_for_shell(line, cursor_byte, ShellContext::any())
    }

    /// Shell-aware parse using the pane's quoting, escaping, and command
    /// separator syntax (POSIX, PowerShell, or `cmd.exe`).
    pub fn parse_for_shell(line: &str, cursor_byte: usize, shell: ShellContext) -> Self {
        let syntax = shell.syntax();
        let mut clamped = cursor_byte.min(line.len());
        while clamped > 0 && !line.is_char_boundary(clamped) {
            clamped -= 1;
        }
        let raw_prefix = line[..clamped].to_owned();
        let seg_start = find_last_segment_start(&raw_prefix, syntax);
        let segment_prefix = raw_prefix[seg_start..].to_owned();
        let tokens = tokenize_segment(&segment_prefix, seg_start, syntax);

        let ends_with_space = segment_prefix
            .chars()
            .last()
            .is_some_and(|c| c.is_whitespace() && !is_escaped_tail(&segment_prefix, syntax));

        if tokens.is_empty() {
            return Self {
                raw_prefix,
                segment_prefix,
                command: None,
                preceding_args: Vec::new(),
                current_word: String::new(),
                replace_start: clamped,
                replace_end: clamped,
                is_command_position: true,
                is_flag_position: false,
                previous_flag: None,
            };
        }

        let (complete_tokens, current_token) = if ends_with_space {
            (&tokens[..], None)
        } else {
            let split = tokens.len() - 1;
            (&tokens[..split], Some(&tokens[split]))
        };

        let effective_index = find_effective_command_index(complete_tokens);

        if let Some(current) = current_token {
            if let Some(cmd_idx) = effective_index {
                let command = complete_tokens[cmd_idx].text.clone();
                let preceding_args: Vec<String> = complete_tokens[cmd_idx + 1..]
                    .iter()
                    .map(|t| t.text.clone())
                    .collect();
                let previous_flag = preceding_args
                    .last()
                    .filter(|t| t.starts_with('-'))
                    .cloned();
                return Self {
                    raw_prefix,
                    segment_prefix,
                    command: Some(command),
                    preceding_args,
                    is_flag_position: current.text.starts_with('-'),
                    current_word: current.text.clone(),
                    replace_start: current.start,
                    replace_end: current.end,
                    is_command_position: false,
                    previous_flag,
                };
            }

            // No completed command token yet: the user is typing the command
            // itself (possibly after assignments/wrappers such as `sudo`).
            let is_flag = current.text.starts_with('-')
                && !complete_tokens.is_empty()
                && !complete_tokens.iter().all(|t| is_assignment(&t.text));
            return Self {
                raw_prefix,
                segment_prefix,
                command: if is_flag {
                    None
                } else {
                    Some(current.text.clone())
                },
                preceding_args: Vec::new(),
                current_word: current.text.clone(),
                replace_start: current.start,
                replace_end: current.end,
                is_command_position: !is_flag,
                is_flag_position: is_flag,
                previous_flag: None,
            };
        }

        // Cursor follows whitespace: all tokens are complete.
        if let Some(cmd_idx) = effective_index {
            let command = complete_tokens[cmd_idx].text.clone();
            let preceding_args: Vec<String> = complete_tokens[cmd_idx + 1..]
                .iter()
                .map(|t| t.text.clone())
                .collect();
            let previous_flag = preceding_args
                .last()
                .filter(|t| t.starts_with('-'))
                .cloned();
            Self {
                raw_prefix,
                segment_prefix,
                command: Some(command),
                preceding_args,
                current_word: String::new(),
                replace_start: clamped,
                replace_end: clamped,
                is_command_position: false,
                is_flag_position: false,
                previous_flag,
            }
        } else {
            // Only assignments/wrappers typed so far (e.g. `sudo `).
            let previous_flag = complete_tokens
                .last()
                .filter(|t| t.text.starts_with('-'))
                .map(|t| t.text.clone());
            Self {
                raw_prefix,
                segment_prefix,
                command: None,
                preceding_args: Vec::new(),
                current_word: String::new(),
                replace_start: clamped,
                replace_end: clamped,
                is_command_position: true,
                is_flag_position: false,
                previous_flag,
            }
        }
    }
}

fn is_assignment(token: &str) -> bool {
    let Some((name, _value)) = token.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn wrapper_name(token: &str) -> Option<&'static str> {
    let base = token.rsplit(['/', '\\']).next().unwrap_or(token);
    match base {
        "sudo" | "sudoedit" => Some("sudo"),
        "doas" => Some("doas"),
        "env" => Some("env"),
        "command" => Some("command"),
        "builtin" => Some("builtin"),
        "exec" => Some("exec"),
        "nohup" => Some("nohup"),
        "time" => Some("time"),
        "nice" => Some("nice"),
        "ionice" => Some("ionice"),
        "timeout" => Some("timeout"),
        "stdbuf" => Some("stdbuf"),
        "xargs" => Some("xargs"),
        "setsid" => Some("setsid"),
        _ => None,
    }
}

fn option_takes_argument(wrapper: &str, option: &str) -> bool {
    let name = option.split('=').next().unwrap_or(option);
    match wrapper {
        "sudo" => matches!(
            name,
            "-u" | "--user"
                | "-g"
                | "--group"
                | "-h"
                | "--host"
                | "-p"
                | "--prompt"
                | "-C"
                | "--close-from"
                | "-T"
                | "--command-timeout"
                | "-r"
                | "--role"
                | "-t"
                | "--type"
                | "-U"
                | "--other-user"
                | "-R"
                | "--chroot"
                | "-D"
                | "--chdir"
                | "-a"
                | "--auth-type"
                | "-c"
                | "--login-class"
        ),
        "doas" => matches!(name, "-u" | "-C"),
        "env" => matches!(
            name,
            "-u" | "--unset" | "-C" | "--chdir" | "-S" | "--split-string"
        ),
        "command" => false,
        "builtin" => false,
        "exec" => matches!(name, "-a"),
        "nohup" => false,
        "time" => matches!(name, "-f" | "--format" | "-o" | "--output"),
        "nice" => matches!(name, "-n" | "--adjustment"),
        "ionice" => matches!(
            name,
            "-c" | "--class" | "-n" | "--classdata" | "-p" | "--pid"
        ),
        "timeout" => matches!(name, "-s" | "--signal" | "-k" | "--kill-after"),
        "stdbuf" => matches!(
            name,
            "-i" | "--input" | "-o" | "--output" | "-e" | "--error"
        ),
        "xargs" => matches!(
            name,
            "-I" | "-n"
                | "--max-args"
                | "-P"
                | "--max-procs"
                | "-L"
                | "--max-lines"
                | "-s"
                | "--max-chars"
                | "-d"
                | "--delimiter"
                | "-E"
                | "--eof"
                | "-a"
                | "--arg-file"
        ),
        "setsid" => false,
        _ => false,
    }
}

/// Returns the index of the effective command token after skipping leading
/// environment assignments and command wrappers/flags.
fn find_effective_command_index(tokens: &[Token]) -> Option<usize> {
    let mut i = 0usize;
    while i < tokens.len() {
        if is_assignment(&tokens[i].text) {
            i += 1;
            continue;
        }
        let Some(wrapper) = wrapper_name(&tokens[i].text) else {
            return Some(i);
        };
        i += 1;
        // Skip wrapper options (and their argument values).
        while i < tokens.len() {
            let text = &tokens[i].text;
            if text == "--" {
                i += 1;
                break;
            }
            if text.starts_with('-') && text.len() > 1 {
                if option_takes_argument(wrapper, text) && !text.contains('=') {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if wrapper == "env" && is_assignment(text) {
                i += 1;
                continue;
            }
            break;
        }
        if wrapper == "timeout" {
            // `timeout [OPTION] DURATION COMMAND [ARG]...` — skip the duration token.
            if i < tokens.len() {
                i += 1;
            }
        }
        if i >= tokens.len() {
            return None;
        }
        // Loop again to unwrap nested wrappers or assignments.
    }
    None
}

fn find_last_segment_start(prefix: &str, syntax: ShellSyntax) -> usize {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut last_sep_end = 0usize;

    let bytes = prefix.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if is_escape_byte(b, syntax, in_single, in_double) {
            escaped = true;
            i += 1;
            continue;
        }
        if syntax == ShellSyntax::PowerShell && in_single && b == b'\'' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                i += 2;
                continue;
            }
            in_single = false;
            i += 1;
            continue;
        }
        if b == b'\'' && syntax != ShellSyntax::Cmd && !in_double {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if b == b'"' && !in_single {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_single && !in_double {
            match b {
                b';' if syntax != ShellSyntax::Cmd => {
                    last_sep_end = i + 1;
                    i += 1;
                    continue;
                }
                b'\n' | b'\r' => {
                    last_sep_end = i + 1;
                    i += 1;
                    continue;
                }
                b'|' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                        last_sep_end = i + 2;
                        i += 2;
                    } else {
                        last_sep_end = i + 1;
                        i += 1;
                    }
                    continue;
                }
                b'&' if i + 1 < bytes.len() && bytes[i + 1] == b'&' => {
                    last_sep_end = i + 2;
                    i += 2;
                    continue;
                }
                b'&' if syntax != ShellSyntax::PowerShell
                    && !is_redirection_ampersand(bytes, i) =>
                {
                    last_sep_end = i + 1;
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        i += 1;
    }
    last_sep_end
}

fn is_redirection_ampersand(bytes: &[u8], idx: usize) -> bool {
    let prev_redirect = idx > 0 && matches!(bytes[idx - 1], b'>' | b'<');
    let next_redirect = idx + 1 < bytes.len() && bytes[idx + 1] == b'>';
    prev_redirect || next_redirect
}

fn tokenize_segment(segment: &str, base_offset: usize, syntax: ShellSyntax) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut cur = String::new();
    let mut cur_start: Option<usize> = None;

    let mut chars = segment.char_indices().peekable();
    while let Some((rel_idx, ch)) = chars.next() {
        if escaped {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx.saturating_sub(1));
            }
            cur.push(ch);
            escaped = false;
            continue;
        }
        if is_escape_char(ch, syntax, in_single, in_double) {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx);
            }
            escaped = true;
            continue;
        }
        if syntax == ShellSyntax::PowerShell && in_single && ch == '\'' {
            if let Some(&(_, next_ch)) = chars.peek()
                && next_ch == '\''
            {
                chars.next();
                if cur_start.is_none() {
                    cur_start = Some(base_offset + rel_idx);
                }
                cur.push('\'');
                continue;
            }
            in_single = false;
            continue;
        }
        if ch == '\'' && syntax != ShellSyntax::Cmd && !in_double {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx);
            }
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx);
            }
            in_double = !in_double;
            continue;
        }
        if !in_single && !in_double && ch.is_whitespace() {
            if let Some(start) = cur_start.take() {
                tokens.push(Token {
                    text: std::mem::take(&mut cur),
                    start,
                    end: base_offset + rel_idx,
                });
            }
            continue;
        }
        if cur_start.is_none() {
            cur_start = Some(base_offset + rel_idx);
        }
        cur.push(ch);
    }

    if let Some(start) = cur_start {
        tokens.push(Token {
            text: cur,
            start,
            end: base_offset + segment.len(),
        });
    }

    tokens
}

fn is_escape_char(ch: char, syntax: ShellSyntax, in_single: bool, in_double: bool) -> bool {
    match syntax {
        ShellSyntax::Posix => ch == '\\' && !in_single,
        ShellSyntax::PowerShell => ch == '`' && !in_single,
        ShellSyntax::Cmd => ch == '^' && !in_single && !in_double,
    }
}

fn is_escape_byte(b: u8, syntax: ShellSyntax, in_single: bool, in_double: bool) -> bool {
    match syntax {
        ShellSyntax::Posix => b == b'\\' && !in_single,
        ShellSyntax::PowerShell => b == b'`' && !in_single,
        ShellSyntax::Cmd => b == b'^' && !in_single && !in_double,
    }
}

fn is_escaped_tail(segment: &str, syntax: ShellSyntax) -> bool {
    let escape = match syntax {
        ShellSyntax::Posix => '\\',
        ShellSyntax::PowerShell => '`',
        ShellSyntax::Cmd => '^',
    };
    let mut chars = segment.chars().rev();
    let _last = chars.next();
    let mut escapes = 0usize;
    for c in chars {
        if c == escape {
            escapes += 1;
        } else {
            break;
        }
    }
    escapes % 2 == 1
}
