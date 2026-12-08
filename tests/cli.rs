//! Integration tests for CLI argument surfaces — spawn the real binary.

use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bin() -> String {
    std::env::var("SKILL_GRAPH_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_skill-graph").to_string())
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/skills")
}

fn run_recommend(args: &[&str], stdin: Option<&str>) -> (String, String, i32) {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn skill-graph");
    if let Some(input) = stdin {
        // The child may exit before reading (arg validation errors);
        // a broken pipe here is not a test failure.
        let _ = child.stdin.as_mut().unwrap().write_all(input.as_bytes());
    }
    let out = child.wait_with_output().expect("wait");
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn recommend_query_stdin_reads_query_from_stdin() {
    let root = fixture_root();
    let (out, err, rc) = run_recommend(
        &[
            "recommend",
            "--query-stdin",
            "--root",
            root.to_str().unwrap(),
            "--format",
            "json",
        ],
        Some("alpha skill"),
    );
    assert_eq!(rc, 0, "{err}");
    let recs: Value = serde_json::from_str(out.trim()).expect("json output");
    assert!(
        recs["recommendations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| { r["skill"]["name"].as_str() == Some("alpha-skill") }),
        "{out}"
    );
}

#[test]
fn recommend_query_stdin_handles_leading_dash_prompt() {
    // A prompt starting with `-` would be parsed as a flag if passed as a
    // positional arg; stdin delivery must carry it verbatim.
    let root = fixture_root();
    let (out, err, rc) = run_recommend(
        &[
            "recommend",
            "--query-stdin",
            "--root",
            root.to_str().unwrap(),
            "--format",
            "json",
        ],
        Some("-fix the alpha skill bug"),
    );
    assert_eq!(rc, 0, "{err}");
    let recs: Value = serde_json::from_str(out.trim()).expect("json output");
    assert!(
        recs["recommendations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| { r["skill"]["name"].as_str() == Some("alpha-skill") }),
        "{out}"
    );
}

#[test]
fn recommend_rejects_missing_or_double_query() {
    let root = fixture_root();
    let root = root.to_str().unwrap();
    let (_, err, rc) = run_recommend(&["recommend", "--root", root], None);
    assert_ne!(rc, 0);
    assert!(err.contains("query"), "{err}");
    let (_, err, rc) = run_recommend(
        &["recommend", "q", "--query-stdin", "--root", root],
        Some("q"),
    );
    assert_ne!(rc, 0);
    assert!(err.contains("not both") || err.contains("either"), "{err}");
}

#[test]
fn references_cli_parses_already_read_markdown_with_explicit_pagination() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("guide.md");
    let refs = "[one](one.md) [two](https://example.test/two) [three](missing.md)";
    let mut cmd = Command::new(bin());
    cmd.args([
        "references",
        source.to_str().unwrap(),
        "--root",
        root.path().to_str().unwrap(),
        "--limit",
        "2",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(refs.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let page: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(page["total"], 3);
    assert_eq!(page["delivered"], 2);
    assert_eq!(page["remaining"], 1);
    assert!(page["next_cursor"].as_str().is_some());
}

#[test]
fn resolve_classifies_standard_markdown_destinations() {
    let root = fixture_root();
    let source = root.join("alpha-skill/SKILL.md");
    let out = Command::new(bin())
        .args([
            "resolve",
            "../beta-skill/SKILL.md",
            "--from",
            source.to_str().unwrap(),
            "--root",
            root.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let resolved: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(resolved["kind"], "reference");
    assert_eq!(resolved["reference"]["availability"], "available");
    assert_eq!(
        resolved["reference"]["original_locator"],
        "../beta-skill/SKILL.md"
    );

    let out = Command::new(bin())
        .args([
            "resolve",
            "https://example.test/guide#part",
            "--root",
            root.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let resolved: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(resolved["kind"], "reference");
    assert_eq!(resolved["reference"]["availability"], "external");
}

#[test]
fn observe_cli_migrates_historic_event_logs_to_the_current_schema() {
    let dir = tempfile::tempdir().unwrap();
    let events = dir.path().join("events.jsonl");
    std::fs::write(
        &events,
        concat!(
            r#"{"schema_version":1,"kind":"prompt_submit","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:00Z","observed_via":"hook","prompt_hash":"abc123"}"#,
            "\n",
            r#"{"schema_version":1,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:01Z","observed_via":"hook","skill_name":"alpha-skill","detection":"file_read","confidence":"high","tool":"Bash"}"#,
            "\n",
            r#"{"schema_version":2,"kind":"document_read","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:02Z","observed_via":"hook","document_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#,
            "\n",
            r#"{"schema_version":4,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:03Z","observed_via":"hook","skill_name":"future","detection":"file_read","confidence":"high"}"#,
            "\n",
        ),
    )
    .unwrap();
    let output = Command::new(bin())
        .args(["observe", events.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let observed: Value = serde_json::from_slice(&output.stdout).unwrap();
    let normalized = observed["events"].as_array().unwrap();
    // v1 and v2 events migrate to the current schema; a FUTURE
    // schema version is not guessed at and the line is skipped.
    assert_eq!(normalized.len(), 3, "{observed}");
    assert!(
        normalized
            .iter()
            .all(|event| event["schema_version"] == skill_graph::events::SCHEMA_VERSION)
    );
    assert_eq!(observed["lines_skipped"], 1);
    assert_eq!(normalized[1]["skill_name"], "alpha-skill");
}

#[test]
fn search_dependencies_and_related_commands_keep_their_json_shapes() {
    let root = fixture_root();
    let root_arg = root.to_string_lossy().into_owned();
    let search = Command::new(bin())
        .args([
            "search",
            "implement Rust CLI",
            "--root",
            &root_arg,
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        search.status.success(),
        "{}",
        String::from_utf8_lossy(&search.stderr)
    );
    let search_json: Value = serde_json::from_slice(&search.stdout).unwrap();
    assert!(
        search_json
            .as_array()
            .unwrap()
            .iter()
            .any(|rec| rec["skill"]["name"] == "alpha-skill")
    );

    let deps = Command::new(bin())
        .args([
            "deps",
            "alpha-skill",
            "--root",
            &root_arg,
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        deps.status.success(),
        "{}",
        String::from_utf8_lossy(&deps.stderr)
    );
    let deps_json: Value = serde_json::from_slice(&deps.stdout).unwrap();
    assert!(
        deps_json
            .as_array()
            .unwrap()
            .iter()
            .any(|dep| dep["name"] == "beta-skill")
    );

    let related = Command::new(bin())
        .args([
            "related",
            "alpha-skill",
            "--root",
            &root_arg,
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        related.status.success(),
        "{}",
        String::from_utf8_lossy(&related.stderr)
    );
    let related_json: Value = serde_json::from_slice(&related.stdout).unwrap();
    assert!(related_json["recommendations"].is_array());
    assert!(related_json["references"]["references"].is_array());
}

#[test]
fn resolve_prefers_the_canonical_path_over_the_lexical_one() {
    // A symlinked directory makes `alias/../alpha-skill/SKILL.md` name a
    // different file than its lexical normalization does: the
    // filesystem resolves the symlink before `..`, so the input points
    // at `other/alpha-skill/SKILL.md`. When both are registered, the
    // lexical candidate answers with a skill the input never named
    // (#158).
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for rel in ["alpha-skill", "other/alpha-skill"] {
        let skill_dir = root.join(rel);
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: alpha-skill\ndescription: A fixture skill for the resolve path test.\n---\n\n# Alpha Skill\n",
        )
        .unwrap();
    }
    std::fs::create_dir_all(root.join("other/sub")).unwrap();
    std::os::unix::fs::symlink(root.join("other/sub"), root.join("alias")).unwrap();

    let out = Command::new(bin())
        .current_dir(root)
        .args([
            "resolve",
            "alias/../alpha-skill/SKILL.md",
            "--root",
            root.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let resolved: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(resolved["kind"], "path");
    let path = resolved["skill"]["path"].as_str().unwrap();
    assert!(
        path.contains("other/alpha-skill/SKILL.md"),
        "the canonical path must win over the lexical one, got {path}"
    );
}
