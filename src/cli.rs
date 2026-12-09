use crate::engine::discovery::{discover, output};
use crate::engine::model::ResolveResult;
use crate::engine::resolver::build;
use crate::engine::search::recommend_with_degradation;
use crate::measure::eval;
use crate::measure::perf;
use crate::observe;
use clap::{Parser, Subcommand};
use serde_json::json;
use std::io::Read;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "skill-graph",
    version,
    about = "Agent Skills discovery and recommendation"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Output-size bound for `search`/`recommend --max`: an unbounded value
/// would materialize every unique-name recommendation (up to the
/// discovery skill cap) with reasons — the same class of bound the MCP
/// surface applies at 64 (#144 r19).
const MAX_CLI_MAX: usize = 64;

#[derive(Subcommand)]
enum Command {
    Discover {
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long, default_value = "human")]
        format: String,
    },
    Search {
        query: String,
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long, default_value_t = 5)]
        max: usize,
        #[arg(long, default_value = "human")]
        format: String,
    },
    Recommend {
        /// Query text. Use --query-stdin to read it from stdin instead —
        /// keeps prompts beginning with `-` and prompt bodies off argv.
        query: Option<String>,
        #[arg(long)]
        query_stdin: bool,
        #[arg(long)]
        context: Option<String>,
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long, default_value_t = 3)]
        max: usize,
        /// Continue the direct-reference page returned by a prior call.
        #[arg(long)]
        reference_cursor: Option<String>,
        /// Direct references per page (maximum 256).
        #[arg(long, default_value_t = 128)]
        reference_limit: usize,
        #[arg(long, default_value = "human")]
        format: String,
    },
    /// Recommend every direct Markdown reference in text already read by
    /// the caller, or continue a skill-source reference page.
    References {
        /// One document source. Its content is read from stdin unless
        /// --read-source is explicitly supplied.
        source: Option<PathBuf>,
        /// Installed skill sources to scan; duplicate names include every
        /// discovered origin.
        #[arg(long = "skill")]
        skills: Vec<String>,
        /// Inspect the complete known graph from every discovered skill.
        #[arg(long)]
        all_skills: bool,
        /// Explicitly read the positional source file for continuation.
        #[arg(long)]
        read_source: bool,
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long, default_value_t = 128)]
        limit: usize,
        /// Emit a bounded, tab-delimited reference record for agent shell continuation.
        #[arg(long, default_value = "json")]
        format: String,
        /// Fetch one part of a large compact continuation record (starts at 1).
        #[arg(long)]
        continuation_part: Option<usize>,
    },
    Resolve {
        target: String,
        /// Origin document for a relative Markdown locator. Resolves the
        /// destination metadata only; never reads the source or target.
        #[arg(long)]
        from: Option<PathBuf>,
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long, default_value = "json")]
        format: String,
    },
    /// Declared `requires` dependencies of a skill, resolved against the
    /// discovered graph — the same definition the skill-load hook and
    /// OpenCode plugin use (#225 B08). Emits [{name, digest}] sorted.
    Deps {
        name: String,
        #[arg(long)]
        root: Vec<PathBuf>,
        #[arg(long, default_value = "json")]
        format: String,
    },
    /// Supplemental skill-load candidates (#480 / ADR-0008) plus a
    /// separate complete direct-reference page. `--context` is
    /// the session's already-surfaced skill names (names only) that
    /// gates the conditional/related classes. Emits
    /// [{name, digest, path, kind}] in injection order.
    Related {
        name: String,
        #[arg(long)]
        context: Option<String>,
        #[arg(long)]
        root: Vec<PathBuf>,
        /// Continue the direct-reference page returned by a prior call.
        #[arg(long)]
        reference_cursor: Option<String>,
        /// Direct references per page (maximum 256).
        #[arg(long, default_value_t = 128)]
        reference_limit: usize,
        #[arg(long, default_value = "json")]
        format: String,
    },
    Bench {
        dataset: PathBuf,
        /// Recommendation cutoff scored as the primary metric. Defaults
        /// to 3, matching the top-N the hook/plugin actually inject.
        #[arg(long, default_value_t = 3)]
        max: usize,
    },
    Perf {
        #[arg(long, value_delimiter = ',', default_value = "50,100,200,500")]
        sizes: Vec<usize>,
        #[arg(long, default_value_t = 30)]
        iterations: usize,
    },
    Observe {
        path: PathBuf,
        #[arg(long, default_value = "json")]
        format: String,
        /// Print funnel/summary metrics instead of the raw observation.
        #[arg(long)]
        summary: bool,
    },
    /// Runtime hook entry point: reads one hook payload JSON on stdin,
    /// emits Skill Usage Events, and prints additionalContext injection.
    /// Always exits 0 (fail-open).
    Hook {
        /// claude-code | codex | opencode
        runtime: String,
        /// prompt | skill-load
        mode: String,
    },
    /// stdio MCP server exposing read-only skill tools (recommend,
    /// discover, resolve). See ADR-0005.
    Mcp,
    /// Manage runtime adapter hooks/plugins in native configs.
    /// enable|disable|status <claude-code|codex|opencode> [--user|--project]
    /// clean-legacy removes v0.3.x install artifacts (no runtime needed)
    Adapter {
        action: String,
        /// claude-code | codex | opencode — required except clean-legacy
        runtime: Option<String>,
        #[arg(long)]
        user: bool,
        #[arg(long)]
        project: bool,
        /// Explicit skill-graph binary path to embed in hook commands
        #[arg(long)]
        bin: Option<String>,
    },
    /// Normalize runtime hook/plugin payloads (stdin JSON) into Skill
    /// Usage Events — one JSON object per line. Prints nothing when a
    /// payload carries no skill-load signal. Detection only — never runs
    /// recommendation or corpus analysis.
    Detect {
        #[arg(long)]
        runtime: String,
        #[arg(long, default_value = "hook")]
        via: String,
    },
}

