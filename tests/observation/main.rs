mod link_effect;

use skill_graph::events::{EventKind, SCHEMA_VERSION};
use skill_graph::observe::observe_path;
use std::fs;
use tempfile::TempDir;

fn write_transcript(dir: &TempDir, name: &str, lines: &[&str]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

#[test]
fn counts_skill_tool_use_per_session() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "a.jsonl",
        &[
            r#"{"type":"assistant","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"ns:alpha-skill"}}]}}"#,
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:01:00Z","message":{"content":"hi"}}"#,
            r#"{"type":"assistant","sessionId":"s2","timestamp":"2026-01-01T00:02:00Z","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"beta-skill"}},{"type":"tool_use","name":"Bash","input":{"command":"ls"}}]}}"#,
            "not json",
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.files_scanned, 1);
    assert_eq!(obs.sessions, 2);
    assert_eq!(obs.lines_skipped, 1);
    assert_eq!(obs.skill_loads.get("alpha-skill"), Some(&1));
    assert_eq!(obs.skill_loads.get("beta-skill"), Some(&1));
    assert_eq!(obs.loads.len(), 2);
    let skill_event = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::SkillLoad && e.skill_name.as_deref() == Some("alpha-skill"))
        .expect("skill_load event");
    assert_eq!(
        skill_event
            .detection
            .map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("native_invocation"))
    );
}

#[test]
fn empty_and_unrelated_transcripts_produce_zero_loads() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "b.jsonl",
        &[
            r#"{"type":"assistant","sessionId":"s1","message":{"content":[{"type":"tool_use","name":"Read","input":{"path":"x"}}]}}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert!(obs.skill_loads.is_empty());
    assert_eq!(obs.sessions, 1);
}

#[test]
fn claude_file_read_is_file_read_with_tool_result() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "c.jsonl",
        &[
            r#"{"type":"assistant","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"path":"/repo/.agents/skills/alpha-skill/SKILL.md"}}]}}"#,
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"---\nname: alpha-skill\ndescription: x\n---\nbody"}]}}"#,
            r#"{"type":"assistant","sessionId":"s1","timestamp":"2026-01-01T00:00:02Z","message":{"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"grep foo .agents/skills/beta/SKILL.md"}}]}}"#,
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":"no match"}]}}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    let loads: Vec<_> = obs
        .events
        .iter()
        .filter(|e| e.kind == EventKind::SkillLoad)
        .collect();
    assert_eq!(loads.len(), 2);
    let read = loads
        .iter()
        .find(|e| e.skill_name.as_deref() == Some("alpha-skill"))
        .unwrap();
    assert_eq!(
        read.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("file_read"))
    );
    assert_eq!(
        read.confidence.map(|c| serde_json::to_value(c).unwrap()),
        Some(serde_json::json!("high"))
    );
    let mention = loads
        .iter()
        .find(|e| e.skill_name.as_deref() == Some("beta"))
        .unwrap();
    assert_eq!(
        mention.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("mention"))
    );
    // mention does not count as a load
    assert_eq!(obs.skill_loads.get("beta"), None);
    assert_eq!(obs.skill_loads.get("alpha-skill"), Some(&1));
}

/// One tool output covering several SKILL.md reads: the single
/// frontmatter block belongs to the first file emitted, so only the
/// first Read access may claim it — later reads fall back to
/// path-derived classification instead of inheriting the wrong name.
#[test]
fn claude_multi_file_output_attributes_frontmatter_to_first_read() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "multi.jsonl",
        &[
            r#"{"type":"assistant","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cat .agents/skills/alpha/SKILL.md .agents/skills/beta/SKILL.md"}}]}}"#,
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"---\nname: alpha-real\n---\nalpha body\n---\nname: beta-real\n---\nbeta body"}]}}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    let loads: Vec<_> = obs
        .events
        .iter()
        .filter(|e| e.kind == EventKind::SkillLoad)
        .collect();
    assert_eq!(loads.len(), 2, "events: {:?}", obs.events);
    let first = loads
        .iter()
        .find(|e| e.skill_name.as_deref() == Some("alpha-real"))
        .expect("first read keeps frontmatter name");
    assert_eq!(
        first.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("file_read"))
    );
    // The second file must NOT inherit alpha-real: it falls back to its
    // directory name at path_reference confidence.
    let second = loads
        .iter()
        .find(|e| e.skill_path.as_deref() == Some(".agents/skills/beta/SKILL.md"))
        .expect("second read present");
    assert_eq!(second.skill_name.as_deref(), Some("beta"));
    assert_eq!(
        second.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("path_reference"))
    );
}

