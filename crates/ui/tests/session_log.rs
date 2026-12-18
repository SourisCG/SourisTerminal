use souris_terminal_core::blocks::{BlockId, CommandBlock};
use souris_ui::session_log::{
    MAX_SESSION_RECORDS, SessionJournal, SessionRecord, format_local_timestamp,
};

fn finished_block(id: u64, command: &str) -> CommandBlock {
    let mut block =
        CommandBlock::start(BlockId(id), command, Some("/tmp".to_owned()), Vec::new(), 0);
    block.finish(Some(0), 1);
    block
}

#[test]
fn session_journal_persists_previous_session_and_formats_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data/sessions.json");
    {
        let journal = SessionJournal::open(Some(path.clone()));
        assert_eq!(journal.previous_session(), None);
        let mut record = SessionRecord::from_block(&finished_block(1, "git status"));
        record.started_at_ms = 1_700_000_000_000;
        journal.record(record);
        assert_eq!(journal.snapshot_records().len(), 1);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "session journal must be private on Unix");
    }
    {
        let journal = SessionJournal::open(Some(path.clone()));
        let (started, records) = journal.previous_session().expect("previous session");
        assert_eq!(started, 1_700_000_000_000);
        assert_eq!(records[0].command, "git status");
        assert_eq!(records[0].cwd.as_deref(), Some("/tmp"));
        assert!(records[0].duration_ms.is_some());
        assert_eq!(records[0].exit_code, Some(0));
        journal.clear();
    }
    let journal = SessionJournal::open(Some(path));
    assert_eq!(journal.previous_session(), None);
    assert!(!format_local_timestamp(1_700_000_000_000).is_empty());
    assert_eq!(format_local_timestamp(i64::MIN), "--:--");
}

#[test]
fn session_journal_caps_records_per_session_and_ignores_missing_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sessions.json");
    let journal = SessionJournal::open(Some(path.clone()));
    for idx in 0..(MAX_SESSION_RECORDS + 5) {
        let mut record = SessionRecord::from_block(&finished_block(idx as u64 + 1, "echo hi"));
        record.started_at_ms = 1_700_000_000_000 + idx as i64;
        journal.record(record);
    }
    assert_eq!(journal.snapshot_records().len(), MAX_SESSION_RECORDS);
    let memory_only = SessionJournal::open(None);
    memory_only.record(SessionRecord::from_block(&finished_block(1, "echo hi")));
    assert!(memory_only.snapshot_records().is_empty());
}
