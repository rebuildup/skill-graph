//! `skill-graph mcp` — stdio MCP server (ADR-0005).
//!
//! Read-only tool surface over the same in-memory engine the CLI uses:
//! `recommend`, `references`, `discover`, `resolve`. No writes, no event log, no dedup
//! state, no config mutation — package install or MCP registration alone
//! activates nothing; each client's config entry is the opt-in path.
//!
//! There is deliberately no graph cache: a stdio MCP server stays alive
//! for the whole agent session, so any memoization would serve stale
//! skills after a SKILL.md is added, edited, or deleted. Cold
//! discover+build is ~7.7 ms at 500 skills (release), so every tool call
//! rebuilds the graph in memory — skill edits are visible on the very
//! next call with no freshness bound to document.

use crate::engine::discovery::{discover, resolve_roots};
use crate::engine::model::{DiscoveryOutput, Skill};
use crate::engine::resolver::{Graph, build};
use crate::engine::search::recommend_with_degradation;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, ServiceExt};
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Upper bound on roots a single tool call may request. The env var and
/// defaults are operator-controlled; this only caps agent-supplied lists.
const MAX_TOOL_ROOTS: usize = 32;

/// Cap on skills returned by `discover`; larger corpora are truncated and
/// noted in `errors` so a hostile or accidental `roots: ["/"]` cannot turn
/// the tool into an unbounded filesystem enumeration oracle.
const MAX_DISCOVER_SKILLS: usize = 512;

/// Inbound JSON-RPC line cap (#225 E08). rmcp's default is 16 MiB; tool
/// arguments are KB-scale, so MCP gets the same 4 MiB parse bound the
/// hook/detect stdin path uses. Oversized lines are dropped by the
/// transport (connection stays open) instead of being buffered.
const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;

/// Serialized-size budget for every tool response (#225 E09), applied
/// uniformly to recommend/discover/resolve: results whose JSON text
/// exceeds this are rejected with an explicit tool error rather than
/// emitted as an unbounded payload. 4 MiB is ~5x the largest legitimate
/// response (discover at MAX_DISCOVER_SKILLS); the structured_content
/// mirror doubles wire bytes at most, keeping total output bounded.
const MAX_TOOL_RESULT_BYTES: usize = 4 * 1024 * 1024;

struct SkillGraphMcp {
    /// Serializes tool computations. spawn_blocking has no concurrency
    /// bound of its own, and MCP clients may pipeline calls: without
    /// this, N queued calls each build a full in-memory graph (up to
    /// the 512 MiB discovery bound) simultaneously (#144 r19). One
    /// permit keeps peak memory at a single graph; queued calls wait
    /// asynchronously without consuming blocking-pool threads.
    compute_permit: Arc<tokio::sync::Semaphore>,
}

impl SkillGraphMcp {
    fn new() -> Self {
        Self {
            compute_permit: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
}

/// Roots resolution shared by every entry point: SKILL_GRAPH_ROOTS wins,
/// then explicit tool `roots` (capped at MAX_TOOL_ROOTS), then defaults.
///
/// A present `roots` array defines the scope even when every entry is
/// invalid: entries pass through verbatim (no `is_dir` pre-filter) so
/// `discover` reports "root is not a directory" diagnostics and returns
/// an empty scan — silently dropping them would widen the query to the
/// default corpus, the same violation #177 fixed for SKILL_GRAPH_ROOTS.
/// True when the source's parent directory lies inside the resolved
/// roots. The parent — not the file — is what
/// `reference_page_for_document` adds as an extra resolution scope,
/// so that is the boundary that has to hold.
fn source_scope_allowed(graph: &crate::engine::resolver::Graph, source: &str) -> bool {
    let path = std::path::Path::new(source);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| std::path::Path::new(".").to_path_buf())
            .join(path)
    };
    let abs = crate::engine::resolver::normalize_path(&abs);
    let Some(parent) = abs.parent() else {
        return false;
    };
    // The roots are resolved the same way as the source: a relative
    // root would otherwise never match an absolute parent, and a source
    // inside the scope would be refused.
    graph.roots.iter().any(|root| {
        let root = resolve_scope_path(root);
        let parent = resolve_scope_path(parent);
        parent.starts_with(&root)
    })
}

