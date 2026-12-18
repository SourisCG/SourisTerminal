//! Shell-aware quoting for accepted completion insertions.

use crate::shell::{ShellContext, ShellSyntax};

/// Quotes a completion argument for `shell` when it contains whitespace or
/// shell metacharacters; simple tokens are returned unchanged so inline ghost
/// text stays minimal.
pub fn quote_argument(value: &str, shell: ShellContext) -> String {
    if value.is_empty() {
        return value.to_owned();
    }
    let syntax = shell.syntax();
    let (prefix, body) = if syntax == ShellSyntax::Posix
        && let Some(rest) = value.strip_prefix("~/")
    {
        ("~/", rest)
    } else {
        ("", value)
    };
    if !needs_quoting(body, syntax) {
        return value.to_owned();
    }
    let quoted_body = match syntax {
        ShellSyntax::Posix => format!("'{}'", body.replace('\'', "'\\''")),
        ShellSyntax::PowerShell => format!("'{}'", body.replace('\'', "''")),
        ShellSyntax::Cmd => format!("\"{body}\""),
    };
    format!("{prefix}{quoted_body}")
}

fn needs_quoting(value: &str, syntax: ShellSyntax) -> bool {
    value.chars().any(|c| {
        if c.is_whitespace() || c.is_control() {
            return true;
        }
        match syntax {
            ShellSyntax::Posix => matches!(
                c,
                '\\' | '\''
                    | '"'
                    | '`'
                    | '$'
                    | ';'
                    | '&'
                    | '|'
                    | '('
                    | ')'
                    | '<'
                    | '>'
                    | '*'
                    | '?'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '!'
                    | '#'
                    | '~'
            ),
            ShellSyntax::PowerShell => matches!(
                c,
                '\'' | '"'
                    | '`'
                    | '$'
                    | ';'
                    | '&'
                    | '|'
                    | '('
                    | ')'
                    | '{'
                    | '}'
                    | '<'
                    | '>'
                    | '@'
                    | '#'
                    | ','
                    | '!'
            ),
            ShellSyntax::Cmd => matches!(
                c,
                '&' | '|' | '<' | '>' | '^' | '%' | '!' | '(' | ')' | ',' | ';' | '='
            ),
        }
    })
}