#[test]
fn codex_rollout_normalizes_exec_loads_and_injection() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "rollout-x.jsonl",
        &[
            r#"{"timestamp":"2026-11-26T01:12:30Z","type":"session_meta","payload":{"session_id":"sess-1","id":"sess-1","cwd":"/tmp/p"}}"#,
            r#"{"timestamp":"2026-11-26T01:12:31Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Read the file .agents/skills/alpha-skill/SKILL.md"}]}}"#,
            r#"{"timestamp":"2026-11-26T01:12:32Z","type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"call_1","input":"text(await tools.exec_command({cmd:\"cat .agents/skills/alpha-skill/SKILL.md\"}))\n"}}"#,
            r#"{"timestamp":"2026-11-26T01:12:33Z","type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"call_1","output":[{"type":"input_text","text":"Script completed\nOutput:\n"},{"type":"input_text","text":"{\"chunk_id\":\"0e47b4\",\"exit_code\":0,\"output\":\"---\\nname: alpha-skill\\ndescription: d\\n---\\nbody\\n\"}"}]}}"#,
            r#"{"timestamp":"2026-11-26T01:12:34Z","type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"skill-graph: skills relevant to this task — beta-skill. Read the matching SKILL.md before relying on it."}]}}"#,
            r#"{"timestamp":"2026-11-26T01:12:35Z","type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"call_2","input":"text(await tools.exec_command({cmd:\"wc -l .agents/skills/gamma/SKILL.md\"}))\n"}}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert!(obs.errors.is_empty(), "errors: {:?}", obs.errors);

    let prompt = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::PromptSubmit)
        .expect("prompt_submit");
    assert_eq!(prompt.runtime.as_str(), "codex");
    assert!(prompt.prompt_hash.is_some());

    let load = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::SkillLoad && e.skill_name.as_deref() == Some("alpha-skill"))
        .expect("skill_load");
    assert_eq!(
        load.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("file_read"))
    );
    assert_eq!(
        load.observed_via,
        skill_graph::events::ObservedVia::Transcript
    );

    let mention = obs
        .events
        .iter()
        .find(|e| {
            e.kind == EventKind::SkillLoad
                && e.skill_name.as_deref() == Some("gamma")
                && e.detection.map(|d| serde_json::to_value(d).unwrap())
                    == Some(serde_json::json!("mention"))
        })
        .expect("mention-level event");
    assert_eq!(
        mention.confidence.map(|c| serde_json::to_value(c).unwrap()),
        Some(serde_json::json!("low"))
    );

    let rec = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::Recommendation)
        .expect("recommendation from injected context");
    assert_eq!(rec.recommended[0].name, "beta-skill");
    assert_eq!(
        rec.trigger.map(|t| serde_json::to_value(t).unwrap()),
        Some(serde_json::json!("prompt_submit"))
    );
    // mention does not count as a load
    assert_eq!(obs.runtimes.get("codex"), Some(&1));
    assert_eq!(obs.skill_loads.get("gamma"), None);
}

#[test]
fn contract_event_log_passes_through() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "events.jsonl",
        &[
            r#"{"schema_version":1,"kind":"prompt_submit","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:00Z","observed_via":"hook","prompt_hash":"abc123"}"#,
            r#"{"schema_version":1,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:01Z","observed_via":"hook","skill_name":"alpha-skill","detection":"file_read","confidence":"high","tool":"Bash"}"#,
            r#"{"schema_version":2,"kind":"skill_load","runtime":"codex","session_id":"s1","observed_via":"hook","skill_name":"x","detection":"file_read","confidence":"high"}"#,
            r#"{"schema_version":2,"kind":"document_read","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:02Z","observed_via":"hook","document_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#,
            r#"{"schema_version":4,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:03Z","observed_via":"hook","skill_name":"future","detection":"file_read","confidence":"high"}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    // v1 and v2 events are accepted and normalized to the current
    // schema; a FUTURE schema version is not guessed at, so its line
    // is skipped rather than migrated.
    assert_eq!(obs.events.len(), 4);
    assert!(
        obs.events
            .iter()
            .all(|event| event.schema_version == SCHEMA_VERSION),
        "accepted historic events must be emitted as normalized current-schema events"
    );
    assert_eq!(obs.lines_skipped, 1);
    assert_eq!(obs.skill_loads.get("alpha-skill"), Some(&1));
    assert_eq!(obs.skill_loads.get("x"), Some(&1));
    assert_eq!(obs.runtimes.get("codex"), Some(&2));
}

#[test]
fn opencode_db_normalizes_messages() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("opencode.db");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute(
        "CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_message VALUES ('m1','ses_1','user',1,1793321018917,1793321018917,?)",
        [
            serde_json::json!({"time":{"created":1793321018917i64},"text":"please review this"})
                .to_string(),
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_message VALUES ('m2','ses_1','assistant',2,1793321019000,1793321019000,?)",
        [serde_json::json!({"time":{"created":1793321019000i64},"content":[
            {"type":"tool","name":"read","state":{"status":"completed","input":{"path":"/repo/.opencode/skill/probe/SKILL.md"},"content":[{"type":"text","text":"---\nname: probe-skill\n---\nbody"}]}}
        ]}).to_string()],
    )
    .unwrap();
    drop(conn);

    let obs = observe_path(dir.path()).unwrap();
    assert!(obs.errors.is_empty(), "errors: {:?}", obs.errors);
    let prompt = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::PromptSubmit)
        .expect("prompt_submit");
    assert_eq!(prompt.runtime.as_str(), "opencode");
    let load = obs
        .events
        .iter()
        .find(|e| e.kind == EventKind::SkillLoad)
        .expect("skill_load");
    assert_eq!(load.skill_name.as_deref(), Some("probe-skill"));
    assert_eq!(
        load.detection.map(|d| serde_json::to_value(d).unwrap()),
        Some(serde_json::json!("file_read"))
    );
    assert_eq!(obs.runtimes.get("opencode"), Some(&1));
}

fn rec_event(
    session: &str,
    ts: &str,
    names: &[&str],
    emitted: bool,
) -> skill_graph::events::SkillUsageEvent {
    use skill_graph::events::{ObservedVia, RecommendedSkill, Runtime, Trigger};
    let sid = skill_graph::events::SessionId::normalize(session);
    skill_graph::events::SkillUsageEvent::recommendation(
        Runtime::ClaudeCode,
        ObservedVia::Hook,
        &sid,
        ts,
        None,
        Trigger::PromptSubmit,
        names
            .iter()
            .map(|n| RecommendedSkill {
                name: n.to_string(),
                digest: None,
            })
            .collect(),
        emitted,
        "test",
        None,
    )
}

fn load_event(session: &str, ts: &str, name: &str) -> skill_graph::events::SkillUsageEvent {
    use skill_graph::events::{Confidence, Detection, ObservedVia, Runtime};
    let sid = skill_graph::events::SessionId::normalize(session);
    skill_graph::events::SkillUsageEvent::skill_load(
        Runtime::ClaudeCode,
        ObservedVia::Hook,
        &sid,
        ts,
        None,
        Some(name.to_string()),
        None,
        Detection::FileRead,
        Confidence::High,
    )
}

