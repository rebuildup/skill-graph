use serde_json::Value;
use skill_graph::cli::resolve_target;
use skill_graph::engine::discovery::{discover, output};
use skill_graph::engine::resolver::build;
use skill_graph::engine::search::recommend;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> String {
    std::env::var("SKILL_GRAPH_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_skill-graph").to_string())
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/skills")
}

fn write_skill_md(dir: &Path, name: &str, description: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {description}\n---\n\nbody\n"),
    )
    .unwrap();
}

fn assert_skill_summary(value: &Value) {
    for key in ["name", "description", "path", "root", "digest"] {
        assert!(
            value.get(key).and_then(Value::as_str).is_some(),
            "missing {key}"
        );
    }
    let availability = value
        .get("availability")
        .and_then(Value::as_str)
        .expect("availability");
    assert!(matches!(availability, "available" | "parse_error"));
    // #225 B07: spec conformance is a separate axis from parse errors.
    assert!(
        value
            .get("spec_violations")
            .and_then(Value::as_array)
            .is_some(),
        "missing spec_violations"
    );
}

#[test]
fn contract_schemas_are_valid_json() {
    for (name, src) in [
        (
            "skill-summary",
            include_str!("../contracts/v1/skill-summary.schema.json"),
        ),
        (
            "discovery-output",
            include_str!("../contracts/v1/discovery-output.schema.json"),
        ),
        (
            "recommendation",
            include_str!("../contracts/v1/recommendation.schema.json"),
        ),
        (
            "resolve-result",
            include_str!("../contracts/v1/resolve-result.schema.json"),
        ),
        (
            "skill-usage-event",
            include_str!("../contracts/v1/skill-usage-event.schema.json"),
        ),
        (
            "skill-usage-event-v2",
            include_str!("../contracts/v2/skill-usage-event.schema.json"),
        ),
        (
            "reference-page-v2",
            include_str!("../contracts/v3/reference-page.schema.json"),
        ),
        (
            "recommendation-output-v2",
            include_str!("../contracts/v3/recommendation-output.schema.json"),
        ),
        (
            "reference-target-resolution-v2",
            include_str!("../contracts/v2/reference-target-resolution.schema.json"),
        ),
        (
            "resolve-result-v2",
            include_str!("../contracts/v2/resolve-result.schema.json"),
        ),
    ] {
        let value: Value = serde_json::from_str(src).unwrap();
        assert!(
            value["$schema"]
                .as_str()
                .unwrap_or_default()
                .contains("json-schema.org"),
            "{name} schema missing $schema"
        );
    }
}

#[test]
fn discovery_output_matches_contract_shape() {
    let discovery = discover(&[fixture_root()]);
    let value = serde_json::to_value(output(&discovery)).unwrap();
    let skills = value["skills"].as_array().expect("skills array");
    assert_eq!(skills.len(), 9);
    assert!(value["errors"].as_array().unwrap().is_empty());
    for skill in skills {
        assert_skill_summary(skill);
    }
}

#[test]
fn recommendation_output_matches_contract_shape_and_no_output() {
    let graph = build(discover(&[fixture_root()]));
    let recs = recommend(&graph, "release notes changelog", "version announcement", 3);
    assert!(!recs.is_empty());
    let value = serde_json::to_value(&recs).unwrap();
    for item in value.as_array().expect("recommendation array") {
        assert_skill_summary(&item["skill"]);
        assert!(item["score"].is_number());
        assert!(
            item["reasons"]
                .as_array()
                .unwrap()
                .iter()
                .all(Value::is_string)
        );
        assert!(item["observation"].is_string());
    }

    let empty = recommend(&graph, "", "", 3);
    assert!(empty.is_empty());
    assert_eq!(serde_json::to_string(&empty).unwrap(), "[]");
    assert!(recommend(&graph, "quantum gardening", "", 3).is_empty());
}