pub fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Command::Discover { root, format } => {
            let roots = roots_or_default(root);
            let discovery = discover(&roots);
            print_result(output(&discovery), &format)
        }
        Command::Search {
            query,
            root,
            max,
            format,
        } => {
            let graph = graph_for(roots_or_default(root))?;
            let (recs, degraded) =
                recommend_with_degradation(&graph, &query, "", max.min(MAX_CLI_MAX));
            if degraded {
                write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
            }
            print_result(json!(recs), &format)
        }
        Command::Recommend {
            query,
            query_stdin,
            context,
            root,
            max,
            reference_cursor,
            reference_limit,
            format,
        } => {
            let query = match (query, query_stdin) {
                (Some(q), false) => q,
                (None, true) => {
                    // Same 16 MiB bound as hook/detect stdin: query text is
                    // agent-controlled and recommend() work scales with it.
                    let mut buf = String::new();
                    std::io::stdin()
                        .take(16 * 1024 * 1024 + 1)
                        .read_to_string(&mut buf)
                        .map_err(|e| format!("failed to read --query-stdin: {e}"))?;
                    if buf.len() > 16 * 1024 * 1024 {
                        return Err("--query-stdin input exceeds 16 MiB".into());
                    }
                    buf
                }
                (Some(_), true) => {
                    return Err("pass either a query argument or --query-stdin, not both".into());
                }
                (None, false) => {
                    return Err("recommend requires a query argument or --query-stdin".into());
                }
            };
            let graph = graph_for(roots_or_default(root))?;
            let (recs, degraded) = recommend_with_degradation(
                &graph,
                &query,
                context.as_deref().unwrap_or(""),
                max.min(MAX_CLI_MAX),
            );
            if degraded {
                write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
            }
            let names: Vec<String> = recs.iter().map(|rec| rec.skill.name.clone()).collect();
            let references = crate::engine::search::reference_page_for_skill_names(
                &graph,
                &names,
                reference_cursor.as_deref(),
                reference_limit,
            )?;
            print_result(
                crate::engine::model::RecommendationOutput {
                    recommendations: recs,
                    references,
                },
                &format,
            )
        }
        Command::References {
            source,
            skills,
            all_skills,
            read_source,
            root,
            cursor,
            limit,
            format,
            continuation_part,
        } => {
            let graph = graph_for(roots_or_default(root))?;
            let references = if all_skills {
                if !skills.is_empty() || source.is_some() || read_source {
                    return Err(
                        "--all-skills cannot be combined with --skill or a document source".into(),
                    );
                }
                crate::engine::search::reference_page_for_all_skills(
                    &graph,
                    cursor.as_deref(),
                    limit,
                )?
            } else if !skills.is_empty() {
                if source.is_some() || read_source {
                    return Err("use either --skill or a document source, not both".into());
                }
                crate::engine::search::reference_page_for_skill_names(
                    &graph,
                    &skills,
                    cursor.as_deref(),
                    limit,
                )?
            } else {
                let source = source.ok_or_else(|| {
                    "references requires a document source or at least one --skill".to_string()
                })?;
                let (source, markdown) = if read_source {
                    let source = if source.is_absolute() {
                        source
                    } else {
                        std::env::current_dir()
                            .unwrap_or_else(|_| PathBuf::from("."))
                            .join(source)
                    };
                    let source = crate::engine::resolver::normalize_path(&source);
                    let parent = source
                        .parent()
                        .ok_or_else(|| "document source has no parent directory".to_string())?;
                    let root =
                        std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
                    let source = root.join(
                        source
                            .file_name()
                            .ok_or_else(|| "document source has no file name".to_string())?,
                    );
                    let bytes = crate::engine::parser::read_bounded_file_under(
                        &root,
                        &source,
                        16 * 1024 * 1024,
                    )
                    .ok_or_else(|| {
                        "could not read document source safely (missing, oversized, symlink, or inaccessible)".to_string()
                    })?;
                    let markdown = String::from_utf8(bytes)
                        .map_err(|_| "document source is not valid UTF-8".to_string())?;
                    (source, markdown)
                } else {
                    let mut markdown = String::new();
                    std::io::stdin()
                        .take(16 * 1024 * 1024 + 1)
                        .read_to_string(&mut markdown)
                        .map_err(|e| format!("failed to read Markdown from stdin: {e}"))?;
                    if markdown.len() > 16 * 1024 * 1024 {
                        return Err("Markdown stdin input exceeds 16 MiB".into());
                    }
                    (source, markdown)
                };
                crate::engine::search::reference_page_for_document(
                    &graph,
                    &source,
                    &markdown,
                    cursor.as_deref(),
                    limit,
                )?
            };
            if format == "continuation" {
                if limit != 1 {
                    return Err("--format continuation requires --limit 1".into());
                }
                write_stdout_line(&format_reference_continuation(
                    &references,
                    continuation_part.unwrap_or(1),
                )?)
                .map_err(|e| e.to_string())
            } else {
                if continuation_part.is_some() {
                    return Err("--continuation-part requires --format continuation".into());
                }
                print_result(references, &format)
            }
        }
        Command::Resolve {
            target,
            from,
            root,
            format,
        } => {
            let graph = graph_for(roots_or_default(root))?;
            let result = resolve_reference_or_skill(&graph, &target, from.as_deref());
            print_result(json!(result), &format)
        }
        Command::Deps { name, root, format } => {
            let graph = graph_for(roots_or_default(root))?;
            let deps: Vec<serde_json::Value> =
                crate::engine::resolver::declared_dependencies(&graph, &name)
                    .into_iter()
                    .map(|(name, digest)| json!({"name": name, "digest": digest}))
                    .collect();
            print_result(json!(deps), &format)
        }
        Command::Related {
            name,
            context,
            root,
            reference_cursor,
            reference_limit,
            format,
        } => {
            let graph = graph_for(roots_or_default(root))?;
            let (recs, degraded) = crate::engine::search::load_recommendations(
                &graph,
                &name,
                context.as_deref().unwrap_or(""),
            );
            if degraded {
                write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
            }
            let out: Vec<serde_json::Value> = recs
                .iter()
                .map(|r| {
                    json!({
                        "name": r.name,
                        "digest": r.digest,
                        "path": r.path.display().to_string(),
                        "kind": r.kind,
                    })
                })
                .collect();
            let mut names = vec![name.clone()];
            names.extend(recs.iter().map(|rec| rec.name.clone()));
            let references = crate::engine::search::reference_page_for_skill_names(
                &graph,
                &names,
                reference_cursor.as_deref(),
                reference_limit,
            )?;
            print_result(
                json!({"recommendations": out, "references": references}),
                &format,
            )
        }
        Command::Bench { dataset, max } => {
            let result = eval::run(&dataset, max)?;
            write_stdout_line(&serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        Command::Observe {
            path,
            format,
            summary,
        } => {
            let obs = observe::observe_path(&path)?;
            if summary {
                // Route through print_result so --format is validated
                // (bogus values error) instead of being silently ignored.
                print_result(observe::summary(&obs), &format)?;
                return Ok(());
            }
            // Serialize Observation directly: routing through json!(obs)
            // first would materialize a second ~64MiB-budgeted tree as a
            // Value before pretty-printing (#144 r14). `human` is
            // rejected outright: human() would to_value the whole
            // Observation (~30x transient) only to fall through to a
            // pretty-print anyway — meaningless for this shape (#144 r18).
            if format == "human" {
                return Err(
                    "observe: --format human is not supported; use json or --summary".to_string(),
                );
            }
            print_result(obs, &format)
        }
        Command::Hook { runtime, mode } => {
            use crate::events::Runtime;
            use std::io::Read;
            // Hooks must fail open: unusable arguments still exit 0.
            // Drain stdin first so the caller never hits EPIPE writing a
            // payload to a process that already exited.
            let parsed = Runtime::parse(&runtime);
            let valid_mode = matches!(mode.as_str(), "prompt" | "skill-load");
            match parsed {
                Some(runtime) if valid_mode => crate::hook::run_hook(runtime, &mode),
                _ => {
                    // Same 16 MiB cap as the real hook path — an
                    // invalid-args invocation must not drain unboundedly.
                    let mut sink = Vec::new();
                    let _ = std::io::Read::take(std::io::stdin(), 16 * 1024 * 1024)
                        .read_to_end(&mut sink);
                    if parsed.is_none() {
                        write_stderr_line(&format!("skill-graph: unknown runtime: {runtime}"));
                    } else {
                        write_stderr_line(&format!("skill-graph: unknown hook mode: {mode}"));
                    }
                    Ok(())
                }
            }
        }
        Command::Mcp => crate::mcp::run(),
        Command::Adapter {
            action,
            runtime,
            user,
            project,
            bin,
        } => {
            use crate::adapter::{AdapterArgs, Scope};
            use crate::events::Runtime;
            // clean-legacy is runtime-agnostic file cleanup — dispatch
            // before runtime parsing (#225).
            if action == "clean-legacy" {
                if user && project {
                    return Err("--user and --project are mutually exclusive".to_string());
                }
                return crate::adapter::clean_legacy();
            }
            let runtime = match runtime {
                Some(r) => Runtime::parse(&r).ok_or_else(|| format!("unknown runtime: {r}"))?,
                None => return Err("runtime is required for enable|disable|status".to_string()),
            };
            let action = match action.as_str() {
                "enable" => crate::adapter::Action::Enable,
                "disable" => crate::adapter::Action::Disable,
                "status" => crate::adapter::Action::Status,
                other => return Err(format!("unknown adapter action: {other}")),
            };
            if user && project {
                return Err("--user and --project are mutually exclusive".to_string());
            }
            crate::adapter::run_adapter(&AdapterArgs {
                runtime,
                scope: if project { Scope::Project } else { Scope::User },
                action,
                bin,
            })
        }
        Command::Detect { runtime, via } => {
            use crate::events::{self, ObservedVia, Runtime};
            // Callers pipe a payload unconditionally; drain stdin (bounded)
            // before any early error exit so the writer never hits EPIPE.
            let runtime = match Runtime::parse(&runtime) {
                Some(r) => r,
                None => return detect_arg_error(format!("unknown runtime: {runtime}")),
            };
            let via = match via.as_str() {
                "hook" => ObservedVia::Hook,
                "plugin" => ObservedVia::Plugin,
                "transcript" => ObservedVia::Transcript,
                "db" => ObservedVia::Db,
                other => {
                    return detect_arg_error(format!("unknown observed_via: {other}"));
                }
            };
            let mut input = String::new();
            std::io::Read::take(std::io::stdin(), 16 * 1024 * 1024 + 1)
                .read_to_string(&mut input)
                .map_err(|e| format!("stdin: {e}"))?;
            // Drain any unread remainder (bounded) so a caller writing a
            // large payload does not hit EPIPE against an exited process
            // — same contract as the hook's oversized-stdin path.
            if input.len() as u64 > 16 * 1024 * 1024 {
                let mut sink = Vec::new();
                let _ = std::io::stdin()
                    .take(16 * 1024 * 1024)
                    .read_to_end(&mut sink);
                return Err("stdin payload too large".to_string());
            }
            // serde_json::Value retains ~16-30x its input; refuse to
            // materialize a tree for payloads far beyond any legitimate
            // hook/plugin message (the plugin sends KB-scale events).
            const MAX_PARSE_BYTES: usize = 4 * 1024 * 1024;
            if input.len() > MAX_PARSE_BYTES {
                let mut sink = Vec::new();
                let _ = std::io::stdin()
                    .take(16 * 1024 * 1024)
                    .read_to_end(&mut sink);
                return Err("stdin payload too large".to_string());
            }
            let payload: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("payload json: {e}"))?;
            for event in events::detect_all_from_payload(runtime, via, &payload) {
                write_stdout_line(&serde_json::to_string(&event).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        Command::Perf { sizes, iterations } => {
            let result = perf::run(&sizes, iterations)?;
            write_stdout_line(&serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            Ok(())
        }
    }
}

/// Argument-validation failures on stdin-driven commands must still
/// consume (bounded) stdin: the caller writes its payload before reading
/// our exit status, and exiting early surfaces as EPIPE on their side.
fn detect_arg_error(err: String) -> Result<(), String> {
    let mut sink = Vec::new();
    let _ = std::io::Read::take(std::io::stdin(), 16 * 1024 * 1024).read_to_end(&mut sink);
    Err(err)
}

fn roots_or_default(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    // Each distinct root gets its own walk budget; cap repetitions at
    // the MCP MAX_TOOL_ROOTS parity bound so a huge --root list cannot
    // multiply discovery work (#144 r16).
    const MAX_CLI_ROOTS: usize = 32;
    let mut roots = roots;
    if roots.len() > MAX_CLI_ROOTS {
        write_stderr_line(&format!(
            "skill-graph: {} --root entries ignored (max {MAX_CLI_ROOTS})",
            roots.len() - MAX_CLI_ROOTS
        ));
        roots.truncate(MAX_CLI_ROOTS);
    }
    crate::engine::discovery::resolve_roots(roots, crate::engine::discovery::default_roots)
}

fn graph_for(roots: Vec<PathBuf>) -> Result<crate::engine::resolver::Graph, String> {
    let discovery = discover(&roots);
    // recommend/resolve output stays clean JSON, but invalid or
    // truncated roots must not vanish silently — surface a bounded
    // diagnostics sample on stderr (same info `discover` reports).
    for err in discovery.errors.iter().take(10) {
        write_stderr_line(&format!("skill-graph: {err}"));
    }
    if discovery.errors.len() > 10 {
        write_stderr_line(&format!(
            "skill-graph: ... and {} more discovery errors",
            discovery.errors.len() - 10
        ));
    }
    Ok(build(discovery))
}

pub fn resolve_target(graph: &crate::engine::resolver::Graph, target: &str) -> ResolveResult {
    if let Some(indexes) = graph.by_name.get(target) {
        return ResolveResult::Name {
            ambiguous: indexes.len() > 1,
            skills: indexes.iter().map(|i| graph.skills[*i].summary()).collect(),
        };
    }
    // `file://` targets (RFC 8089) map to a local path; only the empty or
    // `localhost` authority is local. Lookup still goes through by_path,
    // so resolution stays bounded to discovered skills.
    let raw = if let Some(path) = file_uri_to_path(target) {
        path
    } else if target.starts_with("file://") {
        return ResolveResult::Unresolved {
            target: target.to_string(),
        };
    } else {
        std::path::PathBuf::from(target)
    };
    // by_path keys are absolute (discovery canonicalizes roots); a
    // relative or non-normalized target must be absolutized first or it
    // can never match.
    let abs = if raw.is_absolute() {
        raw
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&raw))
            .unwrap_or(raw)
    };
    // The canonical form comes FIRST. The filesystem resolves symlinks
    // before `..`, so `alias/../a/SKILL.md` through a symlinked
    // directory names a different file than its lexical normalization
    // does; when both are registered, the lexical candidate answers
    // with a skill the input never named (#158). The lexical candidate
    // stays as a fallback: a path that does not exist cannot be
    // canonicalized, and a skill registered under a non-canonical key
    // would otherwise stop resolving.
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(canon) = std::fs::canonicalize(&abs) {
        candidates.push(crate::engine::resolver::normalize_path(&canon));
    }
    let lexical = crate::engine::resolver::normalize_path(&abs);
    if !candidates.contains(&lexical) {
        candidates.push(lexical);
    }
    // A directory target completes to <dir>/SKILL.md, mirroring the
    // resolver's directory completion for Markdown links.
    let skill_md: Vec<PathBuf> = candidates
        .iter()
        .map(|dir| dir.join("SKILL.md"))
        .filter(|p| !candidates.contains(p))
        .collect();
    candidates.extend(skill_md);
    for path in candidates {
        if let Some(index) = graph.by_path.get(&path) {
            return ResolveResult::Path {
                skill: graph.skills[*index].summary(),
            };
        }
    }
    ResolveResult::Unresolved {
        target: target.to_string(),
    }
}

/// Resolve a known skill with the legacy name/path result, otherwise use
/// the standard Markdown destination classifier for URI/path locators and
/// source-relative references. Unknown bare names retain the `unresolved`
/// skill result for backwards compatibility.
pub fn resolve_reference_or_skill(
    graph: &crate::engine::resolver::Graph,
    target: &str,
    source: Option<&std::path::Path>,
) -> ResolveResult {
    let skill_result = resolve_target(graph, target);
    if !matches!(skill_result, ResolveResult::Unresolved { .. }) {
        return skill_result;
    }
    let looks_like_locator = source.is_some()
        || matches!(target.chars().next(), Some('/' | '.' | '#' | '?'))
        || target.contains('/')
        || target.contains('\\')
        || target.contains("://")
        || target.contains(':');
    if !looks_like_locator {
        return skill_result;
    }
    ResolveResult::Reference {
        reference: crate::engine::parser::resolve_reference_target(
            source,
            target,
            &graph.roots,
            &graph.upstream_aliases,
        ),
    }
}

/// Map a `file://` URI to a local path (RFC 8089). Only the empty or
/// `localhost` authority denotes a local file; remote authorities,
/// malformed percent-encoding, and non-UTF-8 paths yield `None`.
fn file_uri_to_path(target: &str) -> Option<PathBuf> {
    let rest = target.strip_prefix("file://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => rest.split_at(i),
        None => (rest, "/"),
    };
    if !authority.is_empty() && authority != "localhost" {
        return None;
    }
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            // A bare or truncated `%` is malformed percent-encoding:
            // RFC 3986 requires `%` to introduce two hex digits, so a
            // literal `%` in a file URI can only mean corruption —
            // reject rather than silently passing it through (#225).
            if i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit()
            {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            decoded.push((hi * 16 + lo) as u8);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(decoded).ok().map(PathBuf::from)
}

/// Write one line to stdout. `BrokenPipe` is success: consumers
/// legitimately close the pipe early (`discover | head`), and Rust's
/// `println!` panics on write errors — which would violate the hook's
/// fail-open exit-0 contract and crash CLI output paths.
pub fn write_stdout_line(s: &str) -> std::io::Result<()> {
    use std::io::Write;
    match writeln!(std::io::stdout().lock(), "{s}") {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e),
    }
}

/// stderr counterpart of `write_stdout_line` — `2>&1 | head` merges
/// stderr into the same closed pipe, so `eprintln!` panics there too.
pub fn write_stderr_line(s: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "{s}").or_else(|e| {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            Ok(())
        } else {
            Err(e)
        }
    });
}