#[test]
fn summary_computes_funnel_metrics() {
    use skill_graph::events::Runtime;
    use skill_graph::observe::{Observation, summary};

    // s1: emitted rec recommends alpha+beta; alpha loads 60s later
    //     (converted), beta never loads; gamma loads unprompted
    //     (unnecessary). s2: non-emitted rec; delta-skill loads.
    let obs = Observation {
        events: vec![
            rec_event("s1", "2026-01-01T00:00:00Z", &["alpha", "beta"], true),
            rec_event("s1", "2026-01-01T00:10:00Z", &["beta"], false),
            rec_event("s2", "2026-01-01T00:00:00Z", &["delta"], true),
            load_event("s1", "2026-01-01T00:01:00Z", "alpha"),
            load_event("s1", "2026-01-01T00:02:00Z", "gamma"),
            load_event("s2", "2026-01-01T00:00:30Z", "delta"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["recommendations"], 3);
    assert_eq!(v["emitted_recommendations"], 2);
    assert_eq!(v["delivery_rate_pct"], 66.7);
    assert_eq!(v["load_grade_loads"], 3);
    assert_eq!(v["converted_recommendations"], 2);
    assert_eq!(v["conversion_rate_pct"], 100.0);
    // gamma was never recommended -> unnecessary; alpha/delta converted
    assert_eq!(v["unnecessary_loads"], 1);
    assert_eq!(v["unnecessary_load_rate_pct"], 33.3);
    assert_eq!(v["timeliness_ms"]["count"], 2);
    assert_eq!(v["timeliness_ms"]["p50"], 60000);
    assert_eq!(v["timeliness_ms"]["max"], 60000);
    assert_eq!(v["sessions"], 2);
    assert!(v["by_runtime"]["claude-code"].is_object());

    // events of other runtimes land in their own bucket only
    let mut e = load_event("s3", "2026-01-01T00:00:00Z", "alpha");
    e.runtime = Runtime::Codex;
    let obs2 = Observation {
        events: vec![e],
        ..Default::default()
    };
    let v2 = summary(&obs2);
    assert_eq!(v2["load_grade_loads"], 1);
    assert_eq!(v2["unnecessary_loads"], 1);
    assert_eq!(v2["by_runtime"]["codex"]["load_grade_loads"], 1);
    assert!(v2["by_runtime"].get("claude-code").is_none());
}

/// Session ids are only unique within a runtime: the same id under
/// claude-code and codex must not merge into one funnel session, and
/// events with an empty session id count toward top-level counters but
/// never join a session join (conversion/unnecessary).
#[test]
fn summary_isolates_sessions_across_runtimes() {
    use skill_graph::events::Runtime;
    use skill_graph::observe::{Observation, summary};

    // claude-code "s1": emitted rec for alpha, then alpha loads -> converted.
    // codex "s1": same ids but a load of beta with NO prior recommendation
    // in that session -> unnecessary, and must not convert claude's rec.
    let mut codex_load = load_event("s1", "2026-01-01T00:01:30Z", "beta");
    codex_load.runtime = Runtime::Codex;
    let obs = Observation {
        events: vec![
            rec_event("s1", "2026-01-01T00:00:00Z", &["alpha"], true),
            load_event("s1", "2026-01-01T00:01:00Z", "alpha"),
            codex_load,
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["sessions"], 2, "runtime:session pairs are distinct");
    assert_eq!(v["converted_recommendations"], 1);
    assert_eq!(v["unnecessary_loads"], 1);
    assert_eq!(
        v["by_session"]["claude-code:s1"]["converted_recommendations"],
        1
    );
    assert_eq!(v["by_session"]["codex:s1"]["unnecessary_loads"], 1);
    assert_eq!(v["by_session"]["codex:s1"]["converted_recommendations"], 0);

    // Empty session id: still counted at top level, absent from by_session.
    let mut no_sid = load_event("", "2026-01-01T00:02:00Z", "gamma");
    no_sid.session_id = skill_graph::events::SessionId::default();
    let obs2 = Observation {
        events: vec![no_sid],
        ..Default::default()
    };
    let v2 = summary(&obs2);
    assert_eq!(v2["load_grade_loads"], 1);
    assert_eq!(v2["sessions"], 0);
    assert_eq!(v2["unnecessary_loads"], 0, "no session -> no join");
    assert_eq!(v2["by_session"].as_object().unwrap().len(), 0);
}

#[cfg(unix)]
#[test]
fn observe_survives_symlink_cycle() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "a.jsonl",
        &[
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":"hi"}}"#,
        ],
    );
    // loop -> . creates a directory cycle; must not recurse forever
    std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap();
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.files_scanned, 1);
}

/// summary() must surface collection errors and by_session truncation
/// rather than returning partial aggregates indistinguishable from clean
/// ones.
#[test]
fn summary_reports_errors_and_session_cap() {
    use skill_graph::observe::{Observation, summary};

    let mut obs = Observation {
        errors: (0..105).map(|i| format!("err-{i}")).collect(),
        ..Default::default()
    };
    // 501 distinct sessions exceed MAX_SUMMARY_SESSIONS (500).
    for i in 0..501 {
        obs.events.push(load_event(
            &format!("sess-{i}"),
            "2026-01-01T00:00:00Z",
            "alpha",
        ));
    }
    let v = summary(&obs);
    assert_eq!(v["collection_errors"], 105);
    assert_eq!(v["errors"].as_array().unwrap().len(), 100);
    assert_eq!(v["errors_omitted"], 5);
    assert_eq!(v["by_session"].as_object().unwrap().len(), 500);
    assert_eq!(v["by_session_omitted"], 1);
}