#[test]
fn resolve_result_contract_covers_name_path_unresolved_and_ambiguity() {
    let graph = build(discover(&[fixture_root()]));
    let name = serde_json::to_value(resolve_target(&graph, "alpha-skill")).unwrap();
    assert_eq!(name["kind"], "name");
    assert_eq!(name["ambiguous"], false);
    assert_eq!(name["skills"].as_array().unwrap().len(), 1);
    assert_skill_summary(&name["skills"][0]);

    let unresolved = serde_json::to_value(resolve_target(&graph, "missing-skill")).unwrap();
    assert_eq!(unresolved["kind"], "unresolved");
    assert_eq!(unresolved["target"], "missing-skill");

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("skills");
    write_skill_md(&root.join("one"), "dup-skill", "first duplicate");
    write_skill_md(&root.join("two"), "dup-skill", "second duplicate");
    let ambiguous_graph = build(discover(&[root]));
    let ambiguous = serde_json::to_value(resolve_target(&ambiguous_graph, "dup-skill")).unwrap();
    assert_eq!(ambiguous["kind"], "name");
    assert_eq!(ambiguous["ambiguous"], true);
    assert_eq!(ambiguous["skills"].as_array().unwrap().len(), 2);
}

#[test]
fn resolve_by_unnormalized_absolute_path_matches() {
    let graph = build(discover(&[fixture_root()]));
    let skill_path = graph.skills[0].path.clone();
    // Detour through `<dir>/../<dir>` which normalizes back to the same
    // file; by_path lookup must still hit.
    let dir = skill_path.parent().unwrap();
    let detoured = dir
        .parent()
        .unwrap()
        .join(dir.file_name().unwrap())
        .join("..")
        .join(dir.file_name().unwrap())
        .join(skill_path.file_name().unwrap());
    let result = serde_json::to_value(resolve_target(&graph, detoured.to_str().unwrap())).unwrap();
    assert_eq!(result["kind"], "path", "{result}");
    assert_eq!(result["skill"]["name"], graph.skills[0].name);
}

#[test]
fn resolve_completes_directory_and_file_uri_targets() {
    // Regression for #171 (audit D-06): a directory path resolves to its
    // SKILL.md, and a local file:// URI maps to the same path-bounded
    // lookup.
    let graph = build(discover(&[fixture_root()]));
    let dir = graph.skills[0].path.parent().unwrap().to_path_buf();
    let by_dir = serde_json::to_value(resolve_target(&graph, dir.to_str().unwrap())).unwrap();
    assert_eq!(by_dir["kind"], "path", "{by_dir}");
    assert_eq!(by_dir["skill"]["name"], graph.skills[0].name);

    let file_uri = format!("file://{}", graph.skills[0].path.display());
    let by_uri = serde_json::to_value(resolve_target(&graph, &file_uri)).unwrap();
    assert_eq!(by_uri["kind"], "path", "{by_uri}");
    assert_eq!(by_uri["skill"]["name"], graph.skills[0].name);

    // Remote authorities are not local files and stay unresolved.
    let remote = serde_json::to_value(resolve_target(&graph, "file://example.com/x")).unwrap();
    assert_eq!(remote["kind"], "unresolved");
}

// --- JSON Schema validation against contracts/v1/*.schema.json ---
// The skill-* schemas reference skill-summary.schema.json by relative
// $ref; the registry resolves it to the published $id base.

const SKILL_SUMMARY_URI: &str = "https://skill-graph.local/contracts/v1/skill-summary.schema.json";
const REFERENCE_PAGE_URI: &str =
    "https://skill-graph.local/contracts/v3/reference-page.schema.json";
const REFERENCE_TARGET_URI: &str =
    "https://skill-graph.local/contracts/v2/reference-target-resolution.schema.json";

