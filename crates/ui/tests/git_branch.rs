use souris_shell_integration::ShellKind;
use souris_terminal_core::blocks::{GitBranch, GitCommandError, GitShellKind};
use souris_ui::git_branch::{
    BRANCH_POPUP_MAX_VISIBLE_ROWS, BRANCH_POPUP_ROW_HEIGHT, BranchPopupAnchor, BranchPopupState,
    branch_switch_command, compute_branch_popup_placement, filter_branch_indices,
    git_shell_kind_for_pane, sort_branches_for_display,
};

fn branch(name: &str, current: bool) -> GitBranch {
    GitBranch {
        name: name.to_owned(),
        local_name: name.to_owned(),
        remote: None,
        is_current: current,
    }
}

fn remote(name: &str) -> GitBranch {
    let (remote, local) = name.split_once('/').unwrap();
    GitBranch {
        name: name.to_owned(),
        local_name: local.to_owned(),
        remote: Some(remote.to_owned()),
        is_current: false,
    }
}

#[test]
fn sorts_current_first_then_locals_then_remotes_and_filters_fuzzy() {
    let mut branches = vec![
        remote("origin/topic"),
        branch("zeta", false),
        branch("main", true),
        branch("feature/login", false),
        remote("origin/main"),
    ];
    sort_branches_for_display(&mut branches);
    let names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "main",
            "feature/login",
            "zeta",
            "origin/main",
            "origin/topic"
        ]
    );

    let filtered: Vec<&str> = filter_branch_indices("feat", &branches)
        .into_iter()
        .map(|index| branches[index].name.as_str())
        .collect();
    assert_eq!(filtered, vec!["feature/login"]);
    let remote_filtered: Vec<&str> = filter_branch_indices("topic", &branches)
        .into_iter()
        .map(|index| branches[index].name.as_str())
        .collect();
    assert_eq!(remote_filtered, vec!["origin/topic"]);

    let all = filter_branch_indices("", &branches);
    assert_eq!(all, vec![0, 1, 2, 3, 4]);
}

#[test]
fn popup_state_handles_filter_navigation_scroll_and_stale_results() {
    let mut state = BranchPopupState::default();
    let generation = state.open();
    assert!(state.loading);
    assert!(state.apply_result(
        generation,
        true,
        false,
        vec![
            branch("main", true),
            branch("dev", false),
            remote("origin/topic")
        ]
    ));
    assert!(!state.loading);
    assert_eq!(state.filtered.len(), 3);
    assert_eq!(state.selected_branch().unwrap().name, "main");

    state.select_next();
    assert_eq!(state.selected_branch().unwrap().name, "dev");
    state.select_prev();
    assert_eq!(state.selected_branch().unwrap().name, "main");

    state.push_filter_char('t');
    state.push_filter_char('o');
    assert_eq!(state.selected_branch().unwrap().name, "origin/topic");
    state.pop_filter_char();
    state.pop_filter_char();
    assert_eq!(state.filtered.len(), 3);

    // Results from a previous popup generation are ignored.
    state.dismiss();
    let generation = state.open();
    assert!(!state.apply_result(
        generation.wrapping_sub(1),
        true,
        false,
        vec![branch("x", false)]
    ));
    assert!(state.apply_result(generation, true, false, vec![branch("only", true)]));
    assert_eq!(state.selected_branch().unwrap().name, "only");
}

#[test]
fn placement_opens_above_pill_and_clamps_to_viewport() {
    let anchor = BranchPopupAnchor {
        x: 40.0,
        y: 600.0,
        width: 120.0,
        height: 20.0,
    };
    let placement = compute_branch_popup_placement(anchor, 1000.0, 660.0, 4);
    assert_eq!(placement.visible_rows, 4);
    assert!(placement.y < anchor.y);
    assert!(placement.y >= 6.0);
    assert!(placement.x >= 6.0);
    assert!(placement.x + placement.width <= 1000.0 - 6.0 + 0.01);

    let near_top = BranchPopupAnchor {
        x: 950.0,
        y: 10.0,
        width: 40.0,
        height: 20.0,
    };
    let placement = compute_branch_popup_placement(near_top, 600.0, 400.0, 50);
    assert!(placement.visible_rows <= BRANCH_POPUP_MAX_VISIBLE_ROWS);
    assert!(
        (placement.y + placement.height <= 400.0 + 0.01)
            .then_some(())
            .is_some(),
        "popup must stay in viewport: {placement:?}"
    );
    assert!(placement.x + placement.width <= 600.0 - 6.0 + 0.01);
    let expected_px = 76.0 + placement.visible_rows as f32 * BRANCH_POPUP_ROW_HEIGHT;
    assert!((placement.height - expected_px.min(placement.height)).abs() < 0.01);
    assert!(placement.height >= 76.0 + BRANCH_POPUP_ROW_HEIGHT);
}

#[test]
fn branch_switch_command_and_shell_mapping_are_safe() {
    assert_eq!(
        git_shell_kind_for_pane(Some("pwsh"), ShellKind::Bash),
        GitShellKind::PowerShell
    );
    assert_eq!(
        git_shell_kind_for_pane(Some("cmd"), ShellKind::Bash),
        GitShellKind::Cmd
    );
    assert_eq!(
        git_shell_kind_for_pane(None, ShellKind::Bash),
        GitShellKind::Posix
    );

    let branches = vec![
        branch("main", true),
        branch("feature/login", false),
        remote("origin/topic"),
    ];
    assert_eq!(
        branch_switch_command(&branches[1], &branches, GitShellKind::Posix).unwrap(),
        "git switch 'feature/login'"
    );
    assert_eq!(
        branch_switch_command(&branches[2], &branches, GitShellKind::Posix).unwrap(),
        "git switch -c 'topic' --track 'origin/topic'"
    );

    let invalid = GitBranch {
        name: "-bad".to_owned(),
        local_name: "-bad".to_owned(),
        remote: None,
        is_current: false,
    };
    assert_eq!(
        branch_switch_command(&invalid, &branches, GitShellKind::Posix),
        Err(GitCommandError::InvalidBranchName)
    );
}