/// Passthrough events are untrusted log input: session_id must already
/// be normalized contract form — a >128-char or non-charset id fails
/// deserialization and the line is counted in lines_skipped rather
/// than re-normalized into a different session (#225 r6). A
/// skill_load with an empty skill_name is likewise counted in
/// lines_skipped rather than vanishing silently.
#[test]
fn passthrough_normalizes_fields_and_counts_empty_name() {
    let dir = TempDir::new().unwrap();
    let overlong_sid = "a".repeat(200);
    let max_sid = "a".repeat(128);
    let event = format!(
        r#"{{"schema_version":1,"kind":"skill_load","runtime":"claude-code","session_id":"{overlong_sid}","timestamp":"2026-01-01T00:00:00Z","observed_via":"hook","skill_name":"alpha","detection":"file_read","confidence":"high"}}"#
    );
    let kept = format!(
        r#"{{"schema_version":1,"kind":"skill_load","runtime":"claude-code","session_id":"{max_sid}","timestamp":"2026-01-01T00:00:02Z","observed_via":"hook","skill_name":"alpha","detection":"file_read","confidence":"high"}}"#
    );
    write_transcript(
        &dir,
        "events.jsonl",
        &[
            event.as_str(),
            // empty skill_name: present but unattributable -> skipped
            r#"{"schema_version":1,"kind":"skill_load","runtime":"claude-code","session_id":"s1","timestamp":"2026-01-01T00:00:01Z","observed_via":"hook","skill_name":"","detection":"file_read","confidence":"high"}"#,
            kept.as_str(),
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.events.len(), 1);
    assert_eq!(obs.lines_skipped, 2);
    assert_eq!(obs.events[0].session_id.len(), 128);
    assert_eq!(obs.events[0].session_id.as_str(), max_sid);
    assert!(
        obs.events[0]
            .session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
    );
}

/// Recommendation events with an empty `recommended` list must pass
/// through (the hook emits `recommended: []` for dedup/no_recommendations
/// outcomes), while explicit JSON nulls for required fields are rejected
/// rather than re-serialized into schema-invalid output.
#[test]
fn passthrough_accepts_empty_recommended_rejects_null_required() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "events.jsonl",
        &[
            // valid: emitted=false with recommended: []
            r#"{"schema_version":1,"kind":"recommendation","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:00Z","observed_via":"hook","trigger":"prompt_submit","recommended":[],"emitted":false,"reason":"dedup_skip"}"#,
            // invalid: emitted is explicit null — must be skipped
            r#"{"schema_version":1,"kind":"recommendation","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:01Z","observed_via":"hook","trigger":"prompt_submit","recommended":[],"emitted":null,"reason":"x"}"#,
            // invalid: recommended item name empty
            r#"{"schema_version":1,"kind":"recommendation","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:02Z","observed_via":"hook","trigger":"prompt_submit","recommended":[{"name":""}],"emitted":true,"reason":"recommended"}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.events.len(), 1, "events: {:?}", obs.events);
    assert_eq!(obs.lines_skipped, 2);
    assert_eq!(
        obs.events[0].kind,
        skill_graph::events::EventKind::Recommendation
    );
    assert_eq!(obs.events[0].emitted, Some(false));
}

/// RFC 3339 boundary timestamps must parse: leap-year-aware February,
/// hour 23, leap second 60, fractional seconds, and bounded `±hh:mm`
/// offsets (colon required — `+0900` is not RFC 3339).
#[test]
fn summary_accepts_rfc3339_boundary_timestamps() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            // s1: leap day 2024-02-29 -> next day = 1s.
            rec_event("s1", "2024-02-29T23:59:59Z", &["alpha"], true),
            load_event("s1", "2024-03-01T00:00:00Z", "alpha"),
            // s2: same instants expressed with -05:00 / +05:00 offsets = 2s.
            rec_event("s2", "2024-02-29T18:59:59-05:00", &["beta"], true),
            load_event("s2", "2024-03-01T05:00:01+05:00", "beta"),
            // s3: leap second 23:59:60 == next midnight; +1s load = 1s.
            rec_event("s3", "2024-06-30T23:59:60Z", &["gamma"], true),
            load_event("s3", "2024-07-01T00:00:01Z", "gamma"),
            // s4: fractional seconds and a zero offset = 2s.
            rec_event("s4", "2026-01-01T09:00:00.250+09:00", &["delta"], true),
            load_event("s4", "2026-01-01T00:00:02+00:00", "delta"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    // deltas: 1000, 2000, 1000, 1750 (s4 keeps its .250 fraction) ->
    // sorted [1000,1000,1750,2000]; p50 index = round((4-1)*0.5) = 2.
    assert_eq!(v["timeliness_ms"]["count"], 4);
    assert_eq!(v["timeliness_ms"]["p50"], 1750);
    assert_eq!(v["timeliness_ms"]["max"], 2000);
    assert_eq!(v["converted_recommendations"], 4);
}

/// Out-of-range or non-calendar timestamps (Feb 30, Apr 31, month 13,
/// hour 25, minute/second overflow, non-leap Feb 29, bad offsets,
/// trailing garbage) are rejected by the strict RFC 3339 parser. The
/// events remain valid contract events — they still count toward
/// conversions via input-order fallback — but contribute no timeliness
/// delta, so `timeliness_ms` cannot be distorted by bogus timestamps.
#[test]
fn summary_rejects_invalid_rfc3339_timestamps() {
    use skill_graph::observe::{Observation, summary};

    let invalid_load_ts = [
        "2026-02-30T00:01:00Z",      // February has no 30th
        "2026-04-31T00:01:00Z",      // April has 30 days
        "2026-13-01T00:01:00Z",      // month 13
        "2026-01-01T25:00:00Z",      // hour 25
        "2026-01-01T00:60:00Z",      // minute 60
        "2026-01-01T00:00:61Z",      // second 61
        "2023-02-29T00:01:00Z",      // 2023 is not a leap year
        "2026-01-01T00:01:00+24:00", // offset hour 24
        "2026-01-01T00:01:00+05:60", // offset minute 60
        "2026-01-01T00:01:00Zjunk",  // trailing garbage after Z
        "2026-01-01T00:01:00.Z",     // decimal point with no digits
        "2026/01/01T00:01:00Z",      // wrong date separators
        "2026-01-01T00:01:00",       // missing offset — not RFC 3339
        "2026-01-01T00:01:00+0900",  // colon-less offset — not RFC 3339
    ];
    let mut events = Vec::new();
    for (i, ts) in invalid_load_ts.iter().enumerate() {
        let session = format!("bad-{i}");
        events.push(rec_event(
            &session,
            "2026-01-01T00:00:00Z",
            &["alpha"],
            true,
        ));
        events.push(load_event(&session, ts, "alpha"));
    }
    // Both endpoints invalid: still ordered by input position.
    events.push(rec_event(
        "bad-both",
        "2026-02-30T00:00:00Z",
        &["beta"],
        true,
    ));
    events.push(load_event("bad-both", "2026-04-31T00:01:00Z", "beta"));

    let obs = Observation {
        events,
        ..Default::default()
    };
    let v = summary(&obs);
    // Every pair still converts via input-order fallback...
    assert_eq!(
        v["converted_recommendations"],
        invalid_load_ts.len() + 1,
        "invalid timestamps fall back to position ordering"
    );
    // ...but none contributes a timeliness delta.
    assert_eq!(v["timeliness_ms"]["count"], 0);
    assert_eq!(v["timeliness_ms"]["p50"], serde_json::Value::Null);
    assert_eq!(v["timeliness_ms"]["max"], serde_json::Value::Null);
}

/// Unattributable loads (empty session id) still count toward
/// `load_grade_loads` and `loads_per_session`, but both sides of
/// `unnecessary_load_rate_pct` are session-scoped: they are excluded
/// from numerator AND denominator rather than deflating the rate.
#[test]
fn summary_scopes_unnecessary_rate_to_session_loads() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            rec_event("s1", "2026-01-01T00:00:00Z", &["alpha"], true),
            load_event("s1", "2026-01-01T00:01:00Z", "alpha"),
            // Unattributable: no session id -> outside every funnel.
            load_event("", "2026-01-01T00:02:00Z", "ghost"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["load_grade_loads"], 2);
    assert_eq!(v["session_attributed_loads"], 1);
    assert_eq!(v["unnecessary_loads"], 0);
    assert_eq!(v["unnecessary_load_rate_pct"], 0.0);
    // loads_per_session shares the session-attributed population:
    // numerator is session_attributed_loads (1), denominator is the
    // session count (1) — the anonymous load is in load_grade_loads
    // only (#225 E04).
    assert_eq!(v["loads_per_session"], 1.0);
}