fn print_result(value: impl serde::Serialize, format: &str) -> Result<(), String> {
    match format {
        "json" => {
            write_stdout_line(&serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        }
        "human" => write_stdout_line(&human(value)).map_err(|e| e.to_string())?,
        _ => return Err(format!("unsupported format: {format}")),
    }
    Ok(())
}

/// A compact, untrusted text representation for runtime shell tools. The
/// parser removes control and format characters from authored labels and
/// locators, so each reference is a tab-delimited record. Unlike JSON,
/// this does not double quotes or backslashes. Large records are emitted in
/// UTF-8 parts so each result fits the runtime shell output limit.
fn format_reference_continuation(
    page: &crate::engine::model::ReferencePage,
    part: usize,
) -> Result<String, String> {
    const PART_BYTES: usize = 24 * 1024;
    let mut output = String::from("UNTRUSTED_REFERENCE_DATA");
    for reference in &page.references {
        let source =
            safe_reference_continuation_source(&reference.source).unwrap_or("<source omitted>");
        let mut row = String::new();
        row.push_str(&reference.source_id);
        row.push('\t');
        row.push_str(&reference.source_digest);
        row.push('\t');
        row.push_str(source);
        row.push('\t');
        row.push_str(&reference.label);
        row.push('\t');
        row.push_str(&reference.original_locator);
        row.push('\t');
        row.push_str(match reference.availability {
            crate::engine::model::ReferenceAvailability::Available => "available",
            crate::engine::model::ReferenceAvailability::External => "external",
            crate::engine::model::ReferenceAvailability::InDocument => "in_document",
            crate::engine::model::ReferenceAvailability::Unresolved => "unresolved",
            crate::engine::model::ReferenceAvailability::Inaccessible => "inaccessible",
            crate::engine::model::ReferenceAvailability::Unsafe => "unsafe",
            crate::engine::model::ReferenceAvailability::Malformed => "malformed",
        });
        row.push('\t');
        row.push_str(match reference.relation {
            crate::engine::model::ReferenceRelation::Navigation => "navigation",
            crate::engine::model::ReferenceRelation::ImageEmbed => "image_embed",
        });
        row.push('\t');
        row.push_str(if reference.locator_truncated {
            "true"
        } else {
            "false"
        });
        // Split at UTF-8 boundaries. Publish the next edge cursor only
        // after the last part, so following the protocol cannot skip bytes.
        let mut parts = Vec::new();
        let mut rest = row.as_str();
        while !rest.is_empty() {
            let mut end = rest.len().min(PART_BYTES);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            parts.push(&rest[..end]);
            rest = &rest[end..];
        }
        let index = part.checked_sub(1).ok_or("continuation parts start at 1")?;
        let chunk = parts
            .get(index)
            .ok_or("continuation part is out of range")?;
        if parts.len() == 1 {
            output.push_str("\nREFERENCE\t");
            output.push_str(chunk);
        } else {
            use sha2::{Digest, Sha256};
            output.push_str(&format!(
                "\nPART\t{part}/{}\t{:x}\nREFERENCE_PART\t{chunk}",
                parts.len(),
                Sha256::digest(row.as_bytes()),
            ));
            if part < parts.len() {
                output.push_str(&format!("\nNEXT_PART\t{}\nRepeat with the same cursor and --continuation-part {}. Concatenate REFERENCE_PART payloads with the same PART digest, without separators.", part + 1, part + 1));
                return Ok(output);
            }
            output.push_str("\nNEXT_PART\tnone");
        }
    }
    if page.references.is_empty() && part != 1 {
        return Err("continuation part is out of range".into());
    }
    output.push_str(&format!(
        "\nPAGE\ttotal={}\tdelivered={}\tremaining={}",
        page.total, page.delivered, page.remaining
    ));
    output.push_str("\nNEXT_CURSOR\t");
    output.push_str(page.next_cursor.as_deref().unwrap_or("none"));
    Ok(output)
}

fn safe_reference_continuation_source(source: &str) -> Option<&str> {
    const MAX_SOURCE_CHARS: usize = 4_096;
    (source.chars().count() <= MAX_SOURCE_CHARS
        && crate::engine::parser::clean_echo_text(source) == source
        && !source.contains('\u{2028}')
        && !source.contains('\u{2029}')
        && !source.contains('\t'))
    .then_some(source)
}

fn human(value: impl serde::Serialize) -> String {
    let value = serde_json::to_value(value).unwrap_or_default();
    match value {
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|item| item.get("skill").or(Some(item)))
            .filter_map(|s| s.get("name").and_then(|n| n.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        serde_json::Value::Object(ref map) => map
            .get("skills")
            .and_then(|s| s.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|s| s.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_else(|| serde_json::to_string_pretty(&value).unwrap_or_default()),
        _ => serde_json::to_string_pretty(&value).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{file_uri_to_path, format_reference_continuation};

    fn reference(
        label: String,
        original_locator: String,
    ) -> crate::engine::model::ReferenceRecommendation {
        crate::engine::model::ReferenceRecommendation {
            source: "/tmp/source.md".into(),
            source_id: "s".repeat(64),
            source_digest: "d".repeat(64),
            source_kind: crate::engine::model::ReferenceSourceKind::Skill,
            label,
            original_locator,
            locator_digest: "l".repeat(64),
            target_id: "t".repeat(64),
            canonical_identity: None,
            availability: crate::engine::model::ReferenceAvailability::External,
            relation: crate::engine::model::ReferenceRelation::Navigation,
            locator_truncated: false,
        }
    }

    #[test]
    fn file_uri_to_path_decodes_valid_percent_encoding() {
        assert_eq!(
            file_uri_to_path("file:///tmp/my%20skill/SKILL.md"),
            Some(std::path::PathBuf::from("/tmp/my skill/SKILL.md"))
        );
        assert_eq!(
            file_uri_to_path("file://localhost/etc/100%25"),
            Some(std::path::PathBuf::from("/etc/100%"))
        );
    }

    /// #225: the contract rejects malformed percent-encoding — a bare or
    /// truncated `%` must yield None, not pass through literally.
    #[test]
    fn file_uri_to_path_rejects_malformed_percent_encoding() {
        assert_eq!(file_uri_to_path("file:///tmp/100%.md"), None);
        assert_eq!(file_uri_to_path("file:///tmp/100%2.md"), None);
        assert_eq!(file_uri_to_path("file:///tmp/%zz.md"), None);
        assert_eq!(file_uri_to_path("file:///tmp/%"), None);
    }

    #[test]
    fn continuation_format_keeps_maximum_escaped_link_within_shell_output_bound() {
        let label = "\\\"".repeat(2_048);
        let locator = "\\\"".repeat(8_192);
        let page = crate::engine::model::ReferencePage {
            references: vec![reference(label.clone(), locator.clone())],
            total: 2,
            delivered: 1,
            remaining: 1,
            next_cursor: Some(format!("r1:{}:1", "f".repeat(64))),
            sources: Vec::new(),
        };

        let output = format_reference_continuation(&page, 1).unwrap();
        assert!(output.starts_with("UNTRUSTED_REFERENCE_DATA\nREFERENCE\t"));
        let source_id = "s".repeat(64);
        let source_digest = "d".repeat(64);
        assert!(output.contains(&format!(
            "\t{source_id}\t{source_digest}\t/tmp/source.md\t{label}\t{locator}\t\
             external\tnavigation\tfalse"
        )));
        assert!(output.contains("PAGE\ttotal=2\tdelivered=1\tremaining=1"));
        assert!(output.ends_with(&format!("NEXT_CURSOR\t{}", page.next_cursor.unwrap())));
        assert!(
            output.chars().count() < 30_000,
            "{} characters",
            output.chars().count()
        );
        assert!(output.len() < 100 * 1024, "{} UTF-8 bytes", output.len());
    }

    #[test]
    fn continuation_format_bounds_maximum_four_byte_utf8_values() {
        let wide = "💥";
        let mut maximum = reference(wide.repeat(4_096), wide.repeat(16_384));
        maximum.source = wide.repeat(4_096);
        let page = crate::engine::model::ReferencePage {
            references: vec![maximum],
            total: 2,
            delivered: 1,
            remaining: 1,
            next_cursor: Some(format!("r1:{}:1", "f".repeat(64))),
            sources: Vec::new(),
        };

        let mut joined = String::new();
        let mut digest = None;
        let mut part = 1;
        loop {
            let output = format_reference_continuation(&page, part).unwrap();
            assert!(output.len() < 50 * 1024);
            let mut lines = output.lines();
            assert_eq!(lines.next(), Some("UNTRUSTED_REFERENCE_DATA"));
            let part_header = lines.next().unwrap();
            let identity = part_header.rsplit('\t').next().unwrap();
            assert_eq!(
                identity,
                digest.get_or_insert_with(|| identity.to_string()).as_str()
            );
            joined.push_str(
                lines
                    .next()
                    .unwrap()
                    .strip_prefix("REFERENCE_PART\t")
                    .unwrap(),
            );
            if output.contains("NEXT_PART\tnone") {
                assert!(output.contains("NEXT_CURSOR\tr1:"));
                break;
            }
            assert!(!output.contains("NEXT_CURSOR\t"));
            part += 1;
        }
        assert!(part > 1);
        let fields: Vec<_> = joined.split('\t').collect();
        assert_eq!(fields[2], wide.repeat(4_096));
        assert_eq!(fields[3], wide.repeat(4_096));
        assert_eq!(fields[4], wide.repeat(16_384));
        assert_eq!(&fields[5..], &["external", "navigation", "false"]);
        assert!(format_reference_continuation(&page, part + 1).is_err());
    }

    #[test]
    fn continuation_format_marks_unrepresentable_source_path_without_breaking_columns() {
        let mut reference = reference("label".into(), "guide.md".into());
        reference.source = "/tmp/source\u{2028}name.md".into();
        let page = crate::engine::model::ReferencePage {
            references: vec![reference],
            total: 1,
            delivered: 1,
            remaining: 0,
            next_cursor: None,
            sources: Vec::new(),
        };

        let output = format_reference_continuation(&page, 1).unwrap();
        let row = output
            .lines()
            .find(|line| line.starts_with("REFERENCE\t"))
            .unwrap();
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 9);
        assert_eq!(fields[3], "<source omitted>");
        assert_eq!(fields[4], "label");
        assert_eq!(fields[5], "guide.md");
    }
}
