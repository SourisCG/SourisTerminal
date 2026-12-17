use souris_completion::{CandidateKind, CandidateSource, CompletionCandidate};
use souris_i18n::{I18n, Locale};
use souris_ui::completion::popup::{
    CompletionPopupState, completion_detail_max_height, completion_detail_max_width,
    estimate_description_height, hover_details,
};
use souris_ui::components::scrollbar::compute_overflow_scrollbar_geometry;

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

fn candidates(count: usize) -> Vec<CompletionCandidate> {
    (0..count)
        .map(|idx| CompletionCandidate {
            label: format!("cmd{idx}"),
            insert_text: format!("cmd{idx}"),
            replace_start: 0,
            replace_end: 0,
            description: None,
            kind: CandidateKind::Executable,
            source: CandidateSource::Executable,
            usage_count: None,
            score: 100,
        })
        .collect()
}

#[test]
fn completion_popup_scrolls_and_clamps_against_real_visible_rows() {
    let mut state = CompletionPopupState {
        candidates: candidates(20),
        ..Default::default()
    };
    state.set_visible_rows(5);
    assert_eq!(state.scroll_offset, 0);

    state.scroll_by(3, 5);
    assert_eq!(state.scroll_offset, 3);
    state.scroll_by(999, 5);
    assert_eq!(state.scroll_offset, 15);
    state.scroll_by(-999, 5);
    assert_eq!(state.scroll_offset, 0);

    // Keyboard navigation respects the compact visible row count.
    state.set_visible_rows(4);
    state.scroll_by(999, 4);
    assert_eq!(state.scroll_offset, 16);
    state.selected = 0;
    state.scroll_offset = 0;
    state.select_prev();
    assert_eq!(state.selected, 19);
    assert_eq!(state.scroll_offset, 16);
    state.select_next();
    assert_eq!(state.selected, 0);
    assert_eq!(state.scroll_offset, 0);
}

#[test]
fn detail_card_bounds_are_viewport_responsive_and_descriptions_overflow() {
    assert_eq!(completion_detail_max_width(1000.0), 400.0);
    assert_eq!(completion_detail_max_width(1400.0), 520.0);
    assert!(completion_detail_max_width(300.0) <= 276.0);
    assert!(completion_detail_max_height(800.0) <= 320.0);
    assert!(completion_detail_max_height(200.0) <= 176.0);

    let short = estimate_description_height("Short description", 400.0);
    let long = estimate_description_height(&"word ".repeat(400), 400.0);
    assert_eq!(short, 18.0);
    assert!(long > completion_detail_max_height(600.0));

    assert!(!compute_overflow_scrollbar_geometry(120.0, 0.0, 0.0).visible);
    let top = compute_overflow_scrollbar_geometry(120.0, 0.0, 300.0);
    let bottom = compute_overflow_scrollbar_geometry(120.0, 300.0, 300.0);
    assert!(top.visible);
    assert!(top.thumb_height_ratio < 1.0);
    assert!(top.thumb_top_ratio < 0.01);
    assert!(bottom.thumb_top_ratio > top.thumb_top_ratio);
}