/// RFC 3339 fractional seconds keep millisecond precision — a 500ms
/// rec→load delta must not quantize to zero or a full second.
#[test]
fn summary_timeliness_uses_millisecond_precision() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            rec_event("s", "2026-01-01T00:00:00.000Z", &["a"], true),
            load_event("s", "2026-01-01T00:00:00.500Z", "a"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["timeliness_ms"]["count"], 1);
    assert_eq!(v["timeliness_ms"]["p50"], 500);
    assert_eq!(v["timeliness_ms"]["max"], 500);
}

/// Mixed valid/invalid timestamps: the conversion fallback compares
/// input (encounter) order, not timestamp-sorted position — an
/// unparseable timestamp sorts to i64::MAX and would otherwise
/// fabricate "missing ts = latest" and invert real ordering.
#[test]
fn summary_mixed_timestamps_use_input_order() {
    use skill_graph::observe::{Observation, summary};

    // Load precedes the recommendation in log order but carries an
    // invalid timestamp: it must NOT convert — the old position
    // fallback sorted it last and credited a backwards conversion.
    let obs = Observation {
        events: vec![
            load_event("s", "not-a-time", "alpha"),
            rec_event("s", "2026-01-01T00:00:00Z", &["alpha"], true),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 0);

    // Recommendation precedes the load in log order; the rec's own
    // timestamp is invalid — input order still pairs them.
    let obs = Observation {
        events: vec![
            rec_event("s", "not-a-time", &["alpha"], true),
            load_event("s", "2026-01-01T00:00:01Z", "alpha"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 1);
    // No timeliness delta without two valid timestamps.
    assert_eq!(v["timeliness_ms"]["count"], 0);
}

/// Round-9: the conversion scan indexes loads by name — verify greedy
/// pairing still agrees with the naive O(recs × loads) scan on a
/// larger same-name session (each load converts at most one rec).
#[test]
fn summary_conversion_pairs_greedily_at_scale() {
    use skill_graph::observe::{Observation, summary};

    let mut events = Vec::new();
    for i in 0..500 {
        let sec = i;
        let ts = format!("2026-01-01T00:{:02}:{:02}Z", sec / 60, sec % 60);
        events.push(rec_event("big", &ts, &["a"], true));
        let load_ts = format!("2026-01-01T00:{:02}:{:02}.500Z", sec / 60, sec % 60);
        events.push(load_event("big", &load_ts, "a"));
    }
    let obs = Observation {
        events,
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 500);
    assert_eq!(v["unnecessary_loads"], 0);
    assert_eq!(v["load_grade_loads"], 500);
}

/// #144 round-11: passthrough `skill_load.skill_name` must satisfy the
/// same valid-skill-name charset as `recommended[].name` — a foreign
/// log line with an impossible name is skipped, not admitted into
/// funnel join keys.
#[test]
fn passthrough_skill_name_charset_is_validated() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "events.jsonl",
        &[
            r#"{"schema_version":1,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:01Z","observed_via":"hook","skill_name":"!!! not a name !!!","detection":"file_read","confidence":"high"}"#,
            r#"{"schema_version":1,"kind":"skill_load","runtime":"codex","session_id":"s1","timestamp":"2026-11-26T00:00:02Z","observed_via":"hook","skill_name":"alpha-skill","detection":"file_read","confidence":"high"}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.lines_skipped, 1);
    assert_eq!(obs.skill_loads.get("alpha-skill"), Some(&1));
    assert_eq!(obs.skill_loads.len(), 1);
}

/// Round-12: non-regular files must not become observables — a FIFO
/// named `*.jsonl` would block `read_to_string` forever.
#[cfg(unix)]
#[test]
fn fifo_is_not_an_observable() {
    let dir = TempDir::new().unwrap();
    let fifo = dir.path().join("evil.jsonl");
    let st = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(st.success());
    // Returns promptly; the FIFO is skipped rather than opened.
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.files_scanned, 0);
    assert!(obs.loads.is_empty());
}

/// Round-13: a single JSONL line above the per-record byte cap must be
/// skipped before serde_json::Value materialization (~16-30x
/// amplification would otherwise turn one line into gigabytes).
#[test]
fn oversized_jsonl_line_is_skipped() {
    let dir = TempDir::new().unwrap();
    let big = format!("{{\"pad\":\"{}\"}}", "x".repeat(5 * 1024 * 1024));
    let path = dir.path().join("big.jsonl");
    fs::write(&path, format!("{big}\n{{\"type\":\"user\"}}\n")).unwrap();
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.files_scanned, 1);
    assert_eq!(obs.lines_skipped, 1);
    assert!(obs.events.is_empty());
}

/// Round-13: an untimestamped recommendation sorts last but uses
/// encounter-order eligibility; a load that timestamp-kills discarded
/// for an earlier rec must still be convertible by it.
#[test]
fn funnel_mixed_timestamps_convert_via_encounter_order() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            // Untimestamped rec FIRST in encounter order.
            rec_event("s1", "", &["alpha"], true),
            // Timestamped rec recommending the same skill.
            rec_event("s1", "2026-01-01T00:00:00Z", &["alpha"], true),
            // Old-timestamped load LAST in encounter order: dead for the
            // 2026 rec by timestamp, positionally after the untimestamped one.
            load_event("s1", "2020-01-01T00:00:00Z", "alpha"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 1);
}

