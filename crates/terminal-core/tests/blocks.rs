use souris_terminal_core::blocks::{BlockStatus, CommandBlockList};

#[test]
fn tracks_block_lifecycle_and_enforces_capacity() {
    let mut list = CommandBlockList::new(2);
    let b1 = list.start_block("ls -la", Some("/tmp".to_owned()), Vec::new(), 1);
    assert_eq!(list.latest().unwrap().id, b1);
    assert_eq!(list.latest().unwrap().status, BlockStatus::Running);

    assert_eq!(list.finish_active(Some(0), 5), Some(b1));
    assert_eq!(list.latest().unwrap().status, BlockStatus::Succeeded);

    let b2 = list.start_block("false", None, Vec::new(), 7);
    assert_eq!(list.finish_active(Some(1), 8), Some(b2));
    assert_eq!(list.latest().unwrap().status, BlockStatus::Failed(1));

    let b3 = list.start_block("pwd", None, Vec::new(), 10);
    assert_eq!(list.blocks().len(), 2);
    assert_eq!(list.blocks()[0].id, b2);
    assert_eq!(list.blocks()[1].id, b3);
}