/// A path for a scope comparison: absolute, symlinks resolved, and
/// lexically normalized when the filesystem cannot answer.
fn resolve_scope_path(path: &Path) -> PathBuf {
    match std::fs::canonicalize(path) {
        Ok(p) => p,
        Err(_) => {
            let abs = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| std::path::Path::new(".").to_path_buf())
                    .join(path)
            };
            crate::engine::resolver::normalize_path(&abs)
        }
    }
}

fn tool_roots(arg_roots: Option<&Value>) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let Some(value) = arg_roots else {
        return Ok((
            resolve_roots(Vec::new(), crate::engine::discovery::default_roots),
            Vec::new(),
        ));
    };
    let Some(arr) = value.as_array() else {
        return Err("roots must be an array of strings".to_string());
    };
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut dropped = 0usize;
    for item in arr {
        match item.as_str() {
            Some(s) if roots.len() < MAX_TOOL_ROOTS => roots.push(PathBuf::from(s)),
            _ => dropped += 1,
        }
    }
    let mut diagnostics = Vec::new();
    if dropped > 0 {
        diagnostics.push(format!(
            "roots: {dropped} entr(ies) ignored (non-string or beyond {MAX_TOOL_ROOTS})"
        ));
    }
    if roots.is_empty() {
        // A present `roots` array defines the scope even when empty or
        // entirely invalid — `resolve_roots` would treat an empty
        // explicit list as "use defaults" and silently widen the query
        // to the full corpus (the #177 violation). An empty PathBuf is
        // never a directory, so discovery diagnoses it and returns an
        // empty scan instead.
        roots.push(PathBuf::new());
    }
    Ok((
        resolve_roots(roots, crate::engine::discovery::default_roots),
        diagnostics,
    ))
}

fn arg_str<'a>(args: &'a JsonObject, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn arg_usize(args: &JsonObject, key: &str, default: usize) -> usize {
    args.get(key)
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(default)
}

fn tool_result(value: &Value) -> CallToolResponse {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    if text.len() > MAX_TOOL_RESULT_BYTES {
        return tool_error(&format!(
            "tool result exceeds {MAX_TOOL_RESULT_BYTES} bytes; narrow the request (e.g. fewer roots or a smaller max)"
        ));
    }
    let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
    result.structured_content = Some(value.clone());
    result.into()
}

fn tool_error(message: &str) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(message.to_string())]).into()
}

fn schema(properties: Value, required: &[&str]) -> Arc<JsonObject> {
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    Arc::new(schema.as_object().unwrap().clone())
}

