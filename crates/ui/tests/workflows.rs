use std::fs;

use souris_ui::workflows::{
    MAX_WORKFLOWS, Workflow, WorkflowPromptState, expand_workflow, load_workflows,
    sanitize_workflow, workflow_parameters,
};

#[test]
fn sanitizes_workflows_and_extracts_unique_parameters() {
    let workflow = Workflow {
        name: "  Deploy  ".to_owned(),
        description: " deploy service ".to_owned(),
        command: "kubectl rollout restart deploy/{{service}} -n {{namespace}} --wait={{service}}"
            .to_owned(),
    };
    let clean = sanitize_workflow(workflow).expect("valid workflow");
    assert_eq!(clean.name, "Deploy");
    assert_eq!(clean.description, "deploy service");
    assert_eq!(
        workflow_parameters(&clean.command),
        vec!["service".to_owned(), "namespace".to_owned()]
    );
    assert!(
        sanitize_workflow(Workflow {
            name: " ".to_owned(),
            description: String::new(),
            command: "ls".to_owned(),
        })
        .is_none()
    );
    assert!(
        sanitize_workflow(Workflow {
            name: "empty".to_owned(),
            description: String::new(),
            command: "  \n ".to_owned(),
        })
        .is_none()
    );
}

#[test]
fn expands_workflow_parameters_and_validates_prompt_fields() {
    let command = "git checkout {{branch}} && git pull origin {{branch}}";
    assert!(workflow_parameters(command).contains(&"branch".to_owned()));
    assert_eq!(
        expand_workflow(command, &[("branch".to_owned(), "main".to_owned())]).as_deref(),
        Some("git checkout main && git pull origin main")
    );
    assert_eq!(expand_workflow(command, &[]), None);
    assert_eq!(
        expand_workflow(command, &[("branch".to_owned(), "  ".to_owned())]),
        None
    );
    assert_eq!(expand_workflow("ls -la", &[]).as_deref(), Some("ls -la"));
    assert_eq!(
        workflow_parameters("echo {{bad name}} {{ok}}"),
        vec!["ok".to_owned()]
    );

    let workflow = Workflow {
        name: "Echo".to_owned(),
        description: String::new(),
        command: "echo {{message}} {{count}}".to_owned(),
    };
    let mut prompt = WorkflowPromptState::new(workflow.clone()).expect("has params");
    assert_eq!(
        prompt.params,
        vec!["message".to_owned(), "count".to_owned()]
    );
    assert_eq!(prompt.expanded_command(), None);
    prompt.values[0] = "hello".to_owned();
    prompt.values[1] = "3".to_owned();
    assert_eq!(prompt.expanded_command().as_deref(), Some("echo hello 3"));
    assert!(
        WorkflowPromptState::new(Workflow {
            name: "Simple".to_owned(),
            description: String::new(),
            command: "ls".to_owned(),
        })
        .is_none()
    );
}

#[test]
fn loads_and_validates_workflows_json_with_caps_and_dedup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflows.json");
    assert!(load_workflows(&path).unwrap().is_empty());

    let mut many = String::from(r#"{"workflows":["#);
    for idx in 0..(MAX_WORKFLOWS + 10) {
        if idx > 0 {
            many.push(',');
        }
        many.push_str(&format!(r#"{{"name":"wf{idx}","command":"echo {idx}"}}"#));
    }
    many.push_str(r#",{"name":"wf1","command":"duplicate ignored"},{"name":"","command":"bad"},{"name":"badcmd","command":"  "}]}"#);
    fs::write(&path, many).unwrap();
    let capped = load_workflows(&path).unwrap();
    assert_eq!(capped.len(), MAX_WORKFLOWS);
    assert_eq!(
        capped[1].command, "echo 1",
        "duplicate name keeps first workflow"
    );

    let valid = r#"{
      "workflows": [
        {"name": "Status", "description": "Show status", "command": "git status"},
        {"name": "status", "command": "duplicate ignored"},
        {"name": "  ", "command": "ignored"},
        {"name": "Deploy", "command": "kubectl apply -f {{file}}"}
      ]
    }"#;
    fs::write(&path, valid).unwrap();
    let loaded = load_workflows(&path).unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].name, "Status");
    assert_eq!(loaded[1].name, "Deploy");

    fs::write(&path, "not json").unwrap();
    assert!(load_workflows(&path).is_err());
}