/// Round-14 M1: a symlinked .jsonl whose target also appears in the
/// scan must still be read — observables store the canonical path so
/// O_NOFOLLOW guards only the final component and read_dir order can
/// no longer decide whether the file is seen.
#[cfg(unix)]
#[test]
fn symlinked_jsonl_observable_is_scanned_once() {
    let dir = TempDir::new().unwrap();
    let real = write_transcript(
        &dir,
        "real.jsonl",
        &[
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":"hi"}}"#,
        ],
    );
    std::os::unix::fs::symlink(&real, dir.path().join("link.jsonl")).unwrap();
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.files_scanned, 1);
    assert_eq!(obs.sessions, 1);
    assert!(obs.errors.is_empty(), "{:?}", obs.errors);
}

/// Round-14 H1/H2: a rollout carrying a huge session_id plus many
/// exec calls must stay bounded — session/timestamp/call_id are
/// sanitized+interned at ingest instead of cloned per access.
#[test]
fn codex_rollout_with_oversized_session_id_stays_bounded() {
    let dir = TempDir::new().unwrap();
    let big_sid = "s".repeat(200 * 1024);
    let mut lines = vec![format!(
        r#"{{"type":"session_meta","timestamp":"2026-01-01T00:00:00Z","payload":{{"session_id":"{big_sid}"}}}}"#
    )];
    for i in 0..50 {
        lines.push(format!(
            r#"{{"type":"response_item","timestamp":"2026-01-01T00:00:{i:02}Z","payload":{{"type":"custom_tool_call","name":"exec","call_id":"c{i}","input":"cat /x/skills/alpha-skill/SKILL.md"}}}}"#
        ));
    }
    write_transcript(
        &dir,
        "rollout.jsonl",
        &lines.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
    );
    let obs = observe_path(dir.path()).unwrap();
    assert_eq!(obs.skill_loads.get("alpha-skill"), Some(&50));
    assert_eq!(obs.sessions, 1);
}

/// Round-14 CodeRabbit: format is judged on the INPUT path's extension.
/// A `link.db -> storage.sqlite` symlink must still be scanned as a
/// database even though the canonical target has no `.db` suffix.
#[cfg(unix)]
#[test]
fn db_symlink_to_different_extension_is_still_scanned_as_db() {
    let dir = TempDir::new().unwrap();
    let real = dir.path().join("storage.sqlite");
    let conn = rusqlite::Connection::open(&real).unwrap();
    conn.execute(
        "CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_message VALUES ('m1','ses_1','user',1,1793321018917,1793321018917,?)",
        [serde_json::json!({"time":{"created":1793321018917i64},"text":"hello"}).to_string()],
    )
    .unwrap();
    drop(conn);
    std::os::unix::fs::symlink(&real, dir.path().join("link.db")).unwrap();

    let obs = observe_path(dir.path()).unwrap();
    assert!(obs.errors.is_empty(), "errors: {:?}", obs.errors);
    assert!(obs.events.iter().any(|e| e.kind == EventKind::PromptSubmit));
}

/// Round-15: duplicate/missing tool_use_id must not let multiple uses
/// claim the same captured frontmatter (codex parity, #144 r15).
#[test]
fn claude_duplicate_tool_use_id_claims_frontmatter_once() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "c.jsonl",
        &[
            r#"{"type":"assistant","sessionId":"s1","timestamp":"2026-01-01T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"path":"/repo/.agents/skills/alpha/SKILL.md"}},{"type":"tool_use","id":"t1","name":"Read","input":{"path":"/repo/.agents/skills/beta/SKILL.md"}}]}}"#,
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-01-01T00:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"---\nname: real-skill\n---\nbody"}]}}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    let loads: Vec<_> = obs
        .events
        .iter()
        .filter(|e| e.kind == EventKind::SkillLoad)
        .collect();
    assert_eq!(loads.len(), 2, "events: {:?}", obs.events);
    let claimed = loads
        .iter()
        .filter(|e| e.skill_name.as_deref() == Some("real-skill"))
        .count();
    assert_eq!(claimed, 1, "frontmatter must be claimed exactly once");
    // The losing use falls back to its path-derived name.
    assert!(
        loads
            .iter()
            .any(|e| e.skill_name.as_deref() == Some("beta"))
    );
}