fn tools() -> Vec<Tool> {
    let roots_prop = json!({
        "type": "array",
        "items": {"type": "string"},
        "description": "Skill roots to search. SKILL_GRAPH_ROOTS (when set) overrides this; otherwise these roots are used instead of the standard user/project roots."
    });
    vec![
        Tool::new(
            "recommend",
            "Recommend Agent Skills for a task query, with reasons and a paged direct-reference page. If references.next_cursor is present, repeat the same call with reference_cursor until it is absent. Read-only.",
            schema(
                json!({
                    "query": {"type": "string", "description": "Task or question text."},
                    "context": {"type": "string", "description": "Optional working context (files, goal)."},
                    "roots": roots_prop,
                    "max": {"type": "integer", "description": "Maximum recommendations (default 3)."},
                    "reference_cursor": {"type": "string", "description": "Continuation cursor from the previous direct Markdown reference page; repeat until next_cursor is absent."},
                    "reference_limit": {"type": "integer", "description": "Direct reference page size (default 128, maximum 256)."},
                }),
                &["query"],
            ),
        )
        .with_annotations(
            ToolAnnotations::new().read_only(true).destructive(false),
        ),
        Tool::new(
            "references",
            "Recommend every direct Markdown link from text already read by the caller, continue a skill-source page, or inspect the complete known graph from all discovered skills. If next_cursor is present, repeat with the same source and markdown, skills, or all_skills arguments plus cursor until it is absent. Never fetches destinations.",
            schema(
                json!({
                    "source": {"type": "string", "description": "Original source path or URI used for relative link identity."},
                    "markdown": {"type": "string", "description": "Markdown content returned by the caller's authorized read operation."},
                    "skills": {"type": "array", "items": {"type": "string"}, "description": "Installed skill names to scan or continue; duplicate names include every discovered origin."},
                    "all_skills": {"type": "boolean", "description": "Inspect outgoing links from every discovered skill source."},
                    "roots": roots_prop,
                    "cursor": {"type": "string", "description": "Continuation cursor from the previous page; repeat until next_cursor is absent."},
                    "limit": {"type": "integer", "description": "Page size (default 128, maximum 256)."},
                }),
                &[],
            ),
        )
        .with_annotations(
            ToolAnnotations::new().read_only(true).destructive(false),
        ),
        Tool::new(
            "discover",
            "List discovered Agent Skills (name, path, availability) under the given roots. Read-only.",
            schema(json!({"roots": roots_prop}), &[]),
        )
        .with_annotations(
            ToolAnnotations::new().read_only(true).destructive(false),
        ),
        Tool::new(
            "resolve",
            "Resolve a skill by name/path or classify one standard Markdown destination. Pass source for relative links. Metadata only; never fetches or opens the destination.",
            schema(
                json!({
                    "target": {"type": "string", "description": "Skill name/path or Markdown destination locator."},
                    "source": {"type": "string", "description": "Origin document path used to resolve a relative locator."},
                    "roots": roots_prop,
                }),
                &["target"],
            ),
        )
        .with_annotations(
            ToolAnnotations::new().read_only(true).destructive(false),
        ),
    ]
}

impl ServerHandler for SkillGraphMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "skill-graph",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Read-only Agent Skills discovery and recommendation. `recommend` returns optional skill suggestions plus a paged direct-reference page. `references` returns direct links from Markdown text already read by the caller or selected skill sources. Whenever a result has `next_cursor`, repeat the same tool call with the same source arguments and that cursor until no cursor remains. No tool fetches target content.",
            )
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<ListToolsResult, McpError>> + '_ {
        std::future::ready(Ok(ListToolsResult::with_all_items(tools())))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        // Move (never clone) name/arguments into the blocking task:
        // each queued call would otherwise retain two argument trees.
        let CallToolRequestParams {
            name, arguments, ..
        } = request;
        let args = arguments.unwrap_or_default();
        // Discovery/recommend/resolve do synchronous filesystem scans and
        // CPU-bound scoring; run them on the blocking pool so a slow or
        // huge corpus cannot stall the stdio server's async runtime.
        // try_acquire — NOT acquire — bounds admission: rmcp spawns one
        // handler task per pipelined request and each retains its parsed
        // arguments tree (a request LINE is capped at 16 MiB but a
        // serde_json::Value amplifies that ~16-30x), so an unbounded
        // acquire queue is an OOM path (#144 R23). Sequential clients
        // never see the busy error: at most one compute is in flight.
        let permit = self
            .compute_permit
            .clone()
            .try_acquire_owned()
            .map_err(|_| McpError::internal_error("skill-graph is busy; retry the call", None))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            compute_tool(name.as_ref(), &args)
        })
        .await
        .map_err(|e| McpError::internal_error(format!("tool task failed: {e}"), None))?
    }
}

/// One fresh in-memory scan per tool call. Cold discover+build costs
/// ~7.7 ms at 500 skills (release; see docs/evidence/
/// 2026-11-25-c03-performance-benchmark.md), far below any interactive
/// budget, and it keeps every call consistent with the filesystem —
/// no staleness window for a long-lived stdio server.
fn build_graph(roots: &[PathBuf]) -> Graph {
    let discovery = discover(roots);
    // recommend/resolve return bare result JSON, so discovery
    // diagnostics would vanish; stderr is the MCP logging channel
    // (stdout carries the protocol). Bounded like the CLI surface.
    for err in discovery.errors.iter().take(10) {
        crate::cli::write_stderr_line(&format!("skill-graph-mcp: {err}"));
    }
    build(discovery)
}

