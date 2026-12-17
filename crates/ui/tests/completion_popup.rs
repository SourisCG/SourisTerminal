use souris_completion::{CandidateKind, CandidateSource, CompletionCandidate};
use souris_i18n::{I18n, Locale};
use souris_ui::completion::popup::hover_details;

#[test]
fn completion_hover_shows_only_metadata_for_the_hovered_candidate() {
    let i18n = I18n::with_locale(Locale::En).unwrap();
    let candidate = CompletionCandidate {
        label: "commit".to_owned(),
        insert_text: "commit".to_owned(),
        replace_start: 4,
        replace_end: 4,
        description: Some("Record changes".to_owned()),
        kind: CandidateKind::Subcommand,
        source: CandidateSource::Spec,
        usage_count: Some(3),
        score: 100,
    };
    let details = hover_details(&candidate, &i18n);
    assert_eq!(details.title, "commit");
    assert_eq!(details.kind, "Command");
    assert_eq!(details.description.as_deref(), Some("Record changes"));
    assert_eq!(details.usage.as_deref(), Some("3×"));

    i18n.set_locale(Locale::Es);
    let details = hover_details(&candidate, &i18n);
    assert_eq!(details.kind, "Comando");
    assert_eq!(details.description.as_deref(), Some("Record changes"));

    let no_description = CompletionCandidate {
        description: None,
        usage_count: None,
        kind: CandidateKind::Executable,
        source: CandidateSource::Executable,
        ..candidate
    };
    let details = hover_details(&no_description, &i18n);
    assert_eq!(details.kind, "Ejecutable");
    assert_eq!(details.description, None);
    assert_eq!(details.usage, None);
}