/// Round-17 M2: an untimestamped recommendation admits loads by
/// encounter order (`li > ri`), so the conversion winner must be
/// ranked by encounter order too. Timestamp-sorted position would let
/// an old-but-valid timestamp encountered LAST win over an
/// earlier-encountered untimestamped load, inflating `converted`.
#[test]
fn funnel_untimestamped_rec_ranks_loads_by_encounter_order() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            // Untimestamped rec recommending {alpha, beta}.
            rec_event("s1", "", &["alpha", "beta"], true),
            // Second untimestamped rec recommending beta only.
            rec_event("s1", "", &["beta"], true),
            // Untimestamped beta load, encountered before alpha's.
            load_event("s1", "", "beta"),
            // Old-timestamped alpha load encountered LAST: sorts FIRST
            // by timestamp but must lose the encounter-order ranking.
            load_event("s1", "2020-01-01T00:00:00Z", "alpha"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    // Encounter-order greedy: rec1 consumes beta (earliest eligible),
    // rec2 finds nothing -> converted = 1. Timestamp-position ranking
    // would consume alpha for rec1 and leave beta for rec2 -> 2.
    assert_eq!(v["converted_recommendations"], 1);
}

/// Round-17 M1: transcript-derived and contract-log passthrough events
/// share one (timestamp, feed-line) ordering, so a transcript event on
/// an earlier line is not displaced by a passthrough event recorded
/// later in the same file.
#[test]
fn mixed_passthrough_and_transcript_events_keep_feed_order() {
    let dir = TempDir::new().unwrap();
    write_transcript(
        &dir,
        "mixed.jsonl",
        &[
            // Transcript-derived load on line 0 (untimestamped).
            r#"{"type":"assistant","sessionId":"s1","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/x/skills/beta-skill/SKILL.md"}}]}}"#,
            // Passthrough contract load on line 1 (untimestamped).
            r#"{"schema_version":1,"kind":"skill_load","runtime":"claude-code","session_id":"s1","timestamp":"","observed_via":"hook","skill_name":"alpha-skill","detection":"file_read","confidence":"high"}"#,
        ],
    );
    let obs = observe_path(dir.path()).unwrap();
    let names: Vec<_> = obs
        .events
        .iter()
        .filter(|e| e.kind == EventKind::SkillLoad)
        .filter_map(|e| e.skill_name.clone())
        .collect();
    // Feed order: transcript load (line 0) must precede the
    // passthrough load (line 1); inline recording used to invert this.
    assert_eq!(
        names,
        vec!["beta-skill".to_string(), "alpha-skill".to_string()]
    );
}

