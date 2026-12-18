use std::time::Duration;

use souris_i18n::{I18n, Locale, MessageId};
use souris_terminal_core::blocks::{BlockId, BlockStatus, CommandBlock};
use souris_ui::blocks::header::{
    block_status_glyph, format_block_duration, shorten_home_path, spinner_frame,
};

#[test]
fn running_block_spinner_and_live_duration_helpers_are_stable() {
    assert_eq!(spinner_frame(Duration::from_millis(0)), "⠋");
    assert_eq!(spinner_frame(Duration::from_millis(100)), "⠙");
    assert_eq!(spinner_frame(Duration::from_millis(1_000)), "⠋");

    let i18n = I18n::with_locale(Locale::En).unwrap();
    let mut block = CommandBlock::start(
        BlockId(1),
        "sleep 1",
        Some("/tmp".to_owned()),
        Vec::new(),
        0,
    );
    assert_eq!(block.status, BlockStatus::Running);
    assert!(format_block_duration(&block, &i18n).is_some());
    assert!(!block_status_glyph(&block).is_empty());

    block.finish(Some(0), 1);
    assert_eq!(block_status_glyph(&block), "✓");
    block.status = BlockStatus::Failed(2);
    assert_eq!(block_status_glyph(&block), "✗");
    block.status = BlockStatus::CompletedUnknown;
    assert_eq!(block_status_glyph(&block), "•");
}

#[test]
fn new_block_action_strings_resolve_in_both_locales() {
    for locale in [Locale::En, Locale::Es] {
        let i18n = I18n::with_locale(locale).unwrap();
        for id in [
            MessageId::BlockCopyBlock,
            MessageId::BlockRerun,
            MessageId::BlockBookmark,
            MessageId::BlockUnbookmark,
        ] {
            assert!(!i18n.t(id).is_empty());
        }
        assert!(
            !i18n
                .t_args(MessageId::BlockHiddenLines, &[("count", "3".to_owned())])
                .is_empty()
        );
    }
    assert_eq!(shorten_home_path("/tmp"), "/tmp");
}