fn validator_for(schema_src: &str, label: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(schema_src).unwrap();
    let summary: Value =
        serde_json::from_str(include_str!("../contracts/v1/skill-summary.schema.json")).unwrap();
    let references: Value =
        serde_json::from_str(include_str!("../contracts/v3/reference-page.schema.json")).unwrap();
    let reference_target: Value = serde_json::from_str(include_str!(
        "../contracts/v2/reference-target-resolution.schema.json"
    ))
    .unwrap();
    let registry = jsonschema::Registry::new()
        .add(SKILL_SUMMARY_URI, summary)
        .expect("registry add")
        .add(REFERENCE_PAGE_URI, references)
        .expect("registry add")
        .add(REFERENCE_TARGET_URI, reference_target)
        .expect("registry add")
        .prepare()
        .expect("registry prepare");
    jsonschema::options()
        .with_registry(&registry)
        .build(&schema)
        .unwrap_or_else(|e| panic!("{label}: schema compile failed: {e}"))
}

fn assert_schema_valid(schema_src: &str, instance: &Value, label: &str) {
    let validator = validator_for(schema_src, label);
    if let Err(errors) = validator.validate(instance) {
        panic!("{label}: instance violates schema: {errors}");
    }
}

fn assert_schema_invalid(schema_src: &str, instance: &Value, label: &str) {
    let validator = validator_for(schema_src, label);
    assert!(
        validator.validate(instance).is_err(),
        "{label}: invalid instance unexpectedly passed schema"
    );
}

#[test]
fn contract_outputs_validate_against_schemas() {
    let discovery = serde_json::to_value(output(&discover(&[fixture_root()]))).unwrap();
    assert_schema_valid(
        include_str!("../contracts/v1/discovery-output.schema.json"),
        &discovery,
        "discovery-output",
    );

    let graph = build(discover(&[fixture_root()]));
    let recs = serde_json::to_value(recommend(&graph, "release notes changelog", "", 3)).unwrap();
    assert_schema_valid(
        include_str!("../contracts/v1/recommendation.schema.json"),
        &recs,
        "recommendation",
    );

    let recs = recommend(&graph, "alpha skill", "", 3);
    let names: Vec<String> = recs.iter().map(|rec| rec.skill.name.clone()).collect();
    let references =
        skill_graph::engine::search::reference_page_for_skill_names(&graph, &names, None, 128)
            .unwrap();
    let output = serde_json::to_value(skill_graph::engine::model::RecommendationOutput {
        recommendations: recs,
        references,
    })
    .unwrap();
    assert_schema_valid(
        include_str!("../contracts/v3/recommendation-output.schema.json"),
        &output,
        "recommendation-output-v2",
    );

    let resolved = serde_json::to_value(resolve_target(&graph, "alpha-skill")).unwrap();
    assert_schema_valid(
        include_str!("../contracts/v1/resolve-result.schema.json"),
        &resolved,
        "resolve-result",
    );

    let source = fixture_root().join("alpha-skill/SKILL.md");
    let resolved = serde_json::to_value(skill_graph::cli::resolve_reference_or_skill(
        &graph,
        "../beta-skill/SKILL.md",
        Some(&source),
    ))
    .unwrap();
    assert_eq!(resolved["kind"], "reference");
    assert_eq!(resolved["reference"]["availability"], "available");
    assert_schema_valid(
        include_str!("../contracts/v2/resolve-result.schema.json"),
        &resolved,
        "resolve-result-v2",
    );
}