/// Round-17 CR: an untimestamped recommendation must compare ALL
/// same-name candidates, not stop at the first eligible one — the
/// timestamp-ordered candidate list can place a later-encountered
/// load first, and consuming it would steal the conversion from a
/// later rec that could only use the earlier-encountered load.
#[test]
fn funnel_untimestamped_rec_compares_all_same_name_candidates() {
    use skill_graph::observe::{Observation, summary};

    let obs = Observation {
        events: vec![
            // R1 (untimestamped) -> alpha
            rec_event("s1", "", &["alpha"], true),
            // L1 (untimestamped) alpha, encountered before R2
            load_event("s1", "", "alpha"),
            // R2 (untimestamped) -> alpha
            rec_event("s1", "", &["alpha"], true),
            // L2 timestamped alpha, encountered LAST: sorts first in
            // the timestamp-ordered candidate list.
            load_event("s1", "2026-01-01T00:00:00Z", "alpha"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    // Encounter-order greedy: R1 takes L1 (earliest eligible), R2
    // takes L2 -> 2 conversions. First-eligible-in-list-order would
    // give R1 the timestamped L2 and leave R2 nothing -> 1.
    assert_eq!(v["converted_recommendations"], 2);
}

/// #225 E01: the session join is computed once and shared by the
/// overall, per-runtime, and per-session funnels — every level must
/// report the same conversion numbers.
#[test]
fn summary_levels_agree_on_session_join() {
    use skill_graph::events::Runtime;
    use skill_graph::observe::{Observation, summary};

    let mut events = Vec::new();
    for (i, session) in ["s1", "s2", "s3"].iter().enumerate() {
        for j in 0..4 {
            events.push(rec_event(
                session,
                &format!("2026-01-01T00:0{}:00Z", i),
                &["alpha"],
                true,
            ));
            events.push(load_event(
                session,
                &format!("2026-01-01T00:0{}:30Z", i),
                "alpha",
            ));
            let _ = j;
        }
    }
    // Add a codex-runtime session too so by_runtime has two entries.
    {
        use skill_graph::events::{Confidence, Detection, ObservedVia, RecommendedSkill, Trigger};
        let sid = skill_graph::events::SessionId::normalize("cx1");
        events.push(skill_graph::events::SkillUsageEvent::recommendation(
            Runtime::Codex,
            ObservedVia::Hook,
            &sid,
            "2026-01-01T01:00:00Z",
            None,
            Trigger::PromptSubmit,
            vec![RecommendedSkill {
                name: "beta".to_string(),
                digest: None,
            }],
            true,
            "test",
            None,
        ));
        events.push(skill_graph::events::SkillUsageEvent::skill_load(
            Runtime::Codex,
            ObservedVia::Hook,
            &sid,
            "2026-01-01T01:00:30Z",
            None,
            Some("beta".to_string()),
            None,
            Detection::FileRead,
            Confidence::High,
        ));
    }
    let obs = Observation {
        events,
        ..Default::default()
    };
    let v = summary(&obs);
    let total_converted = v["converted_recommendations"].as_u64().unwrap();
    assert_eq!(total_converted, 13, "12 claude + 1 codex conversions");
    // by_runtime must partition the same joins exactly.
    let rt_sum: u64 = v["by_runtime"]
        .as_object()
        .unwrap()
        .values()
        .map(|f| f["converted_recommendations"].as_u64().unwrap())
        .sum();
    assert_eq!(rt_sum, total_converted, "runtime funnels disagree");
    // by_session likewise (all sessions fit under the cap).
    let ss_sum: u64 = v["by_session"]
        .as_object()
        .unwrap()
        .values()
        .map(|f| f["converted_recommendations"].as_u64().unwrap())
        .sum();
    assert_eq!(ss_sum, total_converted, "session funnels disagree");
    assert_eq!(v["conversion_status"], "complete");
}

/// #225 E02: when the pair-check budget is exhausted the funnel must
/// say so — conversion/timeliness are withheld (null) and the status
/// is "partial" at every aggregation level, never a complete-looking
/// rate computed from truncated data.
#[test]
fn summary_marks_partial_when_pair_budget_exhausted() {
    use skill_graph::observe::{Observation, summary};

    // Untimestamped recs+loads on one name: the encounter-order
    // fallback re-scans the remaining load list per rec, so
    // 2000 x 6000 pairs (~10M) exceed MAX_FUNNEL_PAIR_CHECKS (8M).
    let mut events = Vec::new();
    for _ in 0..2000 {
        events.push(rec_event("big", "", &["alpha"], true));
    }
    for _ in 0..6000 {
        events.push(load_event("big", "", "alpha"));
    }
    let obs = Observation {
        events,
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["conversion_status"], "partial");
    assert!(v["conversion_rate_pct"].is_null());
    assert!(v["timeliness_ms"].is_null());
    // The session-level funnel for the same session agrees.
    let sess = v["by_session"].as_object().unwrap();
    let (key, f) = sess.iter().next().unwrap();
    assert!(key.contains("big"));
    assert_eq!(f["conversion_status"], "partial");
    assert!(f["conversion_rate_pct"].is_null());
}

/// #225 E03: a load sharing the recommendation's timestamp only
/// converts when it was also encountered later — `b >= a` alone let a
/// load that happened BEFORE the recommendation convert it.
#[test]
fn summary_same_timestamp_requires_later_encounter() {
    use skill_graph::observe::{Observation, summary};

    // Load encountered BEFORE the rec at the same timestamp: no convert.
    let obs = Observation {
        events: vec![
            load_event("s", "2026-01-01T00:00:00Z", "alpha"),
            rec_event("s", "2026-01-01T00:00:00Z", &["alpha"], true),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 0);

    // Same timestamp but load encountered AFTER the rec: converts.
    let obs = Observation {
        events: vec![
            rec_event("s", "2026-01-01T00:00:00Z", &["alpha"], true),
            load_event("s", "2026-01-01T00:00:00Z", "alpha"),
        ],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 1);
}

/// #225 E05: conversion identity is (name, digest) — a same-name load
/// of a DIFFERENT known revision neither converts nor counts as
/// necessary; unknown digests on either side degrade to name-level.
#[test]
fn summary_conversion_respects_skill_digest() {
    use skill_graph::events::RecommendedSkill;
    use skill_graph::observe::{Observation, summary};

    let mut rec = rec_event("s", "2026-01-01T00:00:00Z", &["alpha"], true);
    rec.recommended = vec![RecommendedSkill {
        name: "alpha".to_string(),
        digest: Some("d1".to_string()),
    }];

    // Different known digest: no conversion, unnecessary load.
    let mut wrong = load_event("s", "2026-01-01T00:01:00Z", "alpha");
    wrong.skill_digest = Some("d2".to_string());
    let obs = Observation {
        events: vec![rec.clone(), wrong],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 0);
    assert_eq!(v["unnecessary_loads"], 1);

    // Same digest: converts.
    let mut right = load_event("s", "2026-01-01T00:01:00Z", "alpha");
    right.skill_digest = Some("d1".to_string());
    let obs = Observation {
        events: vec![rec.clone(), right],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 1);
    assert_eq!(v["unnecessary_loads"], 0);

    // Load digest unknown: name-level match still converts.
    let obs = Observation {
        events: vec![rec, load_event("s", "2026-01-01T00:01:00Z", "alpha")],
        ..Default::default()
    };
    let v = summary(&obs);
    assert_eq!(v["converted_recommendations"], 1);
}

/// #225 E06: the OpenCode DB path applies the same failure contract as
/// live detection — a tool part whose state reports an error produces
/// no skill_load, while a completed one still does.
#[test]
fn opencode_db_failed_tool_state_emits_no_load() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("opencode.db");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute(
        "CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL)",
        [],
    )
    .unwrap();
    let tool = |status: &str, error: serde_json::Value| {
        serde_json::json!({"time":{"created":1793321019000i64},"content":[
            {"type":"tool","name":"read","state":{"status":status,"input":{"path":"/repo/.opencode/skill/probe/SKILL.md"},"content":[{"type":"text","text":"---\nname: probe-skill\n---\nbody"}],"error":error}}
        ]})
        .to_string()
    };
    conn.execute(
        "INSERT INTO session_message VALUES ('m1','ses_1','assistant',1,1793321019000,1793321019000,?)",
        [tool("error", serde_json::json!("boom"))],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_message VALUES ('m2','ses_1','assistant',2,1793321019001,1793321019001,?)",
        [tool("completed", serde_json::Value::Null)],
    )
    .unwrap();
    drop(conn);

    let obs = observe_path(dir.path()).unwrap();
    let loads: Vec<_> = obs
        .events
        .iter()
        .filter(|e| e.kind == EventKind::SkillLoad)
        .collect();
    // Only the completed call loads; the errored one is skipped —
    // same contract as detect_all_from_payload's failure gate.
    assert_eq!(loads.len(), 1, "events: {:?}", obs.events.len());
    assert_eq!(loads[0].skill_name.as_deref(), Some("probe-skill"));
}
