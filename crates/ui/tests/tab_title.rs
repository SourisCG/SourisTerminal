use std::fs;

use souris_ui::panes::tabs::TabManager;
use souris_ui::tab_title::{MAX_TAB_TITLE_CHARS, normalize_custom_tab_title, resolve_tab_title};

#[test]
fn resolves_title_priority_manual_osc_folder_and_home_default() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = home.join("project");
    fs::create_dir_all(&project).unwrap();

    // Home/default folder falls back to the terminal name.
    assert_eq!(
        resolve_tab_title(None, None, Some(&home), Some(&home), "Souris"),
        "Souris"
    );
    // Subfolders show only the folder basename.
    assert_eq!(
        resolve_tab_title(None, None, Some(&project), Some(&home), "Souris"),
        "project"
    );
    // App/OSC title (opencode, etc.) overrides the folder name.
    assert_eq!(
        resolve_tab_title(
            None,
            Some("opencode"),
            Some(&project),
            Some(&home),
            "Souris"
        ),
        "opencode"
    );
    // Manual rename has the highest priority.
    assert_eq!(
        resolve_tab_title(
            Some("My build"),
            Some("opencode"),
            Some(&project),
            Some(&home),
            "Souris"
        ),
        "My build"
    );
    // Missing cwd falls back to the default name.
    assert_eq!(
        resolve_tab_title(None, None, None, Some(&home), "Souris"),
        "Souris"
    );
}

#[test]
fn tab_title_sanitizes_and_bounds_manual_input() {
    let cleaned = normalize_custom_tab_title("  safe\u{202e}title\n  ").unwrap();
    assert_eq!(cleaned, "safetitle");
    assert_eq!(normalize_custom_tab_title("   "), None);
    let long = "x".repeat(MAX_TAB_TITLE_CHARS + 10);
    assert_eq!(
        normalize_custom_tab_title(&long).unwrap().chars().count(),
        MAX_TAB_TITLE_CHARS
    );
}

#[test]
fn tab_manager_renames_and_reorders_without_losing_active_or_panes() {
    let (mut manager, first_tab, _p1) = TabManager::new();
    let (second_tab, _p2) = manager.add_tab();
    let (third_tab, _p3) = manager.add_tab();
    assert_eq!(manager.active_index(), 2);

    assert!(manager.rename_tab(1, Some("build".to_owned())));
    assert_eq!(manager.tabs()[1].custom_title.as_deref(), Some("build"));
    assert!(manager.rename_tab(1, None));
    assert_eq!(manager.tabs()[1].custom_title, None);

    // Move a non-active tab to the front; active tab remains active at its new index.
    assert!(manager.move_tab(0, 2));
    assert_eq!(
        manager.tabs().iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![second_tab, third_tab, first_tab]
    );
    assert_eq!(manager.active_tab().id, third_tab);
    assert_eq!(manager.active_index(), 1);

    // Move the active tab itself and keep it active.
    assert!(manager.move_tab(1, 0));
    assert_eq!(manager.active_tab().id, third_tab);
    assert_eq!(manager.active_index(), 0);
    assert!(!manager.move_tab(0, 0));
    assert!(!manager.move_tab(99, 0));
}
