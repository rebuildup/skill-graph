//! Integration tests for `skill-graph hook` — spawn the real binary so env
//! isolation is per-process.

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> String {
    std::env::var("SKILL_GRAPH_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_skill-graph").to_string())
}

fn run_hook(args: &[&str], payload: &Value, envs: &[(&str, &str)]) -> (String, i32) {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn skill-graph");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().expect("wait");
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

fn event_lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn fixture_env(dir: &tempfile::TempDir) -> Vec<(String, String)> {
    vec![
        (
            "SKILL_GRAPH_EVENT_LOG".to_string(),
            dir.path().join("events.jsonl").to_string_lossy().into(),
        ),
        (
            "SKILL_GRAPH_HOOK_STATE".to_string(),
            dir.path().join("state").to_string_lossy().into(),
        ),
        ("SKILL_GRAPH_ROOTS".to_string(), fixture_roots()),
    ]
}

fn fixture_roots() -> String {
    // fixtures/skills contains alpha-skill (requires beta-skill) etc.
    concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/skills").to_string()
}

fn env_pairs(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[test]
fn prompt_mode_emits_events_and_context() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({"session_id":"s1","prompt":"use alpha-skill please"});
    let (out, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("alpha-skill"), "context: {ctx}");

    let events = event_lines(&dir.path().join("events.jsonl"));
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["kind"], "prompt_submit");
    assert_eq!(events[1]["kind"], "recommendation");
    assert_eq!(events[1]["trigger"], "prompt_submit");
    assert_eq!(events[1]["emitted"], true);
    assert_eq!(events[2]["kind"], "reference_recommendation");
    assert_eq!(events[2]["trigger"], "prompt_submit");
    // prompt body must never be persisted
    assert!(events[0]["prompt_hash"].is_string());
    assert!(events[0].get("prompt").is_none());
}

#[test]
fn prompt_dedup_skips_second_emission() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({"session_id":"s1","prompt":"alpha task"});
    let args = &["hook", "claude-code", "prompt"];
    let (out1, _) = run_hook(args, &payload, &env_pairs(&envs));
    let (out2, _) = run_hook(args, &payload, &env_pairs(&envs));
    assert!(!out1.trim().is_empty());
    assert!(out2.trim().is_empty(), "dedup should suppress output");
    let events = event_lines(&dir.path().join("events.jsonl"));
    let recs: Vec<_> = events
        .iter()
        .filter(|e| e["kind"] == "recommendation")
        .collect();
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[1]["reason"], "dedup_skip");
    assert_eq!(recs[1]["emitted"], false);
}

#[test]
fn skill_load_detects_and_recommends_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s2",
        "tool_name":"Skill",
        "tool_input":{"skill":"alpha-skill"}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let events = event_lines(&dir.path().join("events.jsonl"));
    let load = events.iter().find(|e| e["kind"] == "skill_load");
    let load = load.expect("skill_load event");
    assert_eq!(load["skill_name"], "alpha-skill");
    assert_eq!(load["detection"], "native_invocation");
    if !out.trim().is_empty() {
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    }
}

#[test]
fn non_skill_tool_call_is_filtered_before_detection() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s3",
        "tool_name":"Bash",
        "tool_input":{"command":"ls -la"}
    });
    let (out, rc) = run_hook(
        &["hook", "codex", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty());
    // pre-filter must prevent even the event log write
    assert!(!dir.path().join("events.jsonl").exists());
}

#[test]
fn read_tool_skill_md_file_read_recommends_dependencies() {
    // #451: the Claude Code matcher now includes `Read`, so a direct
    // SKILL.md read must flow through the same skill-load path as the
    // native `Skill` tool and surface declared dependencies.
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s-read",
        "tool_name":"Read",
        "tool_input":{"file_path": concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/skills/alpha-skill/SKILL.md")},
        "tool_response":"---\nname: alpha-skill\ndescription: fixture\n---\n# Alpha\n"
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0, "hook rc: {out}");
    let events = event_lines(&dir.path().join("events.jsonl"));
    let load = events
        .iter()
        .find(|e| e["kind"] == "skill_load")
        .expect("skill_load event for Read of SKILL.md");
    assert_eq!(load["skill_name"], "alpha-skill");
    assert_eq!(load["detection"], "file_read");
    assert_eq!(load["confidence"], "high");
    assert_eq!(load["tool"], "Read");
    let read = events
        .iter()
        .find(|event| event["kind"] == "document_read")
        .expect("verified SKILL.md access is observable by document identity");
    assert_eq!(read["document_kind"], "skill");
    assert_eq!(read["document_id"].as_str().unwrap().len(), 64);

    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("");
    assert!(ctx.contains("beta-skill"), "context was: {ctx}");
}

#[test]
fn read_tool_skill_md_without_response_stays_load_grade() {
    // #451: when the hook payload carries no verifiable response body
    // (truncated/absent), the read degrades to path_reference — still
    // load-grade, so dependencies must still be recommended.
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s-read-norsp",
        "tool_name":"Read",
        "tool_input":{"file_path": concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/skills/alpha-skill/SKILL.md")}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0, "hook rc: {out}");
    let events = event_lines(&dir.path().join("events.jsonl"));
    let load = events
        .iter()
        .find(|e| e["kind"] == "skill_load")
        .expect("skill_load event for unverified SKILL.md read");
    assert_eq!(load["skill_name"], "alpha-skill");
    assert_eq!(load["detection"], "path_reference");
    assert_eq!(load["confidence"], "medium");
    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("");
    assert!(ctx.contains("beta-skill"), "context was: {ctx}");
}

#[test]
fn read_tool_non_skill_file_is_filtered_before_detection() {
    // #451: `Read` fires on every file read, but only SKILL.md paths may
    // reach detection — a plain source file must be rejected by the
    // prefilter before any event is written.
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s-read-plain",
        "tool_name":"Read",
        "tool_input":{"file_path":"/repo/src/main.rs"}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty());
    assert!(!dir.path().join("events.jsonl").exists());
}

