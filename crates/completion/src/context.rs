//! Shell command-line tokenizer and completion context extractor.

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
    pub fn parse(line: &str, cursor_byte: usize) -> Self {
        let mut clamped = cursor_byte.min(line.len());
        while clamped > 0 && !line.is_char_boundary(clamped) {
            clamped -= 1;
        }
        let raw_prefix = line[..clamped].to_owned();
        let seg_start = find_last_segment_start(&raw_prefix);
        let segment_prefix = raw_prefix[seg_start..].to_owned();
        let tokens = tokenize_segment(&segment_prefix, seg_start);

        let ends_with_space = segment_prefix
            .chars()
            .last()
            .is_some_and(|c| c.is_whitespace() && !is_escaped_tail(&segment_prefix));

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

        if ends_with_space {
            let command = Some(tokens[0].text.clone());
            let preceding_args: Vec<String> = tokens[1..].iter().map(|t| t.text.clone()).collect();
            let previous_flag = preceding_args
                .last()
                .filter(|t| t.starts_with('-'))
                .cloned();
            return Self {
                raw_prefix,
                segment_prefix,
                command,
                preceding_args,
                current_word: String::new(),
                replace_start: clamped,
                replace_end: clamped,
                is_command_position: false,
                is_flag_position: false,
                previous_flag,
            };
        }

        if tokens.len() == 1 {
            let tok = &tokens[0];
            return Self {
                raw_prefix,
                segment_prefix,
                command: Some(tok.text.clone()),
                preceding_args: Vec::new(),
                current_word: tok.text.clone(),
                replace_start: tok.start,
                replace_end: tok.end,
                is_command_position: true,
                is_flag_position: false,
                previous_flag: None,
            };
        }

        let current = tokens.last().expect("tokens len >= 2");
        let command = Some(tokens[0].text.clone());
        let preceding_args: Vec<String> = tokens[1..tokens.len() - 1]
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
            command,
            preceding_args,
            is_flag_position: current.text.starts_with('-'),
            current_word: current.text.clone(),
            replace_start: current.start,
            replace_end: current.end,
            is_command_position: false,
            previous_flag,
        }
    }
}

fn find_last_segment_start(prefix: &str) -> usize {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut last_sep_end = 0usize;

    let bytes = prefix.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' && !in_single {
            escaped = true;
            i += 1;
            continue;
        }
        if b == b'\'' && !in_double {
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
            if b == b';' || b == b'\n' {
                last_sep_end = i + 1;
            } else if b == b'|' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                    last_sep_end = i + 2;
                    i += 2;
                    continue;
                }
                last_sep_end = i + 1;
            } else if b == b'&' && i + 1 < bytes.len() && bytes[i + 1] == b'&' {
                last_sep_end = i + 2;
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    last_sep_end
}

fn tokenize_segment(segment: &str, base_offset: usize) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut cur = String::new();
    let mut cur_start: Option<usize> = None;

    for (rel_idx, ch) in segment.char_indices() {
        if escaped {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx.saturating_sub(1));
            }
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            if cur_start.is_none() {
                cur_start = Some(base_offset + rel_idx);
            }
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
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

fn is_escaped_tail(segment: &str) -> bool {
    let mut chars = segment.chars().rev();
    let _last = chars.next();
    let mut backslashes = 0usize;
    for c in chars {
        if c == '\\' {
            backslashes += 1;
        } else {
            break;
        }
    }
    backslashes % 2 == 1
}