#[test]
fn selected_binary_cli_json_matches_published_schemas() {
    let root = fixture_root();
    let run_json = |args: &[String]| {
        let output = Command::new(bin()).args(args).output().expect("run CLI");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).expect("CLI JSON")
    };

    let discover = run_json(&[
        "discover".into(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--format".into(),
        "json".into(),
    ]);
    assert_schema_valid(
        include_str!("../contracts/v1/discovery-output.schema.json"),
        &discover,
        "frozen CLI discover",
    );

    let recommend = run_json(&[
        "recommend".into(),
        "alpha skill task".into(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--format".into(),
        "json".into(),
    ]);
    assert_schema_valid(
        include_str!("../contracts/v3/recommendation-output.schema.json"),
        &recommend,
        "frozen CLI recommend",
    );

    let references = run_json(&[
        "references".into(),
        "--skill".into(),
        "alpha-skill".into(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--limit".into(),
        "1".into(),
        "--format".into(),
        "json".into(),
    ]);
    assert_schema_valid(
        include_str!("../contracts/v3/reference-page.schema.json"),
        &references,
        "frozen CLI references",
    );

    let source = root.join("alpha-skill/SKILL.md");
    let resolved = run_json(&[
        "resolve".into(),
        "../beta-skill/SKILL.md".into(),
        "--from".into(),
        source.to_string_lossy().into_owned(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--format".into(),
        "json".into(),
    ]);
    assert_schema_valid(
        include_str!("../contracts/v2/resolve-result.schema.json"),
        &resolved,
        "frozen CLI resolve",
    );
}

#[test]
fn real_unmodified_standard_skill_links_are_exact_and_paginate_across_cli() {
    // `design-discipline` is vendored byte-for-byte from the upstream
    // skill locked in skills-lock.json (the resolver unit test verifies
    // its upstream tree hash). Its seven authored Markdown links need no
    // skill-specific metadata and include both local documents and URLs.
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = repo.join(".agents/skills");
    let graph = build(discover(std::slice::from_ref(&root)));
    let skill = graph
        .skills
        .iter()
        .find(|skill| skill.name == "design-discipline")
        .expect("locked standard skill");
    assert!(
        skill.metadata.is_empty(),
        "fixture must not rely on metadata"
    );
    assert!(skill.parse_error.is_none());
    let source = skill.path.to_string_lossy().into_owned();
    let expected: BTreeSet<String> = [
        "./references/ui-craft-review.md",
        "https://github.com/rebuildup/design-skills/blob/main/docs/research/visual-design-capability.md",
        "https://www.designcouncil.org.uk/resources/the-double-diamond/",
        "https://doi.org/10.1145/1879831.1879836",
        "https://doi.org/10.1016/0142-694X%2891%2990003-F",
        "https://www.nngroup.com/articles/aesthetic-usability-effect/",
        "https://github.com/heydamir/unslop",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();

    let mut cursor = None;
    let mut api_locators = BTreeSet::new();
    let mut page_count = 0;
    loop {
        let page = skill_graph::engine::search::reference_page_for_skill_names(
            &graph,
            &["design-discipline".into()],
            cursor.as_deref(),
            2,
        )
        .unwrap();
        assert_eq!(page.total, expected.len());
        assert!(page.delivered <= 2);
        assert_eq!(
            page.total,
            page.delivered + page.remaining + cursor.as_ref().map_or(0, |_| page_count * 2)
        );
        for reference in &page.references {
            assert_eq!(reference.source, source);
            assert_eq!(
                reference.source_kind,
                skill_graph::engine::model::ReferenceSourceKind::Skill
            );
            api_locators.insert(reference.original_locator.clone());
        }
        page_count += 1;
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert!(page_count > 1, "fixture must exercise continuation");
    assert_eq!(api_locators, expected);

    let mut cli_cursor: Option<String> = None;
    let mut cli_locators = BTreeSet::new();
    loop {
        let mut command = Command::new(bin());
        command.args([
            "recommend",
            "design-discipline",
            "--root",
            root.to_str().unwrap(),
            "--max",
            "3",
            "--reference-limit",
            "2",
            "--format",
            "json",
        ]);
        if let Some(cursor) = cli_cursor.as_deref() {
            command.args(["--reference-cursor", cursor]);
        }
        let output = command.output().expect("run CLI recommendation");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            result["recommendations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| { r["skill"]["name"] == "design-discipline" })
        );
        for reference in result["references"]["references"].as_array().unwrap() {
            if reference["source"] == source {
                cli_locators.insert(reference["original_locator"].as_str().unwrap().to_string());
            }
        }
        cli_cursor = result["references"]["next_cursor"]
            .as_str()
            .map(str::to_string);
        if cli_cursor.is_none() {
            break;
        }
    }
    assert_eq!(cli_locators, expected);
}

#[test]
fn skill_usage_events_validate_against_event_schema() {
    use skill_graph::events::{
        Confidence, Detection, ObservedVia, RecommendedSkill, Runtime, SkillUsageEvent, Trigger,
    };
    let schema = include_str!("../contracts/v3/skill-usage-event.schema.json");
    let events = [
        SkillUsageEvent::prompt_submit(
            Runtime::ClaudeCode,
            ObservedVia::Hook,
            &skill_graph::events::SessionId::normalize("s1"),
            "2026-01-01T00:00:00Z",
            "hello",
        ),
        SkillUsageEvent::recommendation(
            Runtime::Codex,
            ObservedVia::Plugin,
            &skill_graph::events::SessionId::normalize("s1"),
            "2026-01-01T00:00:01Z",
            None,
            Trigger::SkillLoad,
            vec![RecommendedSkill {
                name: "alpha-skill".into(),
                digest: Some("abc".into()),
            }],
            true,
            "recommended",
            Some(12),
        ),
        SkillUsageEvent::skill_load(
            Runtime::Opencode,
            ObservedVia::Transcript,
            &skill_graph::events::SessionId::normalize("s2"),
            "2026-01-01T00:00:02Z",
            Some("Read".into()),
            Some("beta-skill".into()),
            Some("/x/SKILL.md".into()),
            Detection::FileRead,
            Confidence::High,
        ),
        SkillUsageEvent::document_read(
            Runtime::ClaudeCode,
            ObservedVia::Hook,
            &skill_graph::events::SessionId::normalize("s2"),
            "2026-01-01T00:00:03Z",
            std::path::Path::new("/tmp/guide.md"),
            Some(&"a".repeat(64)),
            Some("Read".into()),
        ),
        SkillUsageEvent::reference_recommendation(
            Runtime::Opencode,
            ObservedVia::Plugin,
            &skill_graph::events::SessionId::normalize("s2"),
            "2026-01-01T00:00:04Z",
            Trigger::DocumentRead,
            &skill_graph::engine::model::ReferencePage {
                references: Vec::new(),
                total: 0,
                delivered: 0,
                remaining: 0,
                next_cursor: None,
                sources: Vec::new(),
            },
        ),
    ];
    for e in &events {
        let v = serde_json::to_value(e).unwrap();
        assert_schema_valid(schema, &v, "skill-usage-event");
    }
}

/// Passthrough events are the path that consumes untrusted input —
/// every retained event must still serialize to a schema-valid
/// skill-usage-event instance after normalization.
#[test]
fn passthrough_events_validate_against_event_schema() {
    let dir = tempfile::TempDir::new().unwrap();
    let lines = [
        r#"{"schema_version":1,"kind":"prompt_submit","runtime":"claude-code","session_id":"s1","timestamp":"2026-01-01T00:00:00Z","observed_via":"hook","prompt_hash":"abc123"}"#,
        r#"{"schema_version":1,"kind":"recommendation","runtime":"codex","session_id":"s1","timestamp":"2026-01-01T00:00:01Z","observed_via":"plugin","trigger":"prompt_submit","recommended":[{"name":"alpha-skill","digest":"d1"},{"name":"beta-skill"}],"emitted":true,"reason":"recommended","recommend_ms":42}"#,
        r#"{"schema_version":1,"kind":"skill_load","runtime":"opencode","session_id":"s3","timestamp":"","observed_via":"db","skill_name":"gamma-skill","skill_path":"/x/SKILL.md","skill_digest":"dd","detection":"file_read","confidence":"high","tool":"Read"}"#,
        r#"{"schema_version":2,"kind":"document_read","runtime":"claude-code","session_id":"s1","timestamp":"2026-01-01T00:00:03Z","observed_via":"hook","document_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","document_digest":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}"#,
        r#"{"schema_version":2,"kind":"reference_recommendation","runtime":"opencode","session_id":"s1","timestamp":"2026-01-01T00:00:04Z","observed_via":"plugin","trigger":"document_read","references":{"total":0,"delivered":0,"remaining":0,"edges":[]},"emitted":true,"reason":"references_recommended"}"#,
        // Reserved-shape ids (transform outputs) pass through
        // UNCHANGED — observe must never re-run the transform (#225 r6).
        r#"{"schema_version":1,"kind":"prompt_submit","runtime":"claude-code","session_id":"sess1-f1437b8fb22261cc21b7a104ca00e1b1","timestamp":"2026-01-01T00:00:02Z","observed_via":"hook","prompt_hash":"yyy"}"#,
        // A session_id that is not normalized contract form fails
        // deserialization and the whole line is skipped — the stored
        // form is never re-normalized into a different session (#225 r6).
        r#"{"schema_version":1,"kind":"prompt_submit","runtime":"claude-code","session_id":"!!!invalid!!!","timestamp":"2026-01-01T00:00:03Z","observed_via":"hook","prompt_hash":"zzz"}"#,
    ];
    let path = dir.path().join("events.jsonl");
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let obs = skill_graph::observe::observe_path(dir.path()).unwrap();
    assert_eq!(obs.events.len(), 6, "events: {:?}", obs.events);
    assert_eq!(
        obs.lines_skipped, 1,
        "invalid session_id must skip the line"
    );
    // The reserved-shape id survived verbatim: a second transform would
    // have produced a different, longer id and split the session.
    assert!(
        obs.events
            .iter()
            .any(|e| e.session_id == "sess1-f1437b8fb22261cc21b7a104ca00e1b1"),
        "reserved-shape session_id must pass through unchanged: {:?}",
        obs.events
            .iter()
            .map(|e| e.session_id.as_str())
            .collect::<Vec<_>>()
    );
    let schema = include_str!("../contracts/v3/skill-usage-event.schema.json");
    for e in &obs.events {
        let v = serde_json::to_value(e).unwrap();
        assert_schema_valid(schema, &v, "passthrough-event");
    }
}

#[test]
fn contract_schemas_reject_invalid_instances() {
    use serde_json::json;
    let event_schema = include_str!("../contracts/v1/skill-usage-event.schema.json");

    // Missing a required field.
    assert_schema_invalid(
        event_schema,
        &json!({"schema_version": 1, "kind": "skill_load", "runtime": "codex"}),
        "event-missing-observed_via",
    );
    // Enum violation.
    assert_schema_invalid(
        event_schema,
        &json!({
            "schema_version": 1, "kind": "bogus", "runtime": "codex",
            "observed_via": "hook"
        }),
        "event-bad-kind",
    );
    // Conditional requirement: prompt_submit must carry prompt_hash.
    assert_schema_invalid(
        event_schema,
        &json!({
            "schema_version": 1, "kind": "prompt_submit", "runtime": "codex",
            "observed_via": "hook"
        }),
        "event-prompt-submit-without-hash",
    );
    // recommendation must carry recommended/emitted/reason/trigger.
    assert_schema_invalid(
        event_schema,
        &json!({
            "schema_version": 1, "kind": "recommendation", "runtime": "codex",
            "observed_via": "hook"
        }),
        "event-recommendation-missing-fields",
    );

    // recommendation item missing required members.
    assert_schema_invalid(
        include_str!("../contracts/v1/recommendation.schema.json"),
        &json!([{"skill": {"name": "x"}}]),
        "recommendation-missing-score",
    );

    // discovery output must be an object with skills+errors arrays.
    assert_schema_invalid(
        include_str!("../contracts/v1/discovery-output.schema.json"),
        &json!({"skills": "not-an-array", "errors": []}),
        "discovery-skills-not-array",
    );

    // resolve-result: name kind requires ambiguous+skills.
    assert_schema_invalid(
        include_str!("../contracts/v1/resolve-result.schema.json"),
        &json!({"kind": "name", "skills": []}),
        "resolve-name-missing-ambiguous",
    );
}

#[test]
fn plugin_manifest_version_matches_crate() {
    // plugins/skill-graph is bundled verbatim into the npm package; its
    // manifest version must track the product release (spec §distribution).
    let manifest: Value =
        serde_json::from_str(include_str!("../plugins/skill-graph/plugin.json")).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
}

/// The OpenCode plugin hand-constructs event objects in TypeScript and
/// appends them to the shared JSONL log, bypassing every Rust emit path.
/// Guard the contract: every top-level key written inside `emit({...})`
/// literals (and the `base()` helper) must be a declared schema property,
/// so a future edit cannot ship `additionalProperties: false` violations
/// that `observe` would silently drop.
#[test]
fn opencode_plugin_emit_shapes_stay_within_event_schema() {
    let src = include_str!("../src/assets/opencode-plugin.ts");
    let schema_src = include_str!("../contracts/v3/skill-usage-event.schema.json");
    let schema: Value = serde_json::from_str(schema_src).unwrap();
    let allowed: std::collections::HashSet<String> = schema["properties"]
        .as_object()
        .expect("event schema properties")
        .keys()
        .cloned()
        .collect();

    // Brace-match each `emit({...})` literal and the object returned by
    // base(); collect `ident:` keys at depth 1 of each.
    let mut opens: Vec<usize> = src
        .match_indices("emit({")
        .map(|(i, _)| i + "emit(".len())
        .collect();
    if let Some(f) = src.find("function base")
        && let Some(r) = src[f..].find("return {")
    {
        opens.push(f + r + "return ".len());
    }
    assert!(!opens.is_empty(), "no emit() literals found in plugin.ts");

    let bytes = src.as_bytes();
    let mut keys = std::collections::HashSet::new();
    for open in opens {
        // `open` is the byte offset of the object's `{`.
        let mut depth = 0i32;
        let mut j = open;
        let mut in_str = false;
        let mut str_ch = b'\0';
        while j < bytes.len() {
            let c = bytes[j];
            if in_str {
                if c == b'\\' {
                    j += 2;
                    continue;
                }
                if c == str_ch {
                    in_str = false;
                }
            } else if c == b'"' || c == b'\'' || c == b'`' {
                in_str = true;
                str_ch = c;
            } else if c == b'{' {
                depth += 1;
            } else if c == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            j += 1;
        }
        let body = &src[open + 1..j];
        // Top-level `ident:` keys (depth 1 inside this object).
        let bb = body.as_bytes();
        let mut d = 1i32;
        let mut k = 0usize;
        while k < bb.len() {
            let c = bb[k];
            if c == b'"' || c == b'\'' || c == b'`' {
                let q = c;
                k += 1;
                while k < bb.len() && bb[k] != q {
                    k += if bb[k] == b'\\' { 2 } else { 1 };
                }
            } else if c == b'{' || c == b'[' || c == b'(' {
                d += 1;
            } else if c == b'}' || c == b']' || c == b')' {
                d -= 1;
            } else if d == 1 && (c.is_ascii_alphabetic() || c == b'_') {
                // Byte offsets inside `body` may not be char boundaries;
                // accumulate the ident on bytes instead.
                let start = k;
                while k < bb.len() && (bb[k].is_ascii_alphanumeric() || bb[k] == b'_') {
                    k += 1;
                }
                let ident = std::str::from_utf8(&bb[start..k]).unwrap();
                if body[k..].trim_start().starts_with(':') {
                    keys.insert(ident.to_string());
                }
                continue;
            }
            k += 1;
        }
    }

    for key in &keys {
        assert!(
            allowed.contains(key),
            "plugin emits key `{key}` not declared in skill-usage-event schema"
        );
    }
    // base() uses a `kind` shorthand (no colon); the fixed base fields
    // must all be present.
    assert!(src.contains("kind,"), "base() must set kind");
    for f in ["schema_version", "runtime", "observed_via", "timestamp"] {
        assert!(keys.contains(f), "base() field `{f}` not found");
    }
}