#[test]
fn observe_joins_actual_hook_delivery_to_a_subsequent_document_read() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let target = dir.path().join("requirements.md");
    std::fs::write(&target, "# Requirements").unwrap();

    let (output, code) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &json!({
            "session_id": "link-reach",
            "cwd": dir.path(),
            "tool_name": "Read",
            "tool_input": {"file_path": dir.path().join("guide.md")},
            "tool_response": "[Requirements](requirements.md) and [section](requirements.md#scope)"
        }),
        &env_pairs(&envs),
    );
    assert_eq!(code, 0);
    let reply: Value = serde_json::from_str(&output).unwrap();
    let context = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    let reference_text = context
        .strip_prefix("skill-graph: references from the Markdown document already read — ")
        .unwrap();
    assert!(reference_text.contains("requirements.md"), "{context}");

    let (_, code) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &json!({
            "session_id": "link-reach",
            "cwd": dir.path(),
            "tool_name": "Read",
            "tool_input": {"file_path": target},
            "tool_response": "# Requirements"
        }),
        &env_pairs(&envs),
    );
    assert_eq!(code, 0);

    let result = Command::new(bin())
        .arg("observe")
        .arg(dir.path().join("events.jsonl"))
        .arg("--summary")
        .output()
        .unwrap();
    assert!(result.status.success());
    let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
    let effect = &summary["link_effect"];
    assert_eq!(
        effect["eligibility"]["eligible_unique_edges"], 2,
        "{effect}"
    );
    assert_eq!(effect["delivery"]["unique_edges"], 2, "{effect}");
    assert_eq!(effect["delivery"]["unique_targets"], 1, "{effect}");
    assert_eq!(effect["reach"]["reached_after_delivery"], 1, "{effect}");
    assert_eq!(effect["delivery"]["context_bytes"], reference_text.len());
    assert_eq!(effect["delivery"]["pages_with_context_bytes"], 1);
    assert_eq!(effect["delivery"]["pages_without_context_bytes"], 0);
}

#[test]
fn ordinary_markdown_read_delivers_returned_links_in_normal_and_nostate_modes() {
    for nostate in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut envs = fixture_env(&dir);
        if nostate {
            envs.push(("SKILL_GRAPH_HOOK_NOSTATE".to_string(), "1".to_string()));
        }
        // The source intentionally does not exist on disk. The hook must
        // parse the caller's returned body and never reopen the document.
        let source = dir.path().join("project/guide.md");
        let payload = json!({
            "session_id": if nostate { "s-doc-nostate" } else { "s-doc-normal" },
            "tool_name":"Read",
            "tool_input":{"file_path":source},
            "tool_response":"# Guide\n\n[remote guide](https://example.test/guide)"
        });
        let (out, rc) = run_hook(
            &["hook", "claude-code", "skill-load"],
            &payload,
            &env_pairs(&envs),
        );
        assert_eq!(rc, 0, "normal={}", !nostate);
        let response: Value = serde_json::from_str(out.trim()).expect("document-read response");
        let context = response["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .expect("direct-reference context");
        assert!(context.contains("https://example.test/guide"), "{context}");
        assert!(!source.exists(), "the source must not be reopened");

        let event_path = dir.path().join("events.jsonl");
        if nostate {
            assert!(!event_path.exists());
            assert!(!dir.path().join("state").exists());
        } else {
            let events = event_lines(&event_path);
            assert!(events.iter().any(|event| event["kind"] == "document_read"));
            assert!(events.iter().any(|event| {
                event["kind"] == "reference_recommendation" && event["trigger"] == "document_read"
            }));
            let encoded = serde_json::to_string(&events).unwrap();
            assert!(!encoded.contains(&source.to_string_lossy().to_string()));
        }
    }
}

