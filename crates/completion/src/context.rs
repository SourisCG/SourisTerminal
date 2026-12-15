//! Command-line tokenizer and completion context (Phase 5).

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CompletionContext {
    pub raw_prefix: String,
}