fn compute_tool(name: &str, args: &JsonObject) -> Result<CallToolResponse, McpError> {
    let result = match name {
        "recommend" => {
            let Some(query) = arg_str(args, "query") else {
                return Ok(tool_error("missing required argument: query"));
            };
            let (roots, diagnostics) =
                tool_roots(args.get("roots")).map_err(|e| McpError::invalid_params(e, None))?;
            for err in &diagnostics {
                crate::cli::write_stderr_line(&format!("skill-graph-mcp: {err}"));
            }
            let graph = build_graph(&roots);
            // `max` is operator/agent supplied; clamp so a huge value
            // cannot materialize an unbounded response (#144 r15).
            let (recs, degraded) = recommend_with_degradation(
                &graph,
                query,
                arg_str(args, "context").unwrap_or(""),
                arg_usize(args, "max", 3).min(64),
            );
            if degraded {
                crate::cli::write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
            }
            let names: Vec<String> = recs.iter().map(|rec| rec.skill.name.clone()).collect();
            let references = crate::engine::search::reference_page_for_skill_names(
                &graph,
                &names,
                arg_str(args, "reference_cursor"),
                arg_usize(args, "reference_limit", 128),
            )
            .map_err(|e| McpError::invalid_params(e, None))?;
            tool_result(&json!({"recommendations": recs, "references": references}))
        }
        "references" => {
            let (roots, diagnostics) =
                tool_roots(args.get("roots")).map_err(|e| McpError::invalid_params(e, None))?;
            for err in &diagnostics {
                crate::cli::write_stderr_line(&format!("skill-graph-mcp: {err}"));
            }
            let graph = build_graph(&roots);
            let cursor = arg_str(args, "cursor");
            let limit = arg_usize(args, "limit", 128);
            let skill_names: Vec<String> = args
                .get("skills")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let all_skills = args.get("all_skills").and_then(Value::as_bool) == Some(true);
            let references = if all_skills {
                if !skill_names.is_empty()
                    || args.contains_key("source")
                    || args.contains_key("markdown")
                {
                    return Ok(tool_error(
                        "all_skills cannot be combined with skills or source+markdown",
                    ));
                }
                crate::engine::search::reference_page_for_all_skills(&graph, cursor, limit)
            } else if !skill_names.is_empty() {
                if args.contains_key("source") || args.contains_key("markdown") {
                    return Ok(tool_error(
                        "provide either skills or source+markdown, not both",
                    ));
                }
                crate::engine::search::reference_page_for_skill_names(
                    &graph,
                    &skill_names,
                    cursor,
                    limit,
                )
            } else {
                let Some(source) = arg_str(args, "source") else {
                    return Ok(tool_error(
                        "references requires skills or both source and markdown",
                    ));
                };
                let Some(markdown) = arg_str(args, "markdown") else {
                    return Ok(tool_error(
                        "references requires skills or both source and markdown",
                    ));
                };
                // The source's parent becomes an extra resolution scope
                // inside `reference_page_for_document`. A client-declared
                // source must not widen the scope the operator fixed:
                // the document has to come from inside the resolved
                // roots, or the response would confirm the existence
                // of files outside them (#546).
                if !source_scope_allowed(&graph, source) {
                    return Ok(tool_error(
                        "references: the source is outside the resolved roots; \
                         the scope is fixed by the server's roots",
                    ));
                }
                crate::engine::search::reference_page_for_document(
                    &graph,
                    std::path::Path::new(source),
                    markdown,
                    cursor,
                    limit,
                )
            }
            .map_err(|e| McpError::invalid_params(e, None))?;
            tool_result(&json!({"references": references}))
        }
        "discover" => {
            let (roots, diagnostics) =
                tool_roots(args.get("roots")).map_err(|e| McpError::invalid_params(e, None))?;
            // discover needs only skill summaries + errors — skip
            // resolver::build entirely: add_mentions clones every
            // body_text and the backlinks pass is O(links), work this
            // tool would discard (#144 r15).
            let discovery = discover(&roots);
            for err in discovery.errors.iter().take(10) {
                crate::cli::write_stderr_line(&format!("skill-graph-mcp: {err}"));
            }
            // skills is capped; errors need the same bound — and take()
            // avoids cloning the whole discovery error vector before
            // truncation (a hostile corpus can produce ~1k entries).
            const MAX_DISCOVER_ERRORS: usize = 256;
            let mut errors: Vec<String> = diagnostics;
            // Reserve two slots for the truncation markers pushed below
            // so the final vector never exceeds the cap (#144 r20).
            let room = MAX_DISCOVER_ERRORS
                .saturating_sub(errors.len())
                .saturating_sub(2);
            errors.extend(discovery.errors.iter().take(room).cloned());
            if discovery.errors.len() > room {
                errors.push(format!("errors truncated at {MAX_DISCOVER_ERRORS}"));
            }
            // Take before mapping: Skill::summary clones name/description/
            // paths per skill, so mapping all ~10k discovered skills only
            // to truncate to 512 wastes the clones (#144 r20).
            let skills_truncated = discovery.skills.len() > MAX_DISCOVER_SKILLS;
            let mut output = DiscoveryOutput {
                skills: discovery
                    .skills
                    .iter()
                    .take(MAX_DISCOVER_SKILLS)
                    .map(Skill::summary)
                    .collect(),
                errors,
            };
            if skills_truncated {
                output.errors.push(format!(
                    "discover output truncated to {MAX_DISCOVER_SKILLS} skills"
                ));
            }
            tool_result(&json!(output))
        }
        "resolve" => {
            let Some(target) = arg_str(args, "target") else {
                return Ok(tool_error("missing required argument: target"));
            };
            let (roots, diagnostics) =
                tool_roots(args.get("roots")).map_err(|e| McpError::invalid_params(e, None))?;
            for err in &diagnostics {
                crate::cli::write_stderr_line(&format!("skill-graph-mcp: {err}"));
            }
            let graph = build_graph(&roots);
            let source = arg_str(args, "source").map(std::path::Path::new);
            tool_result(&json!(crate::cli::resolve_reference_or_skill(
                &graph, target, source
            )))
        }
        other => {
            return Err(McpError::invalid_params(
                format!("unknown tool: {other}"),
                None,
            ));
        }
    };
    Ok(result)
}