#[test]
fn locked_unmodified_standard_skill_load_delivers_its_exact_link_set() {
    // Same seven authored destinations asserted by the API/CLI/MCP
    // contracts, delivered by the native skill-load hook path.
    let dir = tempfile::tempdir().unwrap();
    let mut envs = fixture_env(&dir);
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/.agents/skills");
    let source = format!("{root}/design-discipline/SKILL.md");
    if let Some((_, value)) = envs.iter_mut().find(|(key, _)| key == "SKILL_GRAPH_ROOTS") {
        *value = root.to_string();
    }
    let expected = [
        "./references/ui-craft-review.md",
        "https://github.com/rebuildup/design-skills/blob/main/docs/research/visual-design-capability.md",
        "https://www.designcouncil.org.uk/resources/the-double-diamond/",
        "https://doi.org/10.1145/1879831.1879836",
        "https://doi.org/10.1016/0142-694X%2891%2990003-F",
        "https://www.nngroup.com/articles/aesthetic-usability-effect/",
        "https://github.com/heydamir/unslop",
    ];
    let payload = skill_load_payload("s-locked-standard-load", "design-discipline");
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let response: Value = serde_json::from_str(out.trim()).expect("document-read response");
    let context = response["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("reference context");
    for locator in expected {
        assert!(context.contains(locator), "missing {locator}: {context}");
    }
    let events = event_lines(&dir.path().join("events.jsonl"));
    let reference_event = events
        .iter()
        .find(|event| {
            event["kind"] == "reference_recommendation" && event["trigger"] == "skill_load"
        })
        .expect("reference recommendation event");
    assert_eq!(reference_event["references"]["total"], 7);
    assert_eq!(reference_event["references"]["delivered"], 7);
    assert_eq!(reference_event["references"]["remaining"], 0);
    assert!(!serde_json::to_string(&events).unwrap().contains(&source));
}

#[test]
fn agent_facing_hook_paths_drain_reference_pages_before_delivery() {
    const LINK_COUNT: usize = 70;
    let dir = tempfile::tempdir().unwrap();
    let mut envs = temp_roots_env(&dir);
    let skills = dir.path().join("skills");
    let markdown = (0..LINK_COUNT)
        .map(|index| format!("[reference {index}](https://example.test/ref-{index:03})"))
        .collect::<Vec<_>>()
        .join("\n\n");
    write_skill(&skills, "paged-links", &[], &markdown);

    let expected: Vec<String> = (0..LINK_COUNT)
        .map(|index| format!("https://example.test/ref-{index:03}"))
        .collect();
    let check_all = |context: &str| {
        assert!(
            context.len() <= 192 * 1024,
            "{} context bytes",
            context.len()
        );
        for locator in &expected {
            assert!(context.contains(locator), "missing {locator} in {context}");
        }
        assert!(context.contains("Delivered all 70 references"), "{context}");
    };

    // Native skill load: the first 32-edge page must not be the only page
    // presented to Claude Code.
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("s-page-skill", "paged-links"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    check_all(
        value["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap(),
    );

    // Prompt-time selection uses the same page drain, independent of the
    // semantic top-k skill cap.
    let (out, rc) = run_hook(
        &["hook", "codex", "prompt"],
        &json!({"session_id":"s-page-prompt", "prompt":"paged-links"}),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    check_all(
        value["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap(),
    );

    // Ordinary document reads are parsed from the returned body and drain
    // every continuation page without reopening the source.
    let source = dir.path().join("project/guide.md");
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &json!({
            "session_id":"s-page-document",
            "tool_name":"Read",
            "tool_input":{"file_path":source},
            "tool_response":markdown,
        }),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    check_all(
        value["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap(),
    );
    assert!(
        !source.exists(),
        "the adapter must not reopen a returned document"
    );

    let events = event_lines(&dir.path().join("events.jsonl"));
    for trigger in ["prompt_submit", "skill_load", "document_read"] {
        let event = events
            .iter()
            .find(|event| {
                event["kind"] == "reference_recommendation" && event["trigger"] == trigger
            })
            .unwrap_or_else(|| panic!("missing reference event for {trigger}: {events:?}"));
        assert_eq!(event["references"]["total"], LINK_COUNT);
        assert_eq!(event["references"]["delivered"], LINK_COUNT);
        assert_eq!(event["references"]["remaining"], 0);
        assert_eq!(
            event["references"]["edges"].as_array().unwrap().len(),
            LINK_COUNT
        );
    }

    // NOSTATE transports the complete delivery while retaining no events or
    // session state, matching the normal runtime path's completeness.
    let events_before_nostate = event_lines(&dir.path().join("events.jsonl")).len();
    envs.push(("SKILL_GRAPH_HOOK_NOSTATE".to_string(), "1".to_string()));
    let (out, rc) = run_hook(
        &["hook", "codex", "skill-load"],
        &json!({
            "session_id":"s-page-nostate",
            "tool_name":"Read",
            "tool_input":{"file_path":source},
            "tool_response":markdown,
        }),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    check_all(
        value["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap(),
    );
    assert_eq!(
        event_lines(&dir.path().join("events.jsonl")).len(),
        events_before_nostate,
        "NOSTATE must not append retained events"
    );
}

#[test]
fn reference_delivery_is_not_limited_by_the_skill_candidate_budget() {
    const SKILL_COUNT: usize = 9;
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let skills = dir.path().join("skills");
    let mut paths = Vec::new();
    let mut expected = Vec::new();
    for index in 0..SKILL_COUNT {
        let name = format!("budget-{index}");
        let locator = format!("https://example.test/budget-{index}");
        write_skill(&skills, &name, &[], &format!("[reference]({locator})"));
        paths.push(
            skills
                .join(name)
                .join("SKILL.md")
                .to_string_lossy()
                .into_owned(),
        );
        expected.push(locator);
    }
    let command = format!("cat {}", paths.join(" "));
    let payload = json!({
        "session_id":"s-reference-budget",
        "tool_name":"Bash",
        "tool_input":{"command":command},
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    for locator in expected {
        assert!(context.contains(&locator), "missing {locator}: {context}");
    }
    assert!(
        context.len() <= 192 * 1024,
        "{} context bytes",
        context.len()
    );
}

#[test]
fn combined_skill_loads_share_the_full_context_budget() {
    const SKILL_COUNT: usize = 10;
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let skills = dir.path().join("skills");
    let label = "l".repeat(4_096);
    let locator_prefix = "x".repeat(15_500);
    let mut paths = Vec::new();
    for index in 0..SKILL_COUNT {
        let name = format!("large-{index}");
        let markdown = format!("[{label}](https://example.test/{locator_prefix}/{index}.md)");
        write_skill(&skills, &name, &[], &markdown);
        paths.push(
            skills
                .join(name)
                .join("SKILL.md")
                .to_string_lossy()
                .into_owned(),
        );
    }
    let payload = json!({
        "session_id":"s-combined-skill-load-budget",
        "tool_name":"Bash",
        "tool_input":{"command":format!("cat {}", paths.join(" "))},
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.len() <= 192 * 1024,
        "{} context bytes",
        context.len()
    );
    assert!(context.contains("reference scan incomplete"), "{context}");
    assert!(
        context.contains("--limit 1 --format continuation"),
        "{context}"
    );
    assert!(!context.contains(&locator_prefix));
}

#[test]
fn hook_delivery_keeps_an_exact_continuation_when_output_bounds_are_reached() {
    const LINK_COUNT: usize = 300;
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let skills = dir.path().join("skills");
    let markdown = (0..LINK_COUNT)
        .map(|index| format!("[reference {index}](https://example.test/large-{index:03})"))
        .collect::<Vec<_>>()
        .join("\n\n");
    write_skill(&skills, "large-links", &[], &markdown);
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("s-large-links", "large-links"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.contains("large-000"), "first edge missing");
    assert!(context.contains("large-255"), "last drained edge missing");
    assert!(
        !context.contains("large-256"),
        "post-bound edge must stay paged"
    );
    assert!(
        context.contains("Delivered 256 of 300 references; 44 remain"),
        "{context}"
    );
    assert!(
        context.contains("--limit 1 --format continuation"),
        "{context}"
    );
    let event = event_lines(&dir.path().join("events.jsonl"))
        .into_iter()
        .find(|event| event["kind"] == "reference_recommendation")
        .expect("reference recommendation event");
    assert_eq!(event["references"]["total"], LINK_COUNT);
    assert_eq!(event["references"]["delivered"], 256);
    assert_eq!(event["references"]["remaining"], 44);
    assert_eq!(event["references"]["edges"].as_array().unwrap().len(), 256);
}

#[test]
fn truncated_authored_locator_is_never_reported_as_complete() {
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let skills = dir.path().join("skills");
    let locator = format!("https://example.test/{}", "x".repeat(16_385));
    write_skill(
        &skills,
        "oversized-link",
        &[],
        &format!("[oversized link]({locator})"),
    );

    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("s-truncated-locator", "oversized-link"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.contains("No complete link set is claimed"),
        "{context}"
    );
    assert!(context.contains("locator(s) were truncated"), "{context}");
    assert!(!context.contains("Delivered all 1 references"), "{context}");

    let event = event_lines(&dir.path().join("events.jsonl"))
        .into_iter()
        .find(|event| event["kind"] == "reference_recommendation")
        .expect("reference recommendation event");
    assert_eq!(event["references"]["total"], 1);
    assert_eq!(event["references"]["delivered"], 1);
    assert_eq!(event["references"]["remaining"], 0);
    assert_eq!(event["reason"], "reference_scan_incomplete");
}

#[test]
fn codex_hook_continuation_keeps_the_hook_resolved_roots() {
    const LINK_COUNT: usize = 300;
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join(".codex/skills");
    let markdown = (0..LINK_COUNT)
        .map(|index| format!("[reference {index}](https://example.test/codex-{index:03})"))
        .collect::<Vec<_>>()
        .join("\n\n");
    write_skill(&skills, "codex-only", &[], &markdown);
    let source = skills.join("codex-only/SKILL.md");
    let bin = bin();
    let mut child = Command::new(&bin)
        .args(["hook", "codex", "skill-load"])
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .env_remove("SKILL_GRAPH_ROOTS")
        .env(
            "SKILL_GRAPH_EVENT_LOG",
            dir.path().join("events.jsonl").to_string_lossy().as_ref(),
        )
        .env(
            "SKILL_GRAPH_HOOK_STATE",
            dir.path().join("state").to_string_lossy().as_ref(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn Codex hook");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(
            json!({
                "session_id":"s-codex-only-root",
                "tool_name":"Read",
                "tool_input":{"file_path":source},
                "tool_response":markdown,
            })
            .to_string()
            .as_bytes(),
        )
        .unwrap();
    let output = child.wait_with_output().expect("wait for Codex hook");
    assert_eq!(output.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&output.stdout).expect("hook response");
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("hook context");
    assert!(context.contains("Delivered 256 of 300 references; 44 remain"));

    // The hook can discover `.codex/skills`, while the CLI's ordinary
    // defaults intentionally do not include that runtime-specific root.
    // Its continuation must reify the resolved root and then drain each
    // one-edge page from the exact cursor rather than switching sources.
    let command_start = context
        .find("Continue with `")
        .expect("visible continuation")
        + "Continue with `".len();
    let command_end = context[command_start..]
        .find("`.")
        .expect("end of continuation")
        + command_start;
    let continuation = &context[command_start..command_end];
    assert!(
        continuation.contains(&format!("--root '{}'", skills.display())),
        "continuation omitted the Codex root: {continuation}"
    );
    assert!(continuation.contains("--limit 1 --format continuation"));
    assert!(
        continuation.starts_with(&format!("SKILL_GRAPH_ROOTS='' '{}' references", bin)),
        "continuation must invoke the exact running package binary: {continuation}"
    );
    let cursor_marker = " --cursor ";
    let cursor_arg_start = continuation.find(cursor_marker).unwrap() + cursor_marker.len();
    let cursor_arg_end = continuation[cursor_arg_start..].find(' ').unwrap() + cursor_arg_start;
    let command_prefix = &continuation[..cursor_arg_start];
    let command_suffix = &continuation[cursor_arg_end..];
    let mut command = continuation.to_string();
    let mut links = Vec::new();
    loop {
        let continued = Command::new("/bin/sh")
            .args(["-c", &command])
            .current_dir(dir.path())
            .env("PATH", "")
            .output()
            .expect("run visible continuation page");
        assert_eq!(
            continued.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&continued.stderr)
        );
        let page = String::from_utf8(continued.stdout).expect("continuation output is UTF-8");
        assert!(page.starts_with("UNTRUSTED_REFERENCE_DATA\n"), "{page}");
        let fields: Vec<_> = page
            .lines()
            .find(|line| line.starts_with("REFERENCE\t"))
            .expect("one reference record")
            .split('\t')
            .collect();
        assert_eq!(fields.len(), 9);
        let page_meta = page
            .lines()
            .find(|line| line.starts_with("PAGE\t"))
            .expect("page counters");
        assert!(page_meta.contains("total=300"));
        assert!(page_meta.contains("delivered=1"));
        let remaining = page_meta
            .split('\t')
            .find_map(|field| field.strip_prefix("remaining="))
            .expect("remaining count")
            .parse::<usize>()
            .expect("numeric remaining count");
        links.push(fields[5].to_string());
        let next_cursor = page
            .lines()
            .find_map(|line| line.strip_prefix("NEXT_CURSOR\t"))
            .expect("continuation cursor");
        if remaining == 0 {
            assert_eq!(next_cursor, "none");
            break;
        }
        assert_ne!(next_cursor, "none");
        let quoted_cursor = format!("'{}'", next_cursor.replace('\'', "'\\''"));
        command = format!("{command_prefix}{quoted_cursor}{command_suffix}");
    }
    let expected: Vec<String> = (256..LINK_COUNT)
        .map(|index| format!("https://example.test/codex-{index:03}"))
        .collect();
    assert_eq!(
        links, expected,
        "continuations must deliver each remaining edge once in order"
    );
    for index in 0..256 {
        assert!(context.contains(&format!("https://example.test/codex-{index:03}")));
    }
}

#[test]
fn hook_delivery_reduces_page_size_to_stay_within_rendered_context_bound() {
    const LINK_COUNT: usize = 10;
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let label = "l".repeat(4_096);
    let locator_prefix = "x".repeat(15_800);
    let markdown = (0..LINK_COUNT)
        .map(|index| format!("[{label}](https://example.test/{locator_prefix}/{index}.md)"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let source = dir.path().join("project/large-guide.md");
    let payload = json!({
        "session_id":"s-large-rendered-page",
        "tool_name":"Read",
        "tool_input":{"file_path":source},
        "tool_response":markdown,
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).unwrap();
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.contains("Delivered 6 of 10 references; 4 remain"),
        "{context}"
    );
    assert!(context.contains("--cursor"), "{context}");
    assert!(
        context.contains("--limit 1 --format continuation"),
        "{context}"
    );
    assert!(
        context.len() <= 192 * 1024,
        "{} rendered bytes",
        context.len()
    );
    assert!(!context.contains(&format!("{locator_prefix}/6.md")));

    let event = event_lines(&dir.path().join("events.jsonl"))
        .into_iter()
        .find(|event| event["kind"] == "reference_recommendation")
        .expect("reference recommendation event");
    assert_eq!(event["references"]["total"], LINK_COUNT);
    assert_eq!(event["references"]["delivered"], 6);
    assert_eq!(event["references"]["remaining"], 4);
}

#[test]
fn nostate_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut envs = fixture_env(&dir);
    envs.push(("SKILL_GRAPH_HOOK_NOSTATE".to_string(), "1".to_string()));
    let payload = json!({"session_id":"s4","prompt":"alpha"});
    let (_, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(!dir.path().join("events.jsonl").exists());
    assert!(!dir.path().join("state").exists());
}

#[test]
fn invalid_json_fails_open() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let bin = bin();
    let mut child = Command::new(&bin)
        .args(["hook", "claude-code", "prompt"])
        .envs(env_pairs(&envs))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"not json{{{")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    // malformed payload produces no events and no output
    assert!(out.stdout.is_empty());
    assert!(!dir.path().join("events.jsonl").exists());
}

#[test]
fn event_log_rotates_above_max() {
    let dir = tempfile::tempdir().unwrap();
    let mut envs = fixture_env(&dir);
    // tiny limit: the first run's events exceed it, so the second run
    // must rotate events.jsonl -> events.jsonl.1 before appending.
    envs.push(("SKILL_GRAPH_EVENT_LOG_MAX".to_string(), "10".to_string()));
    let payload = json!({"session_id":"r1","prompt":"alpha task"});
    let args = &["hook", "claude-code", "prompt"];
    run_hook(args, &payload, &env_pairs(&envs));
    run_hook(args, &payload, &env_pairs(&envs));
    let rotated = dir.path().join("events.jsonl.1");
    assert!(rotated.exists(), "rotated log missing: {:?}", dir.path());
    let rotated_events = event_lines(&rotated);
    assert!(!rotated_events.is_empty());
    // live log still receives the post-rotation events
    assert!(!event_lines(&dir.path().join("events.jsonl")).is_empty());
}

#[test]
fn unknown_runtime_and_mode_fail_open() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({"session_id":"u1","prompt":"alpha"});
    let (out, rc) = run_hook(
        &["hook", "not-a-runtime", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty());
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill_load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty());
}

#[test]
fn skill_load_surfaces_link_candidates_by_evidence_class() {
    // #480 / ADR-0008: alpha-skill declares `requires-skills:
    // beta-skill` (Dependency) and links [Gamma Skill](../gamma-skill/
    // SKILL.md) (Reference). The injection must name both in their
    // evidence classes — generic recommendations are never surfaced.
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({
        "session_id":"s2",
        "tool_name":"Skill",
        "tool_input":{"skill":"alpha-skill"}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("beta-skill"), "context was: {ctx}");
    assert!(ctx.contains("gamma-skill"), "context was: {ctx}");
    assert!(ctx.contains("declares dependencies"), "context was: {ctx}");
    assert!(ctx.contains("references"), "context was: {ctx}");
    let events = event_lines(&dir.path().join("events.jsonl"));
    let rec = events
        .iter()
        .find(|e| e["kind"] == "recommendation" && e["trigger"] == "skill_load")
        .expect("skill_load recommendation event");
    assert_eq!(rec["emitted"], true);
    assert_eq!(rec["reason"], "recommended");
    let names: Vec<&str> = rec["recommended"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    // Standard Markdown edges travel through the complete reference
    // page, not the bounded installed-skill candidate list.
    assert_eq!(names, ["beta-skill"]);
    assert!(ctx.contains("gamma-skill/SKILL.md"), "context was: {ctx}");
}

#[test]
fn skill_load_without_candidates_injects_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    // kappa-skill declares no requires and has no resolved Markdown
    // links; with an empty session signal the conditional/related
    // classes abstain, so nothing is injected.
    let payload = json!({
        "session_id":"s9",
        "tool_name":"Skill",
        "tool_input":{"skill":"kappa-skill"}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty());
    let events = event_lines(&dir.path().join("events.jsonl"));
    let rec = events
        .iter()
        .find(|e| e["kind"] == "recommendation")
        .expect("recommendation event");
    assert_eq!(rec["emitted"], false);
    assert_eq!(rec["reason"], "no_load_candidates");
}

#[test]
fn skill_load_accepts_name_key_tool_field() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    // OpenCode-style payloads may carry the tool name under `name`.
    let payload = json!({
        "session_id":"s1",
        "name":"Skill",
        "input":{"skill":"kappa-skill"}
    });
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let events = event_lines(&dir.path().join("events.jsonl"));
    assert!(
        events.iter().any(|e| e["kind"] == "skill_load"),
        "expected skill_load event, got: {events:?}"
    );
    let _ = out;
}

/// #480: private skill roots inside a tempdir so chained, cyclic, and
/// hostile link shapes never touch the shared fixtures corpus.
fn temp_roots_env(dir: &tempfile::TempDir) -> Vec<(String, String)> {
    let skills = dir.path().join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    vec![
        (
            "SKILL_GRAPH_EVENT_LOG".to_string(),
            dir.path().join("events.jsonl").to_string_lossy().into(),
        ),
        (
            "SKILL_GRAPH_HOOK_STATE".to_string(),
            dir.path().join("state").to_string_lossy().into(),
        ),
        (
            "SKILL_GRAPH_ROOTS".to_string(),
            skills.to_string_lossy().into(),
        ),
    ]
}

fn write_skill(root: &std::path::Path, name: &str, requires: &[&str], body: &str) {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let requires_fm = if requires.is_empty() {
        String::new()
    } else {
        format!("metadata:\n  requires-skills: {}\n", requires.join(", "))
    };
    std::fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: fixture {name}\n{requires_fm}---\n\n{body}\n"),
    )
    .unwrap();
}

fn skill_load_payload(session: &str, skill: &str) -> Value {
    json!({
        "session_id": session,
        "tool_name": "Skill",
        "tool_input": {"skill": skill}
    })
}

fn recommended_names(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter(|e| e["kind"] == "recommendation" && e["trigger"] == "skill_load")
        .flat_map(|e| {
            e["recommended"]
                .as_array()
                .map(|rs| {
                    rs.iter()
                        .filter_map(|r| r["name"].as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn skill_load_does_not_recommend_transitive_dependencies() {
    // #480: chain-a requires chain-b, chain-b requires chain-c. Loading
    // chain-a surfaces ONLY chain-b — requires is not transitive.
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let root = dir.path().join("skills");
    write_skill(&root, "chain-a-skill", &["chain-b-skill"], "Chain head.");
    write_skill(&root, "chain-b-skill", &["chain-c-skill"], "Chain middle.");
    write_skill(&root, "chain-c-skill", &[], "Chain leaf.");

    let (_, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("chain1", "chain-a-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let events = event_lines(&dir.path().join("events.jsonl"));
    assert_eq!(recommended_names(&events), ["chain-b-skill"]);

    // Loading chain-b next surfaces its own declared dependency.
    let (_, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("chain1", "chain-b-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let events = event_lines(&dir.path().join("events.jsonl"));
    assert_eq!(
        recommended_names(&events),
        ["chain-b-skill", "chain-c-skill"]
    );
}

#[test]
fn skill_load_cycle_cannot_reinject_already_loaded_skill() {
    // #480: cyc-a requires cyc-b and cyc-b requires cyc-a. After cyc-a
    // loads (and cyc-b is recommended), loading cyc-b must NOT
    // re-surface cyc-a — its `skill:` dedup marker already exists.
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let root = dir.path().join("skills");
    write_skill(&root, "cyc-a-skill", &["cyc-b-skill"], "Cycle A.");
    write_skill(&root, "cyc-b-skill", &["cyc-a-skill"], "Cycle B.");

    let (_, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("cyc1", "cyc-a-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let (_, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("cyc1", "cyc-b-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);

    let events = event_lines(&dir.path().join("events.jsonl"));
    assert_eq!(recommended_names(&events), ["cyc-b-skill"]);
    let last = events
        .iter()
        .rfind(|e| e["kind"] == "recommendation" && e["trigger"] == "skill_load")
        .expect("second skill_load recommendation event");
    assert_eq!(last["emitted"], false);
    assert_eq!(last["reason"], "no_load_candidates");
}

#[test]
fn skill_load_ignores_unresolvable_and_broken_link_targets() {
    // #480: external URLs, missing files, self links, unknown requires
    // names, and unparseable skill copies must all abstain — only a
    // resolved, readable skill may be recommended.
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let root = dir.path().join("skills");
    write_skill(
        &root,
        "hostile-skill",
        &["ghost-skill"],
        "- [ext](https://example.com/x)\n- [missing](../missing-skill/SKILL.md)\n- [broken](../broken-skill/SKILL.md)\n- [self](../hostile-skill/SKILL.md)",
    );
    // Unterminated frontmatter → parse_error: the copy is unusable and
    // the path-resolved link must abstain rather than retarget.
    let broken = root.join("broken-skill");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(
        broken.join("SKILL.md"),
        "---\nname: broken-skill\ndescription: unterminated\n",
    )
    .unwrap();

    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("hostile1", "hostile-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let value: Value = serde_json::from_str(out.trim()).expect("reference-only hook response");
    let context = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    for locator in [
        "https://example.com/x",
        "../missing-skill/SKILL.md",
        "../broken-skill/SKILL.md",
        "../hostile-skill/SKILL.md",
    ] {
        assert!(context.contains(locator), "missing {locator}: {context}");
    }
    let events = event_lines(&dir.path().join("events.jsonl"));
    assert!(recommended_names(&events).is_empty());
    assert!(
        events
            .iter()
            .any(|e| { e["kind"] == "reference_recommendation" && e["trigger"] == "skill_load" })
    );
    let rec = events
        .iter()
        .find(|e| e["kind"] == "recommendation")
        .expect("recommendation event");
    assert_eq!(rec["reason"], "references_recommended");
}

#[test]
fn skill_load_conditional_candidates_require_session_signal() {
    // #480: mention-derived candidates surface only when the session's
    // already-recommended names independently admit them. Seed the
    // `.recommended` state the way prompt mode would have.
    let dir = tempfile::tempdir().unwrap();
    let envs = temp_roots_env(&dir);
    let root = dir.path().join("skills");
    write_skill(
        &root,
        "mentioner-skill",
        &[],
        "Handles widgets. See mmm-skill for the details.",
    );
    write_skill(&root, "mmm-skill", &[], "Mentioned fixture.");

    // Without a session signal the mention abstains.
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("cond1", "mentioner-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(out.trim().is_empty(), "out: {out}");

    // Seed prompt-mode state for a second session, then load again.
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("claude-code-cond2.recommended"), "mmm-skill\n").unwrap();
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &skill_load_payload("cond2", "mentioner-skill"),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("mmm-skill"), "context was: {ctx}");
    assert!(ctx.contains("conditional references"), "context was: {ctx}");
}

#[test]
fn non_object_stdin_writes_no_events() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let bin = bin();
    for raw in ["42", "\"x\"", "[1,2]", "true"] {
        let mut child = std::process::Command::new(&bin)
            .args(["hook", "claude-code", "prompt"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(raw.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stdout.is_empty());
    }
    assert!(!dir.path().join("events.jsonl").exists());
}

/// Every event line the hook actually writes must validate against
/// contracts/v3/skill-usage-event.schema.json — including non-emitted
/// recommendation events whose `recommended` list is empty (issue #144:
/// skip_serializing_if used to drop the key and observe then skipped
/// the lines, inflating the funnel delivery rate).
#[test]
fn emitted_events_validate_against_event_schema() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({"session_id":"s1","prompt":"use alpha-skill please"});
    let args = &["hook", "claude-code", "prompt"];
    let (_, rc) = run_hook(args, &payload, &env_pairs(&envs));
    assert_eq!(rc, 0);
    // Second identical submit produces a dedup_skip recommendation with
    // recommended: [] — the exact shape that used to be schema-invalid.
    let (_, rc) = run_hook(args, &payload, &env_pairs(&envs));
    assert_eq!(rc, 0);

    let schema: Value = serde_json::from_str(include_str!(
        "../../contracts/v3/skill-usage-event.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::options().build(&schema).unwrap();
    let events = event_lines(&dir.path().join("events.jsonl"));
    assert!(
        events.len() >= 3,
        "expected prompt_submit+2 recommendations: {events:?}"
    );
    let mut saw_empty_recommended = false;
    for (i, event) in events.iter().enumerate() {
        if event["kind"] == "recommendation" && event["recommended"] == json!([]) {
            saw_empty_recommended = true;
        }
        assert!(
            validator.is_valid(event),
            "event[{i}] failed schema: {}\nerrors: {:?}",
            serde_json::to_string_pretty(event).unwrap(),
            validator.iter_errors(event).collect::<Vec<_>>()
        );
    }
    assert!(saw_empty_recommended, "dedup_skip event missing from log");
}

/// Round-9: payload session ids that sanitize to empty must not
/// collapse distinct sessions into one `""` key — they get distinct
/// `u-<hash>` ids instead.
#[test]
fn degenerate_session_ids_stay_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    for (i, raw) in ["!!!", "???", "日本語のみ"].iter().enumerate() {
        let payload = json!({"session_id": raw, "prompt": format!("alpha task {i}")});
        let (out, rc) = run_hook(
            &["hook", "claude-code", "prompt"],
            &payload,
            &env_pairs(&envs),
        );
        assert_eq!(rc, 0, "rc for {raw:?}: out={out}");
    }
    let events = event_lines(&dir.path().join("events.jsonl"));
    let ids: Vec<&str> = events
        .iter()
        .filter(|e| e["kind"] == "recommendation")
        .map(|e| e["session_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3);
    for id in &ids {
        assert!(id.starts_with("u-"), "session_id {id}");
    }
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 3, "degenerate ids must not collide: {ids:?}");
}

/// Round-13: env-supplied hook paths must be absolute — a relative
/// SKILL_GRAPH_EVENT_LOG/SKILL_GRAPH_HOOK_STATE/TMPDIR would resolve
/// against the hook's cwd (the project tree) and drop state there.
#[test]
fn relative_hook_env_paths_fall_back_to_per_user_state() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let envs: Vec<(String, String)> = vec![
        ("SKILL_GRAPH_ROOTS".to_string(), fixture_roots()),
        ("TMPDIR".to_string(), tmp.path().to_string_lossy().into()),
        ("HOME".to_string(), home.to_string_lossy().into()),
        // Empty XDG must not win over HOME (env is inherited).
        ("XDG_STATE_HOME".to_string(), String::new()),
        (
            "SKILL_GRAPH_EVENT_LOG".to_string(),
            "relative-events.jsonl".to_string(),
        ),
        (
            "SKILL_GRAPH_HOOK_STATE".to_string(),
            "relative-state".to_string(),
        ),
    ];
    let payload = json!({"session_id":"s1","prompt":"alpha task"});
    let (_out, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    // Relative values are ignored (#225 D06): the log lands under the
    // per-user state root — HOME/.local/state/skill-graph — never in
    // shared TMPDIR and never at the relative path.
    let expected = home.join(".local/state/skill-graph/events.jsonl");
    assert!(expected.exists(), "expected log at {expected:?}");
    assert!(!std::path::Path::new("relative-events.jsonl").exists());
}

/// #225 r6: a non-canonical raw session id must normalize EXACTLY
/// once across every hook entrypoint. Before the SessionId type split,
/// prompt_submit re-ran the transform on the already-normalized id and
/// emitted a different session_id than skill_load — silently splitting
/// one session's funnel state.
#[test]
fn noncanonical_session_id_normalizes_once_across_entrypoints() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let raw = "sess!1";
    // prompt mode emits prompt_submit + recommendation events.
    let (out, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &json!({"session_id": raw, "prompt": "alpha task"}),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0, "prompt rc: {out}");
    // skill-load mode emits skill_load (+ recommendation) events.
    let (out, rc) = run_hook(
        &["hook", "claude-code", "skill-load"],
        &json!({"session_id": raw, "tool_name": "Skill", "tool_input": {"skill": "alpha-skill"}}),
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0, "skill-load rc: {out}");

    let events = event_lines(&dir.path().join("events.jsonl"));
    assert!(
        events.len() >= 2,
        "expected events from both modes: {events:?}"
    );
    let ids: Vec<&str> = events
        .iter()
        .map(|e| e["session_id"].as_str().unwrap())
        .collect();
    // Single transform of "sess!1" — the shared cross-implementation
    // vector anchored in events.rs / opencode-plugin.test.ts.
    for id in &ids {
        assert_eq!(
            *id, "sess1-f1437b8fb22261cc21b7a104ca00e1b1",
            "double-normalized id leaked: {ids:?}"
        );
    }
}

// --- v1.0.0 spec §3 session-context dynamic recommendation (#353) ---

/// Write a minimal SKILL.md fixture under `roots/<name>`. Kept out of
/// fixtures/skills so eval datasets and skill-count assertions are
/// unaffected.
fn write_test_skill(roots: &std::path::Path, name: &str, description: &str, requires: &str) {
    let dir = roots.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let requires_block = if requires.is_empty() {
        String::new()
    } else {
        format!("metadata:\n  requires-skills: {requires}\n")
    };
    std::fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: {description}\n{requires_block}---\n# {name}\n\nFixture body.\n"
        ),
    )
    .unwrap();
}

/// Two-dep fixture corpus for the session-context tests:
/// parent-skill requires aaa-dep and zzz-dep (declared order is
/// name-sorted). zzz-dep's description carries "hexadecimal" so a
/// `.recommended` entry can observably reorder the injected deps.
fn session_ctx_env(dir: &tempfile::TempDir) -> Vec<(String, String)> {
    let roots = dir.path().join("roots");
    write_test_skill(
        &roots,
        "parent-skill",
        "Use when orchestrating multi-component delivery workflows.",
        "aaa-dep, zzz-dep",
    );
    write_test_skill(
        &roots,
        "aaa-dep",
        "Use when balancing loads across worker queues.",
        "",
    );
    write_test_skill(
        &roots,
        "zzz-dep",
        "Use for hexadecimal encoding and decoding tasks.",
        "",
    );
    vec![
        (
            "SKILL_GRAPH_EVENT_LOG".to_string(),
            dir.path().join("events.jsonl").to_string_lossy().into(),
        ),
        (
            "SKILL_GRAPH_HOOK_STATE".to_string(),
            dir.path().join("state").to_string_lossy().into(),
        ),
        (
            "SKILL_GRAPH_ROOTS".to_string(),
            roots.to_string_lossy().into(),
        ),
    ]
}

fn skill_load_ctx(out: &str) -> String {
    let v: Value = serde_json::from_str(out.trim()).expect("hook response json");
    v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn prompt_mode_records_recommended_names_per_session() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let state = dir.path().join("state");
    let payload = json!({"session_id":"s1","prompt":"use alpha-skill please"});
    let (out, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(!out.trim().is_empty());
    // State file name carries the <runtime>-<session> key (#225):
    // identical session ids in other runtimes never share it.
    let rec_file = state.join("claude-code-s1.recommended");
    let names = std::fs::read_to_string(&rec_file).expect("recommended file");
    let lines: Vec<&str> = names.lines().collect();
    assert!(!lines.is_empty());
    // names only: every line is a fixture skill name, no prompt text
    for line in &lines {
        assert!(line.ends_with("-skill"), "unexpected content: {line}");
    }
    assert!(!names.contains("please"));
    // other sessions are untouched
    assert!(!state.join("claude-code-s2.recommended").exists());
}

#[test]
fn skill_load_orders_deps_by_session_recommended_context() {
    let dir = tempfile::tempdir().unwrap();
    let envs = session_ctx_env(&dir);
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    // s1 already surfaced "hexadecimal" — zzz-dep's description
    // matches, so the session-aware ranking must order it before
    // alphabetically-first aaa-dep. s2 has no record: declared
    // (name-sorted) order is preserved.
    std::fs::write(state.join("claude-code-s1.recommended"), "hexadecimal\n").unwrap();
    let load = |sid: &str| {
        run_hook(
            &["hook", "claude-code", "skill-load"],
            &json!({
                "session_id": sid,
                "tool_name": "Skill",
                "tool_input": {"skill": "parent-skill"}
            }),
            &env_pairs(&envs),
        )
    };
    let (out1, rc1) = load("s1");
    assert_eq!(rc1, 0);
    let ctx1 = skill_load_ctx(&out1);
    assert!(
        ctx1.find("zzz-dep").unwrap() < ctx1.find("aaa-dep").unwrap(),
        "session context did not reorder deps: {ctx1}"
    );
    let (out2, rc2) = load("s2");
    assert_eq!(rc2, 0);
    let ctx2 = skill_load_ctx(&out2);
    assert!(
        ctx2.find("aaa-dep").unwrap() < ctx2.find("zzz-dep").unwrap(),
        "declared order changed without session context: {ctx2}"
    );
    // recommended[] records exactly the injected set, in injected order.
    let events = event_lines(&dir.path().join("events.jsonl"));
    let rec1 = events
        .iter()
        .find(|e| e["kind"] == "recommendation" && e["session_id"] == "s1")
        .expect("s1 recommendation event");
    let names: Vec<&str> = rec1["recommended"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["zzz-dep", "aaa-dep"]);
}

#[test]
fn nostate_records_no_session_recommendations() {
    let dir = tempfile::tempdir().unwrap();
    let mut envs = fixture_env(&dir);
    envs.push(("SKILL_GRAPH_HOOK_NOSTATE".to_string(), "1".to_string()));
    let payload = json!({"session_id":"s1","prompt":"use alpha-skill please"});
    let (_, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    assert!(
        !dir.path()
            .join("state")
            .join("claude-code-s1.recommended")
            .exists()
    );
    // An unattributable session (no session_id) disables state the
    // same way: the event still records, but nothing is retained.
    let payload = json!({"prompt":"use alpha-skill please"});
    let (_, rc) = run_hook(
        &["hook", "claude-code", "prompt"],
        &payload,
        &env_pairs(&envs),
    );
    assert_eq!(rc, 0);
    let state = dir.path().join("state");
    let leftovers: Vec<_> = std::fs::read_dir(&state)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".recommended"))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        leftovers.is_empty(),
        "unattributable session wrote {leftovers:?}"
    );
}

#[test]
fn session_recommended_state_is_bounded_and_trust_checked() {
    let dir = tempfile::tempdir().unwrap();
    let envs = session_ctx_env(&dir);
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let load = |sid: &str| {
        run_hook(
            &["hook", "claude-code", "skill-load"],
            &json!({
                "session_id": sid,
                "tool_name": "Skill",
                "tool_input": {"skill": "parent-skill"}
            }),
            &env_pairs(&envs),
        )
    };
    let dep_order = |out: &str| {
        let ctx = skill_load_ctx(out);
        (ctx.find("aaa-dep").unwrap(), ctx.find("zzz-dep").unwrap())
    };

    // Oversized file (>64 KiB) whose FIRST bytes are a valid context
    // name: the whole file must be rejected, not partially read —
    // declared order is preserved.
    let mut big = String::from("hexadecimal\n");
    big.push_str(&"x\n".repeat(40_000));
    std::fs::write(state.join("claude-code-big.recommended"), &big).unwrap();
    let (out, rc) = load("big");
    assert_eq!(rc, 0);
    let (a, z) = dep_order(&out);
    assert!(a < z, "oversized .recommended was not rejected: {out}");

    // Malformed lines are filtered; surviving valid names still apply.
    std::fs::write(
        state.join("claude-code-ok.recommended"),
        "hexadecimal\nNOT A NAME!!!\nhexadecimal\n",
    )
    .unwrap();
    let (out, rc) = load("ok");
    assert_eq!(rc, 0);
    let (a, z) = dep_order(&out);
    assert!(z < a, "valid names in .recommended ignored: {out}");

    // A directory at the state path reads as empty (non-regular).
    std::fs::create_dir(state.join("claude-code-dir.recommended")).unwrap();
    let (out, rc) = load("dir");
    assert_eq!(rc, 0);
    let (a, z) = dep_order(&out);
    assert!(a < z, "non-regular .recommended was trusted: {out}");

    // A planted symlink is never followed (fstatat NOFOLLOW +
    // regular-file check) — its target's context must not apply.
    #[cfg(unix)]
    {
        let target = dir.path().join("target.txt");
        std::fs::write(&target, "hexadecimal\n").unwrap();
        std::os::unix::fs::symlink(&target, state.join("claude-code-lnk.recommended")).unwrap();
        let (out, rc) = load("lnk");
        assert_eq!(rc, 0);
        let (a, z) = dep_order(&out);
        assert!(a < z, "symlinked .recommended was followed: {out}");
    }
}

/// #354: an existing marker entry that fails the trust contract
/// (planted symlink, foreign-owned, hardlinked) must NOT count as a
/// dedup hit — `try_claim_marker` previously returned `Some(false)`
/// for it, letting a squatter suppress recommendations permanently.
/// The marker is replaced with a symlink after a real claim so the
/// exact dedup name is reused without reimplementing the hash.
#[cfg(unix)]
#[test]
fn untrusted_marker_does_not_suppress_recommendation() {
    let dir = tempfile::tempdir().unwrap();
    let envs = fixture_env(&dir);
    let payload = json!({"session_id":"squat","prompt":"alpha task"});
    let args = &["hook", "claude-code", "prompt"];

    let (out1, _) = run_hook(args, &payload, &env_pairs(&envs));
    assert!(!out1.trim().is_empty(), "first submit must recommend");

    // Swap the freshly claimed dedup marker for a symlink squatter.
    let state = dir.path().join("state");
    let marker = std::fs::read_dir(&state)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            name.starts_with("claude-code-squat.") && !name.ends_with(".recommended")
        })
        .expect("dedup marker must exist in state dir");
    std::fs::remove_file(&marker).unwrap();
    std::os::unix::fs::symlink("/etc/hostname", &marker).unwrap();

    let (out2, _) = run_hook(args, &payload, &env_pairs(&envs));
    assert!(
        !out2.trim().is_empty(),
        "untrusted marker must not dedup-skip the recommendation"
    );
    // And it must be a real recommendation, not another skip event.
    let events = event_lines(&dir.path().join("events.jsonl"));
    let last = events
        .iter()
        .rev()
        .find(|event| event["kind"] == "recommendation")
        .unwrap();
    assert_eq!(last["kind"], "recommendation");
    assert_eq!(last["emitted"], true, "{last}");
}

mod security;