/// Entry point for `skill-graph mcp`. Runs the stdio server until the
/// client disconnects or stdin closes.
pub fn run() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    runtime.block_on(async {
        // AsyncRwTransport gives the inbound line cap E08 requires —
        // plain stdio() has no bound below rmcp's 16 MiB default.
        let transport = rmcp::transport::async_rw::AsyncRwTransport::new_server(
            tokio::io::stdin(),
            tokio::io::stdout(),
        )
        .with_max_line_length(MAX_MCP_LINE_BYTES);
        let server = SkillGraphMcp::new()
            .serve(transport)
            .await
            .map_err(|e| format!("mcp serve: {e}"))?;
        let _ = server.waiting().await;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #225 E09: every tool response path shares the serialized-size
    /// budget — an oversized result is an explicit tool error, never
    /// an unbounded payload.
    #[test]
    fn tool_result_rejects_oversized_payload() {
        let huge = json!({"blob": "x".repeat(MAX_TOOL_RESULT_BYTES)});
        let rmcp::model::CallToolResponse::Complete(result) = tool_result(&huge) else {
            panic!("expected complete call tool result");
        };
        assert_eq!(result.is_error, Some(true));
        // A normal result still succeeds with structured content.
        let rmcp::model::CallToolResponse::Complete(result) = tool_result(&json!({"skills": []}))
        else {
            panic!("expected complete call tool result");
        };
        assert_ne!(result.is_error, Some(true));
        assert!(result.structured_content.is_some());
    }
}
