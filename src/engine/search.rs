use crate::engine::model::{
    LinkKind, LoadRecommendation, LoadRecommendationKind, Recommendation, ReferencePage,
    ReferenceSourceKind, Skill, SkillLink,
};
use crate::engine::resolver::Graph;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Evidence {
    direct: f64,
    weak: f64,
    necessity: f64,
    // Hit terms as indices into `query_terms` (name/description hits)
    // and `context_terms` (context hits): storing the term strings
    // themselves would retain up to ~3xMAX_RECOMMEND_TERMS cloned
    // Strings per signal skill simultaneously (#144 r17). Document
    // frequency is attached later, computed just for the union of hit
    // terms rather than every query term.
    name_hits: Vec<u32>,
    description_hits: Vec<u32>,
    context_hits: Vec<u32>,
    reasons: Vec<String>,
}

impl Evidence {
    fn empty() -> Self {
        Evidence {
            direct: 0.0,
            weak: 0.0,
            necessity: 0.0,
            name_hits: Vec::new(),
            description_hits: Vec::new(),
            context_hits: Vec::new(),
            reasons: Vec::new(),
        }
    }
}

// Agent-controlled input (hook stdin, --query-stdin, MCP args) must not
// turn term extraction into unbounded work: cap raw text and unique terms.
const MAX_RECOMMEND_INPUT_CHARS: usize = 32 * 1024;
const MAX_RECOMMEND_TERMS: usize = 1024;

/// Global term×byte work budget for the matching/admission phase.
/// Input caps bound query size and corpus size independently, but
/// skills × terms × field_bytes can still reach hundreds of GB of
/// substring scans before admission or the body budget is reached.
/// Past this budget later skills are skipped in deterministic index
/// order, uncomputed df terms count as non-rare, and glossary
/// expansion is skipped corpus-wide — under-admission on absurd
/// inputs beats a hang (#144 round-10).
const MAX_MATCH_TERM_WORK: usize = 1024 * 1024 * 1024;

/// Notice text for [`recommend_with_degradation`]'s budget flag. The
/// engine stays silent (#347); CLI/hook/MCP callers emit this verbatim
/// so the user-facing message is unchanged.
pub const MATCH_WORK_BUDGET_NOTICE: &str =
    "skill-graph: match work budget exhausted; remaining skills skipped";

const CONTEXT_LABEL: &str = "context:";

/// Real prompt submissions are a single string; an embedded `Context:`
/// section is supporting context, not additional query evidence. Splitting
/// it here keeps `recommend(prompt, "")` equivalent to the structured
/// `recommend(query, context)` path used by eval and MCP callers.
fn split_embedded_context(input: &str) -> (String, String) {
    // #422: bound materialization at the recommend input cap — the
    // downstream take(MAX_RECOMMEND_INPUT_CHARS) makes anything beyond
    // it dead weight, so never copy the full tail of a huge stdin/MCP
    // payload. chars().take() scans only the kept prefix.
    let mut offset = 0;
    for line in input.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed
            .get(..CONTEXT_LABEL.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(CONTEXT_LABEL))
        {
            let lead = line.len() - trimmed.len();
            let mut context: String = line[lead + CONTEXT_LABEL.len()..]
                .chars()
                .take(MAX_RECOMMEND_INPUT_CHARS)
                .collect();
            context.extend(
                input[offset + line.len()..]
                    .chars()
                    .take(MAX_RECOMMEND_INPUT_CHARS),
            );
            let query: String = input[..offset]
                .chars()
                .take(MAX_RECOMMEND_INPUT_CHARS)
                .collect();
            return (query, context);
        }
        offset += line.len();
    }
    (
        input.chars().take(MAX_RECOMMEND_INPUT_CHARS).collect(),
        String::new(),
    )
}

pub fn recommend(graph: &Graph, query: &str, context: &str, max: usize) -> Vec<Recommendation> {
    recommend_with_degradation(graph, query, context, max).0
}

/// Return every authored Markdown edge from the named source documents.
/// Name collisions deliberately include every installed origin; callers
/// with an exact source path should use `reference_page_for_document`.
pub fn reference_page_for_skill_names(
    graph: &Graph,
    names: &[String],
    cursor: Option<&str>,
    limit: usize,
) -> Result<ReferencePage, String> {
    let wanted: HashSet<&str> = names.iter().map(String::as_str).collect();
    let selected: Vec<&Skill> = graph
        .skills
        .iter()
        .filter(|skill| wanted.contains(skill.name.as_str()))
        .collect();

    // Skill metadata parsing intentionally rejects SKILL.md files above
    // 1 MiB. Direct links remain part of the independent reference
    // contract, so re-read those sources under the same root-pinned,
    // no-follow boundary with the larger 16 MiB reference-scan bound.
    // Fail explicitly if a selected source cannot be fully scanned; do
    // not return an apparently complete empty page for an unread source.
    const MAX_REFERENCE_SOURCE_SET_BYTES: usize = 64 * 1024 * 1024;
    let mut oversized_sources = HashMap::<PathBuf, (String, String)>::new();
    let mut extra_bytes = 0usize;
    for skill in &selected {
        if !skill
            .parse_error
            .as_deref()
            .is_some_and(|error| error.starts_with("SKILL.md exceeds "))
        {
            continue;
        }
        let bytes = crate::engine::parser::read_bounded_file_under(
            &skill.root,
            &skill.path,
            crate::engine::parser::MAX_REFERENCE_SOURCE_BYTES,
        )
        .ok_or_else(|| {
            format!(
                "reference scan incomplete for {}: source is unreadable or exceeds the 16 MiB safety bound",
                skill.path.display()
            )
        })?;
        extra_bytes = extra_bytes.saturating_add(bytes.len());
        if extra_bytes > MAX_REFERENCE_SOURCE_SET_BYTES {
            return Err(
                "reference scan incomplete: oversized selected sources exceed the 64 MiB aggregate safety bound"
                    .to_string(),
            );
        }
        let text = String::from_utf8_lossy(&bytes);
        let body = crate::engine::parser::markdown_body_without_frontmatter(&text).to_string();
        let digest = crate::engine::parser::hex_digest(&bytes);
        oversized_sources.insert(skill.path.clone(), (digest, body));
    }

    let mut sources = Vec::with_capacity(selected.len());
    for skill in selected {
        let (digest, text) = if let Some((digest, body)) = oversized_sources.get(&skill.path) {
            (digest.as_str(), body.as_str())
        } else {
            (skill.digest.as_str(), skill.body_text.as_str())
        };
        sources.push(crate::engine::parser::MarkdownSource {
            source: skill.path.display().to_string(),
            digest,
            kind: ReferenceSourceKind::Skill,
            text,
        });
    }
    crate::engine::parser::reference_page_with_aliases(
        &sources,
        &graph.roots,
        &graph.upstream_aliases,
        cursor,
        limit,
    )
}

/// Return the complete known direct-link graph for every discovered skill
/// source. The result stays paged; ordinary documents are added only when
/// the caller supplies their already-read Markdown through
/// `reference_page_for_document`.
pub fn reference_page_for_all_skills(
    graph: &Graph,
    cursor: Option<&str>,
    limit: usize,
) -> Result<ReferencePage, String> {
    let names: Vec<String> = graph
        .skills
        .iter()
        .map(|skill| skill.name.clone())
        .collect();
    reference_page_for_skill_names(graph, &names, cursor, limit)
}

/// Parse text already returned by a caller's authorized read operation.
/// The file is never reopened. Its parent is the narrowest additional
/// local-resolution scope, combined with the graph's configured roots.
pub fn reference_page_for_document(
    graph: &Graph,
    source: &Path,
    markdown: &str,
    cursor: Option<&str>,
    limit: usize,
) -> Result<ReferencePage, String> {
    let digest = crate::engine::parser::hex_digest(markdown.as_bytes());
    let source_path = if source.is_absolute() {
        source.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| Path::new(".").to_path_buf())
            .join(source)
    };
    let source_path = crate::engine::resolver::normalize_path(&source_path);
    let source_id = source_path.display().to_string();
    let input = [crate::engine::parser::MarkdownSource {
        source: source_id,
        digest: &digest,
        kind: ReferenceSourceKind::Document,
        text: markdown,
    }];
    let mut roots = graph.roots.clone();
    if let Some(parent) = source_path.parent() {
        roots.push(parent.to_path_buf());
    }
    crate::engine::parser::reference_page_with_aliases(
        &input,
        &roots,
        &graph.upstream_aliases,
        cursor,
        limit,
    )
}

/// [`recommend`] plus a degradation flag: `true` when the match-work
/// budget was exhausted and later skills were skipped (#347). The
/// engine performs no I/O for this signal — callers that own a
/// user-facing channel (CLI, hook, MCP) decide how to surface it.
pub fn recommend_with_degradation(
    graph: &Graph,
    query: &str,
    context: &str,
    max: usize,
) -> (Vec<Recommendation>, bool) {
    let Some(input) = prepare_input(query, context) else {
        return (Vec::new(), false);
    };
    let texts = corpus_texts(graph);
    let candidates = representative_candidates(graph);
    // "Rare term" bound for admission: a term stays specific evidence while
    // it appears in at most ~10% of distinct skill names, with a floor of 2.
    // The floor keeps a single same-domain addition from flipping admission
    // (the df==1 -> 2 failure reported in #170); the relative cap keeps the
    // bound meaningful as the corpus grows. Ranking is unaffected — scores
    // never consulted df, so rarer terms are not promoted, only gated.
    let df_bound = (candidates.len() / 10).max(2);

    let mut infos: Vec<Option<Evidence>> = Vec::new();
    infos.resize_with(graph.skills.len(), || None);
    // Global term×byte work budget shared by the matching pass and the
    // document-frequency pass: input caps bound query size and corpus
    // size independently, but skills × terms × field_bytes can still
    // reach hundreds of GB of substring scans before admission or the
    // body budget is reached. Past this budget later skills are skipped
    // in deterministic index order, uncomputed df terms count as
    // non-rare, and glossary expansion is skipped corpus-wide —
    // under-admission on absurd inputs beats a hang (#144 round-10).
    let mut match_work = 0usize;
    let mut match_budget_exhausted = false;
    for (index, skill) in graph.skills.iter().enumerate() {
        if skill.parse_error.is_some() {
            continue;
        }
        // Charge this skill's estimated scan cost before matching
        // anything. Skills past the budget keep `infos[index] = None`,
        // so direct admission is skipped — deterministic index order,
        // same degrade direction as the body budget. Explicit `requires`
        // propagation below can still admit such a skill structurally
        // (bounded link iteration only).
        let work = estimate_skill_work(
            skill,
            &texts.names[index],
            &texts.descriptions[index],
            &input,
        );
        match_work = match_work.saturating_add(work);
        if match_work > MAX_MATCH_TERM_WORK {
            match_budget_exhausted = true;
            // An exact name match is the strongest possible signal and
            // must not be silently dropped by budget exhaustion: admit
            // it with minimal evidence instead of scanning fields. Only
            // skills whose whole name equals the query qualify, so the
            // number of exemptions is bounded by duplicate-name copies.
            if !input.query.is_empty() && texts.names[index] == input.query {
                infos[index] = Some(Evidence {
                    direct: 20.0,
                    reasons: vec!["exact name match".to_string()],
                    ..Evidence::empty()
                });
            }
            continue;
        }
        infos[index] = score_skill_fields(
            skill,
            &texts.names[index],
            &texts.descriptions[index],
            &texts.descriptions_base[index],
            &input,
        );
    }

    // Document frequency is needed only for admission decisions on terms
    // that actually hit a field; computing it for every query term would
    // scan the corpus once per term even when nothing matches.
    let hit_terms = hit_terms(&infos, &input);
    let hit_sources = hit_sources(&infos, &input);
    // Cluster admission (#319) tests rarity of each hit term's provenance
    // SOURCE, which may never appear in any name/description itself —
    // e.g. query "params" expands to aliases "parameter"/"arguments" that
    // hit while "params" does not (#342). Compute df for the sources of
    // hit query terms too, under the same match_work budget; sources of
    // terms that never hit stay uncomputed and keep the conservative
    // usize::MAX (non-rare) default. Context-term hits need no source df:
    // context admission never consults rarity.
    let (document_frequency, df_exhausted) = document_frequency(
        graph,
        &candidates,
        &texts.names,
        &texts.descriptions,
        hit_terms.iter().copied().chain(hit_sources.iter().copied()),
        &mut match_work,
    );
    // df-pass budget exhaustion degrades admission silently (dropped
    // terms count as non-rare) — surface it like a skipped skill (#427).
    match_budget_exhausted |= df_exhausted;

    let ctx = AdmissionContext {
        query_terms: &input.query_terms,
        context_terms: &input.context_terms,
        query_sources: &input.query_sources,
        context_sources: &input.context_sources,
        document_frequency: &document_frequency,
        df_bound,
    };
    let mut admission = admit_skills(graph, &texts.names, &input.query, &infos, &ctx);
    propagate_requires(
        graph,
        &admission.seeds,
        &mut admission.admitted,
        &mut infos,
        &mut admission.direct_flags,
        &ctx,
    );
    score_bodies(graph, &admission.admitted, &mut infos, &input);
    (
        emit_recommendations(graph, &mut infos, &admission.admitted, max),
        match_budget_exhausted,
    )
}

/// Per-loaded-skill injection cap for skill-load recommendations
/// (#480 / ADR-0008): dependency, reference, conditional, and related
/// candidates share this bound.
pub const MAX_LOAD_RECOMMENDATIONS: usize = 8;
/// Related candidates are the weakest class — keep them few so they
/// never crowd out evidence-backed classes within the shared cap.
const MAX_RELATED_RECOMMENDATIONS: usize = 2;

/// First parse-clean copy of `name`, matching `declared_dependencies`
/// semantics (#418).
fn first_readable_copy(graph: &Graph, name: &str) -> Option<usize> {
    graph
        .by_name
        .get(name)?
        .iter()
        .copied()
        .find(|&i| graph.skills[i].parse_error.is_none())
}

/// Concrete target a skill-load link resolves to. A path-resolved
/// reference names one concrete copy: when that copy is unusable the
/// reference abstains rather than silently retargeting to a different
/// install. Name-resolved links (Requires/Mention) use the first
/// readable copy, matching `declared_dependencies` semantics (#418).
fn load_link_target(graph: &Graph, link: &SkillLink) -> Option<usize> {
    if let Some(path) = &link.resolved_path {
        return graph.by_path.get(path).copied();
    }
    first_readable_copy(graph, link.resolved_name.as_ref()?)
}

fn load_rec(graph: &Graph, index: usize, kind: LoadRecommendationKind) -> LoadRecommendation {
    let skill = &graph.skills[index];
    LoadRecommendation {
        name: skill.name.clone(),
        digest: skill.digest.clone(),
        path: skill.path.clone(),
        kind,
    }
}

/// Skill-load recommendation candidates for `skill_name` (#480 /
/// ADR-0008). Three supplemental skill-candidate classes share one
/// deterministic pass; direct Markdown edges use ReferencePage:
///
/// - `Dependency`: resolved `requires` links — always surfaced, and
///   the only class allowed to be called a declared dependency.
/// - `Conditional`: mention-derived candidates, kept only when the
///   session task signal independently admits them via `recommend()`.
/// - `Related`: remaining `recommend()` admissions under the same
///   signal, capped at [`MAX_RELATED_RECOMMENDATIONS`].
///
/// `session_ctx` is the session's already-surfaced skill names (names
/// only, never prompt text). An empty signal still yields dependencies
/// while conditional and related candidates abstain. Direct references
/// are delivered independently by `reference_page_for_skill_names`.
/// Returns
/// (recommendations, degraded); `degraded` mirrors
/// [`recommend_with_degradation`]'s match-work budget flag.
pub fn load_recommendations(
    graph: &Graph,
    skill_name: &str,
    session_ctx: &str,
) -> (Vec<LoadRecommendation>, bool) {
    // Link-derived candidates keyed by target name; a name keeps the
    // strongest class that referenced it (enum order is strongest
    // first). `related` is never link-derived and is added below.
    let mut link_candidates: HashMap<String, (LoadRecommendationKind, usize)> = HashMap::new();
    for skill in graph.skills.iter().filter(|s| s.name == skill_name) {
        for link in &skill.links {
            let kind = match link.kind {
                LinkKind::Requires => LoadRecommendationKind::Dependency,
                // Standard Markdown edges are delivered through the
                // separate complete reference page; they are not a
                // name-resolved/capped skill candidate class.
                LinkKind::Markdown => continue,
                LinkKind::Mention => LoadRecommendationKind::Conditional,
                LinkKind::External => continue,
            };
            let Some(name) = &link.resolved_name else {
                continue;
            };
            if name == skill_name {
                continue;
            }
            let Some(index) = load_link_target(graph, link) else {
                continue;
            };
            if graph.skills[index].parse_error.is_some() {
                continue;
            }
            link_candidates
                .entry(name.clone())
                .and_modify(|e| {
                    if kind < e.0 {
                        *e = (kind, index);
                    }
                })
                .or_insert((kind, index));
        }
    }

    let mut out: Vec<LoadRecommendation> = Vec::new();
    let mut selected: HashSet<String> = HashSet::new();
    let mut degraded = false;

    // Dependency class: declared requires, ordered by the
    // session-aware ranking exactly as the pre-#480 hook did (v1.0.0
    // spec §3) — reorder only, membership is the declared set.
    let mut deps: Vec<LoadRecommendation> = link_candidates
        .iter()
        .filter(|(_, (kind, _))| *kind == LoadRecommendationKind::Dependency)
        .map(|(_, (_, index))| load_rec(graph, *index, LoadRecommendationKind::Dependency))
        .collect();
    deps.sort_by(|a, b| a.name.cmp(&b.name));
    if !session_ctx.is_empty() && deps.len() > 1 {
        // Full admission set is required: rank positions order every
        // declared dep, including ones past any output cap. Work is
        // already bounded by the match-work budget inside
        // recommend_with_degradation (#496).
        let (ranked, d) = recommend_with_degradation(graph, skill_name, session_ctx, usize::MAX);
        degraded |= d;
        let mut rank: HashMap<&str, usize> = HashMap::new();
        for (i, rec) in ranked.iter().enumerate() {
            rank.entry(rec.skill.name.as_str()).or_insert(i);
        }
        deps.sort_by_key(|d| rank.get(d.name.as_str()).copied().unwrap_or(usize::MAX));
    }
    for rec in deps {
        selected.insert(rec.name.clone());
        out.push(rec);
    }

    // Session-signal admissions drive both remaining classes. The
    // signal is the set of skill names prompt mode already surfaced —
    // the only task evidence the non-persistence contract allows.
    let mut admitted_rank: HashMap<String, usize> = HashMap::new();
    let mut signal_names: HashSet<String> = HashSet::new();
    if !session_ctx.is_empty() {
        for name in session_ctx.split_whitespace() {
            signal_names.insert(name.to_string());
        }
        // Same rationale as the dependency ranking above: admitted_rank
        // must cover every admission so conditional/related ordering is
        // total; the match-work budget bounds the scan (#496).
        let (ranked, d) = recommend_with_degradation(graph, session_ctx, "", usize::MAX);
        degraded |= d;
        for (i, rec) in ranked.iter().enumerate() {
            admitted_rank.entry(rec.skill.name.clone()).or_insert(i);
        }
        // Conditional class: mention-derived candidates the signal
        // independently admits, in ranking order.
        let mut conditional: Vec<LoadRecommendation> = link_candidates
            .iter()
            .filter(|(name, (kind, _))| {
                *kind == LoadRecommendationKind::Conditional && admitted_rank.contains_key(*name)
            })
            .map(|(_, (_, index))| load_rec(graph, *index, LoadRecommendationKind::Conditional))
            .collect();
        conditional.sort_by_key(|r| admitted_rank[&r.name]);
        for rec in conditional {
            selected.insert(rec.name.clone());
            out.push(rec);
        }
        // Related class: remaining signal admissions, excluding the
        // loaded skill, already-selected candidates, and the signal's
        // own names (already surfaced by prompt mode).
        let mut related: Vec<LoadRecommendation> = ranked
            .iter()
            .filter(|rec| {
                rec.skill.name != skill_name
                    && !signal_names.contains(&rec.skill.name)
                    && !selected.contains(&rec.skill.name)
            })
            .filter_map(|rec| {
                let index = first_readable_copy(graph, &rec.skill.name)?;
                Some(load_rec(graph, index, LoadRecommendationKind::Related))
            })
            .take(MAX_RELATED_RECOMMENDATIONS)
            .collect();
        related.sort_by_key(|r| admitted_rank[&r.name]);
        for rec in related {
            selected.insert(rec.name.clone());
            out.push(rec);
        }
    }

    out.truncate(MAX_LOAD_RECOMMENDATIONS);
    (out, degraded)
}

/// Bounded, normalized query/context with extracted terms. Terms carry a
/// provenance source: glossary expansions share the CJK substring they
/// were derived from, so admission can tell independent evidence from one
/// substring's bigram+gloss cluster (#78).
struct PreparedInput {
    query: String,
    context: String,
    query_terms: Vec<String>,
    context_terms: Vec<String>,
    query_sources: HashMap<String, Rc<str>>,
    context_sources: HashMap<String, Rc<str>>,
    // Exact needle bytes for the per-term preprocessing charge: CJK
    // bigrams and glossary terms are NOT substrings of the query, so
    // query.len() undercounts them (#144 r16).
    query_term_bytes: usize,
    context_term_bytes: usize,
    // field_score's whitespace-free whole-query bonus costs O(field
    // bytes) per scored field — name once for `query`, description once
    // for `query` and once for `context` — not O(query length). The
    // per-link whole-query scans are already covered by `link_bytes`.
    query_whole: bool,
    context_whole: bool,
}

fn prepare_input(query: &str, context: &str) -> Option<PreparedInput> {
    let (query_text, embedded_context) = split_embedded_context(query);
    // Same bound before concatenation (#422): the caller-supplied
    // context param is external input of unbounded length.
    let context_input = if embedded_context.is_empty() {
        context.chars().take(MAX_RECOMMEND_INPUT_CHARS).collect()
    } else {
        let mut combined = embedded_context;
        combined.push('\n');
        combined.extend(context.chars().take(MAX_RECOMMEND_INPUT_CHARS));
        combined
    };
    let query = query_text
        .trim()
        .chars()
        .take(MAX_RECOMMEND_INPUT_CHARS)
        .collect::<String>()
        .to_lowercase();
    let context = context_input
        .trim()
        .chars()
        .take(MAX_RECOMMEND_INPUT_CHARS)
        .collect::<String>()
        .to_lowercase();
    if query.is_empty() && context.is_empty() {
        return None;
    }

    let query_tagged = terms_tagged(&query, true);
    let query_tagged: Vec<(String, Rc<str>)> =
        query_tagged.into_iter().take(MAX_RECOMMEND_TERMS).collect();
    let query_terms: Vec<String> = query_tagged.iter().map(|(t, _)| t.clone()).collect();
    let query_sources = term_sources(&query_tagged);
    // Context terms carry provenance too: a single CJK run's bigram
    // cluster must not satisfy context admission by itself, same rule
    // as description admission (#144 round-10).
    let context_tagged: Vec<(String, Rc<str>)> = terms_tagged(&context, false)
        .into_iter()
        .take(MAX_RECOMMEND_TERMS)
        .collect();
    let context_terms: Vec<String> = context_tagged.iter().map(|(t, _)| t.clone()).collect();
    let context_sources = term_sources(&context_tagged);
    Some(PreparedInput {
        query_whole: !query.contains(char::is_whitespace),
        context_whole: !context.contains(char::is_whitespace),
        query_term_bytes: query_terms.iter().map(|t| t.len()).sum(),
        context_term_bytes: context_terms.iter().map(|t| t.len()).sum(),
        query,
        context,
        query_terms,
        context_terms,
        query_sources,
        context_sources,
    })
}

/// Lowercased per-skill text copies retained for one recommend() call.
/// Three copies (names, base descriptions, expanded descriptions) cost
/// ~3x corpus description bytes, worst ~150MB on a max corpus. They are
/// outside every documented work budget but bounded by discovery caps;
/// this dominates small-query latency on max corpora (#144 r17).
struct CorpusTexts {
    names: Vec<String>,
    /// Unexpanded description text: context-level admission counts hits
    /// here only, so glossary expansion cannot inflate the weakest signal
    /// (#78).
    descriptions_base: Vec<String>,
    /// Glossary-expanded descriptions (base copies when the expansion
    /// work estimate exceeds the match budget).
    descriptions: Vec<String>,
}

fn corpus_texts(graph: &Graph) -> CorpusTexts {
    let names: Vec<String> = graph
        .skills
        .iter()
        .map(|skill| skill.name.to_lowercase())
        .collect();
    let descriptions_base: Vec<String> = graph
        .skills
        .iter()
        .map(|skill| {
            let mut text = skill.description.to_lowercase();
            for keyword in &skill.keywords {
                text.push(' ');
                text.push_str(&keyword.to_lowercase());
            }
            text
        })
        .collect();
    // Glossary expansion costs ~|GLOSS| substring scans per CJK-containing
    // description; on a max-size corpus that alone can dwarf the match
    // budget. Estimate first and degrade uniformly (literal text only)
    // rather than hanging or expanding an arbitrary prefix.
    let descriptions: Vec<String> = {
        // gloss_terms scans every GLOSS key for ANY non-ASCII text
        // (its fast path is is_ascii, not is_cjk) — count all of it.
        let cjk_work: usize = descriptions_base
            .iter()
            .filter(|d| !d.is_ascii())
            .map(|d| d.len().saturating_mul(GLOSS.len()))
            .fold(0usize, usize::saturating_add);
        if cjk_work <= MAX_MATCH_TERM_WORK {
            descriptions_base.iter().map(|d| expand_gloss(d)).collect()
        } else {
            descriptions_base.clone()
        }
    };
    CorpusTexts {
        names,
        descriptions_base,
        descriptions,
    }
}

/// Recommendation identity is the skill name: duplicate installs of the
/// same skill across roots collapse to one candidate. The representative
/// is the first copy without a parse error (discovery order is
/// deterministic).
fn representative_candidates(graph: &Graph) -> Vec<usize> {
    let mut rep_of_name: HashMap<&str, usize> = HashMap::new();
    for (index, skill) in graph.skills.iter().enumerate() {
        let replace = match rep_of_name.get(skill.name.as_str()) {
            None => true,
            Some(&prev) => graph.skills[prev].parse_error.is_some() && skill.parse_error.is_none(),
        };
        if replace {
            rep_of_name.insert(skill.name.as_str(), index);
        }
    }
    let mut candidates: Vec<usize> = rep_of_name.values().copied().collect();
    candidates.sort_unstable();
    candidates
}

/// Estimated term×byte scan cost for one skill, charged against
/// MAX_MATCH_TERM_WORK before any of its fields are matched. Name and
/// description are scanned once per query term and once per context term
/// for scoring AND again for the hit lists, and every link target is
/// matched against the whole query. `name`/`description` must be the
/// lowered corpus copies.
fn estimate_skill_work(
    skill: &Skill,
    name: &str,
    description: &str,
    input: &PreparedInput,
) -> usize {
    let scan_terms = input.query_terms.len() + input.context_terms.len();
    let link_bytes: usize = skill.links.iter().map(|l| l.target.len()).sum();
    // Whole-query matches are O(field bytes) needle work per call
    // and are NOT covered by the per-term charge: field_score runs
    // a whitespace-free `term_matches(field, query)` bonus on the
    // name and description fields, plus one on the description for
    // `context`. Per-link whole-query scans cost O(target bytes) =
    // `link_bytes`, already counted.
    let desc_len = description.len();
    let whole_query_work = (if input.query_whole {
        name.len() + desc_len
    } else {
        0
    })
    .saturating_add(if input.context_whole { desc_len } else { 0 });
    // Every term_matches/matches_query call builds a Two-Way
    // searcher over its needle — O(needle len) preprocessing per
    // call ON TOP of the O(field) scan. Per skill the main loop
    // issues ~4 query-term and ~2 context-term matches plus one
    // whole-query bonus per whitespace-free field_score call, and
    // matches_query once per link target (#144 r15).
    let preprocess_work = skill
        .links
        .len()
        .saturating_mul(input.query.len())
        .saturating_add(input.query_term_bytes.saturating_mul(4))
        .saturating_add(input.context_term_bytes.saturating_mul(2))
        .saturating_add(if input.query_whole {
            input.query.len().saturating_mul(2)
        } else {
            0
        })
        .saturating_add(if input.context_whole {
            input.context.len()
        } else {
            0
        });
    // matches_query lowercases non-lowercase-ASCII targets before
    // scanning — the allocation and the scan of the lowered text
    // can each reach ~3x target.len() (#144 r16).
    scan_terms
        .saturating_mul(2)
        .saturating_mul(name.len() + description.len())
        .saturating_add(link_bytes.saturating_mul(3))
        .saturating_add(whole_query_work)
        .saturating_add(preprocess_work)
}

/// Direct/weak field scoring for one in-budget skill, plus hit
/// collection. Body text is scored only for admitted skills after
/// admission (see [`score_bodies`]) — body fields can be ~1 MiB each,
/// so scanning them for every corpus skill would make recommend()
/// quadratic in corpus size. Body evidence can rank an admitted skill
/// but never admit one.
///
/// Returns stored `Evidence` only for skills carrying signal:
/// direct or weak score > 0 covers every hit (each hit field is a
/// subset of a scored field), and skills with no signal can never be
/// admitted or ranked — requires-admitted targets get a zeroed
/// Evidence on demand in [`propagate_requires`]. This keeps per-skill
/// hit and reason vectors from being retained for the whole corpus.
fn score_skill_fields(
    skill: &Skill,
    name_lower: &str,
    description_lower: &str,
    description_base_lower: &str,
    input: &PreparedInput,
) -> Option<Evidence> {
    let mut direct_reasons = Vec::new();
    let mut weak_reasons = Vec::new();

    // Direct applicability evidence: the skill's own name/description.
    let direct = field_score(
        &input.query,
        &input.query_terms,
        name_lower,
        20.0,
        "name",
        &mut direct_reasons,
        input.query_whole,
    ) + field_score(
        &input.query,
        &input.query_terms,
        description_lower,
        8.0,
        "description",
        &mut direct_reasons,
        input.query_whole,
    ) + field_score(
        &input.context,
        &input.context_terms,
        description_lower,
        4.0,
        "context+description",
        &mut direct_reasons,
        input.context_whole,
    );

    // Weak relatedness evidence: link targets here; body text is
    // scored only for admitted skills after admission.
    let mut weak = 0.0;
    for link in &skill.links {
        match link.kind {
            LinkKind::Requires | LinkKind::Markdown
                if matches_query(&input.query, &link.target) =>
            {
                weak += if link.kind == LinkKind::Requires {
                    3.0
                } else {
                    1.0
                };
                if weak_reasons.len() < MAX_REASONS_PER_SKILL {
                    weak_reasons.push(format!(
                        "{:?} link target: {}",
                        link.kind,
                        target_tag(&link.target)
                    ));
                }
            }
            LinkKind::Mention if matches_query(&input.query, &link.target) => {
                weak += 1.0;
                if weak_reasons.len() < MAX_REASONS_PER_SKILL {
                    weak_reasons.push(format!("mention: {}", target_tag(&link.target)));
                }
            }
            _ => {}
        }
    }

    let mut reasons = direct_reasons;
    reasons.extend(weak_reasons);
    reasons.sort();
    reasons.dedup();
    // Cap BEFORE Evidence storage (#421): direct+weak reasons are
    // each bounded at MAX_REASONS_PER_SKILL, so the naive concat
    // could store ~2× the documented per-skill bound and leave no
    // room for body-score reasons appended later — field_score only
    // pushes while len < MAX, so a full vec silently drops the
    // explanation for non-zero body score. Reserve headroom for the
    // body pass; requires-propagation reasons are appended at output
    // and share the same bound there.
    reasons.truncate(MAX_REASONS_PER_SKILL - BODY_REASON_RESERVE);

    let name_hits = input
        .query_terms
        .iter()
        .enumerate()
        .filter(|(_, term)| term_matches(name_lower, term))
        .map(|(i, _)| i as u32)
        .collect::<Vec<_>>();
    let description_hits = input
        .query_terms
        .iter()
        .enumerate()
        .filter(|(_, term)| term_matches(description_lower, term))
        .map(|(i, _)| i as u32)
        .collect::<Vec<_>>();
    let context_hits = input
        .context_terms
        .iter()
        .enumerate()
        .filter(|(_, term)| term_matches(description_base_lower, term))
        .map(|(i, _)| i as u32)
        .collect::<Vec<_>>();

    if direct > 0.0 || weak > 0.0 {
        Some(Evidence {
            direct,
            weak,
            necessity: 0.0,
            name_hits,
            description_hits,
            context_hits,
            reasons,
        })
    } else {
        None
    }
}

/// Union of hit terms across stored Evidence: document frequency is
/// computed only for terms that actually hit a field.
fn hit_terms<'a>(infos: &[Option<Evidence>], input: &'a PreparedInput) -> Vec<&'a str> {
    infos
        .iter()
        .flatten()
        .flat_map(|info| {
            info.name_hits
                .iter()
                .chain(&info.description_hits)
                .map(|&i| input.query_terms[i as usize].as_str())
                .chain(
                    info.context_hits
                        .iter()
                        .map(|&i| input.context_terms[i as usize].as_str()),
                )
        })
        .collect()
}

/// Provenance sources of hit QUERY terms (name/description hits only):
/// cluster admission (#319) tests source rarity, and a source may never
/// appear in any name/description itself — e.g. query "params" expands
/// to aliases "parameter"/"arguments" that hit while "params" does not
/// (#342). Context-term hits need no source df: context admission never
/// consults rarity.
fn hit_sources<'a>(infos: &[Option<Evidence>], input: &'a PreparedInput) -> Vec<&'a str> {
    infos
        .iter()
        .flatten()
        .flat_map(|info| {
            info.name_hits
                .iter()
                .chain(&info.description_hits)
                .filter_map(|&i| {
                    input
                        .query_sources
                        .get(input.query_terms[i as usize].as_str())
                        .map(|s| &**s)
                })
        })
        .collect()
}

/// Shared inputs for the admission decision: term lists, provenance
/// sources, document frequencies, and the corpus-relative rarity bound.
struct AdmissionContext<'a> {
    query_terms: &'a [String],
    context_terms: &'a [String],
    query_sources: &'a HashMap<String, Rc<str>>,
    context_sources: &'a HashMap<String, Rc<str>>,
    document_frequency: &'a HashMap<String, usize>,
    df_bound: usize,
}

/// Result of the direct-admission pass.
struct Admission {
    /// Admitted skill indexes → propagated-reason lists (filled by
    /// [`propagate_requires`] and [`emit_recommendations`]).
    admitted: HashMap<usize, Vec<String>>,
    /// Directly admitted indexes, in scan order.
    seeds: Vec<usize>,
    /// Lazily-cached [`directly_admitted`] verdict per skill;
    /// `None` = not yet evaluated. Exact-name admissions are recorded
    /// as `Some(true)` in [`admit_skills`] itself (#345).
    direct_flags: Vec<Option<bool>>,
}

/// Structural admission pass. Admission rules:
/// - a name hit admits when it is specific enough (multiple name terms or a
///   single low-df term of meaningful length);
/// - description hits admit when at least two independent query terms match
///   and at least one is low-df, so generic words in broad descriptions do
///   not admit by themselves; a single ASCII hit admits when the term is
///   unique to that skill (df == 1) and meaningful-length (#319); hits
///   from one curated English synonym cluster (>=2 distinct terms, rare
///   ASCII source) also admit (#319);
/// - at least two independent context-term hits in the description admit;
/// - an explicit `requires` declaration admits its dependency when the
///   declaring skill is admitted (necessity, one hop only);
/// - Markdown links, mentions, body text, and backlinks never admit.
fn admit_skills(
    graph: &Graph,
    names: &[String],
    query: &str,
    infos: &[Option<Evidence>],
    ctx: &AdmissionContext,
) -> Admission {
    let mut admitted: HashMap<usize, Vec<String>> = HashMap::new();
    let mut seeds = Vec::new();
    // Cache the directly_admitted verdict per skill: requires propagation
    // below re-checks it per (seed, link, copy) triple, and recomputing
    // builds two HashSets over up to ~1k hit terms each time (#144 r17).
    // `None` = not yet evaluated; resolved lazily on first
    // requires-target use. Exact-name admissions are recorded as
    // `Some(true)` in the admission loop itself (#345).
    let mut direct_flags: Vec<Option<bool>> = vec![None; infos.len()];
    for (index, info) in infos.iter().enumerate() {
        // An exact name match is the strongest possible signal and admits
        // even names too short to survive term extraction (e.g. a 1-char
        // ASCII name produces no query terms at all). Parse-error skills
        // never admit on ANY path — otherwise a malformed skill could
        // still seed requires-propagation (#144 r13).
        let exact_name =
            !query.is_empty() && graph.skills[index].parse_error.is_none() && names[index] == query;
        let direct = !exact_name
            && info.as_ref().is_some_and(|info| {
                let d = directly_admitted(info, ctx);
                direct_flags[index] = Some(d);
                d
            });
        if exact_name || direct {
            if exact_name {
                // Exact-name admission IS a seed admission: record it so
                // requires propagation below does not recompute
                // directly_admitted on this skill's Evidence and hand
                // an exact-name seed the necessity bump a directly
                // admitted seed would not get (#345). The recomputation
                // disagrees with the admission verdict whenever the
                // stored evidence is the budget-exempt minimal form
                // (no hit lists) or the name hit alone cannot satisfy
                // the direct-admission rules.
                direct_flags[index] = Some(true);
            }
            admitted.insert(index, Vec::new());
            seeds.push(index);
        }
    }
    Admission {
        admitted,
        seeds,
        direct_flags,
    }
}

/// One-hop `requires` propagation over the admission seeds: each
/// admitted skill's declared dependencies are admitted with a
/// necessity bump and a bounded reason string.
fn propagate_requires(
    graph: &Graph,
    seeds: &[usize],
    admitted: &mut HashMap<usize, Vec<String>>,
    infos: &mut [Option<Evidence>],
    direct_flags: &mut [Option<bool>],
    ctx: &AdmissionContext,
) {
    // #426: collapse admitted copies of the same name into ONE
    // propagation seed. Recommendation identity is per-name, so N
    // same-name admitted copies are a single requirer — iterating
    // copies as separate seeds multiplied the dependency's necessity
    // by the copy count. Edges are unioned across copies (copy index
    // order → declaration order → resolved-name dedup) so a copy with
    // a unique requires link still propagates it.
    let mut seed_copies: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut seed_name_order: Vec<&str> = Vec::new();
    for &seed in seeds {
        let name = graph.skills[seed].name.as_str();
        if !seed_copies.contains_key(name) {
            seed_name_order.push(name);
        }
        seed_copies.entry(name).or_default().push(seed);
    }

    // Bound the (seed × requires-link × same-name copies) fan-out: every
    // installed copy of a required name is a distinct target, so a
    // hostile corpus could otherwise materialize O(seeds × links ×
    // copies) reason strings with no cap (#144 r17). Iteration order is
    // deterministic (index order → declaration order → by_name order),
    // so truncation is stable across runs.
    const MAX_PROPAGATION_CHECKS: usize = 4 * 1024 * 1024;
    let mut propagation_checks = 0usize;
    'propagation: for &seed_name in &seed_name_order {
        let seed_reason = format!("required by {}", seed_name);
        // A (requirer-name → target-name) edge is processed once no
        // matter how many same-name copies declare it.
        let mut seen_targets: HashSet<&str> = HashSet::new();
        for &seed in seed_copies.get(seed_name).map(Vec::as_slice).unwrap_or(&[]) {
            for link in &graph.skills[seed].links {
                if link.kind != LinkKind::Requires {
                    continue;
                }
                let Some(name) = &link.resolved_name else {
                    continue;
                };
                // A skill requiring its own name is a self-loop: the
                // "required by <self>" reason misleads and the necessity
                // bump is meaningless (#425). Skip the whole edge.
                if name == seed_name {
                    continue;
                }
                if !seen_targets.insert(name.as_str()) {
                    continue;
                }
                let Some(targets) = graph.by_name.get(name) else {
                    continue;
                };
                for &target in targets {
                    // Charge before the parse-error skip: `by_name` also
                    // holds parse-error copies, and iterating them must
                    // consume the same budget or a corpus of same-name
                    // parse-error copies could exceed the cap's intent
                    // (#144 r17 CR).
                    propagation_checks += 1;
                    if propagation_checks > MAX_PROPAGATION_CHECKS {
                        break 'propagation;
                    }
                    if graph.skills[target].parse_error.is_some() {
                        continue;
                    }
                    let is_seed = match direct_flags[target] {
                        Some(d) => d,
                        None => {
                            let d = infos[target]
                                .as_ref()
                                .is_some_and(|info| directly_admitted(info, ctx));
                            direct_flags[target] = Some(d);
                            d
                        }
                    };
                    let entry = admitted.entry(target).or_default();
                    // Propagated reasons share the per-skill cap: distinct
                    // seed names would otherwise grow the Vec without bound
                    // before the final dedup (#144 r17).
                    if entry.len() < MAX_REASONS_PER_SKILL && !entry.contains(&seed_reason) {
                        entry.push(seed_reason.clone());
                    }
                    if !is_seed {
                        // A requires target with no query signal has no stored
                        // Evidence; materialize a zeroed one so the necessity
                        // bump and recommendation emission behave exactly as
                        // before the deferred-materialization change.
                        let info = infos[target].get_or_insert_with(Evidence::empty);
                        info.necessity += 2.0;
                    }
                }
            }
        }
    }
}

/// Body-text weak evidence applies only to admitted skills: it can
/// raise an admitted skill's rank but cannot admit a skill by itself,
/// so expanding ~1 MiB bodies for non-admitted skills is wasted work.
/// Glossary expansion is appended, never rewritten, so original text
/// still matches verbatim.
///
/// The admitted set itself is unbounded, so scanning every admitted
/// body is O(corpus) memory traffic per call. Bound the total body
/// bytes scored per recommend() under a fixed budget, visited in
/// deterministic (index) order. Body evidence can rank but never
/// admit, so skills past the budget keep a slightly lower possible
/// rank — the admitted set itself is unaffected.
fn score_bodies(
    graph: &Graph,
    admitted: &HashMap<usize, Vec<String>>,
    infos: &mut [Option<Evidence>],
    input: &PreparedInput,
) {
    const MAX_BODY_SCAN_BYTES: usize = 8 * 1024 * 1024;
    // term_matches cost is O(query terms × field bytes): the byte cap
    // alone would let a max-length query (1024 terms) multiply 8 MiB
    // into tens of GiB of scanning. Bound total term×byte work too.
    const MAX_BODY_TERM_WORK: usize = 256 * 1024 * 1024;
    let term_count = input.query_terms.len() + input.context_terms.len();
    // expand_gloss appends at most the sum of every glossary term's
    // bytes (dedup only shrinks it); compute that bound once so the
    // per-body estimate covers the EXPANDED field the scorer scans,
    // not just body_text.len() (#144 r16).
    let max_gloss_bytes: usize = GLOSS
        .iter()
        .flat_map(|(_, g)| g.split_whitespace())
        .map(|t| t.len() + 1)
        .sum();
    let mut body_scanned = 0usize;
    let mut body_work = 0usize;
    let mut body_order: Vec<usize> = admitted.keys().copied().collect();
    body_order.sort_unstable();
    for index in body_order {
        if body_scanned >= MAX_BODY_SCAN_BYTES {
            break;
        }
        let raw_body = &graph.skills[index].body_text;
        let body_len = raw_body.len();
        let non_ascii = !raw_body.is_ascii();
        // est_field upper-bounds the expanded+lowercased text field_score
        // scans; non-ASCII bodies additionally pay GLOSS.len() substring
        // scans inside expand_gloss plus the to_lowercase copy. A char
        // can expand to several times its UTF-8 length under
        // to_lowercase (combining marks), so the scanned field is
        // charged at 4x body bytes, not body_len (#144 r17).
        let est_field = if non_ascii {
            body_len.saturating_mul(4).saturating_add(max_gloss_bytes)
        } else {
            body_len.saturating_add(max_gloss_bytes)
        };
        // expand_gloss/gloss_terms run their ~|GLOSS| `contains` scans
        // and the to_lowercase copy on the LOWERED text, whose byte
        // length can reach ~4x body_len for non-ASCII (same factor as
        // est_field) — charging raw body_len undercounts ~4x (#144 r20).
        let lowered_bound = if non_ascii {
            body_len.saturating_mul(4)
        } else {
            body_len
        };
        let work = term_count
            .saturating_mul(est_field)
            .saturating_add(if input.query_whole { est_field } else { 0 })
            .saturating_add(if input.context_whole { est_field } else { 0 })
            .saturating_add(if non_ascii {
                GLOSS.len().saturating_mul(lowered_bound)
            } else {
                0
            })
            // term_matches/matches_query build a Two-Way searcher per
            // call — O(needle len) preprocessing ON TOP of the field
            // scan. The two field_score calls below iterate query_terms
            // and context_terms once each, plus one whole-query needle
            // per whitespace-free field (#144 r19).
            .saturating_add(input.query_term_bytes)
            .saturating_add(input.context_term_bytes)
            .saturating_add(if input.query_whole {
                input.query.len()
            } else {
                0
            })
            .saturating_add(if input.context_whole {
                input.context.len()
            } else {
                0
            })
            .saturating_add(lowered_bound);
        // saturating_add: `work` tops out at usize::MAX on 32-bit, and
        // a plain add here could overflow before the budget check
        // (#144 r19 CR).
        if body_scanned.saturating_add(body_len) > MAX_BODY_SCAN_BYTES
            || body_work.saturating_add(work) > MAX_BODY_TERM_WORK
        {
            continue;
        }
        body_scanned += body_len;
        body_work += work;
        let Some(info) = infos[index].as_mut() else {
            continue;
        };
        let body = expand_gloss(&graph.skills[index].body_text.to_lowercase());
        info.weak += field_score(
            &input.query,
            &input.query_terms,
            &body,
            2.0,
            "body",
            &mut info.reasons,
            input.query_whole,
        ) + field_score(
            &input.context,
            &input.context_terms,
            &body,
            1.0,
            "context+body",
            &mut info.reasons,
            input.context_whole,
        );
    }
}

/// Admitted skills with positive score become Recommendations, sorted
/// by score. A name shared by distinct digests is reported as a
/// collision in reasons; duplicate-name copies collapse to the
/// highest-scoring representative.
fn emit_recommendations(
    graph: &Graph,
    infos: &mut [Option<Evidence>],
    admitted: &HashMap<usize, Vec<String>>,
    max: usize,
) -> Vec<Recommendation> {
    let mut out: Vec<Recommendation> = infos
        .iter_mut()
        .enumerate()
        .filter_map(|(index, info)| {
            let info = info.as_mut()?;
            let mut extra_reasons = admitted.get(&index)?.clone();
            let score = info.direct + info.weak + info.necessity;
            if score <= 0.0 {
                return None;
            }
            let mut reasons = std::mem::take(&mut info.reasons);
            reasons.append(&mut extra_reasons);
            // The map only holds positive counts (#144 r18).
            if let Some(&backlink_count) = graph.backlinks.get(&index) {
                reasons.push(format!("backlinks: {backlink_count}"));
            }
            reasons.sort();
            reasons.dedup();
            Some(Recommendation {
                skill: graph.skills[index].summary(),
                score,
                reasons,
                observation: "filesystem_only".to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));

    // Recommendation identity is the skill name, but same-name copies are not
    // silently conflated: the highest-scoring copy represents the name, and a
    // name shared by distinct digests is reported as a collision in reasons.
    // #225 B05: aggregate each name's distinct digests ONCE — rescanning
    // the same-name index set per recommendation made k colliding copies
    // cost O(k²).
    let mut distinct_by_name: HashMap<String, usize> = HashMap::new();
    for rec in &out {
        let name = rec.skill.name.clone();
        if distinct_by_name.contains_key(&name) {
            continue;
        }
        let distinct: HashSet<&str> = graph
            .by_name
            .get(&rec.skill.name)
            .map(|indexes| {
                indexes
                    .iter()
                    .filter(|&&i| graph.skills[i].parse_error.is_none())
                    .map(|&i| graph.skills[i].digest.as_str())
                    .collect()
            })
            .unwrap_or_default();
        distinct_by_name.insert(name, distinct.len());
    }
    for rec in &mut out {
        let distinct = distinct_by_name.get(&rec.skill.name).copied().unwrap_or(0);
        if distinct > 1 {
            rec.reasons.push(format!(
                "name collision: {distinct} distinct versions installed"
            ));
            rec.reasons.sort();
            rec.reasons.dedup();
        }
    }
    let mut seen_names = HashSet::new();
    out.retain(|rec| seen_names.insert(rec.skill.name.clone()));
    out.truncate(max);
    out
}

fn directly_admitted(info: &Evidence, ctx: &AdmissionContext) -> bool {
    let qterm = |i: u32| ctx.query_terms[i as usize].as_str();
    let cterm = |i: u32| ctx.context_terms[i as usize].as_str();
    let df = |term: &str| {
        ctx.document_frequency
            .get(term)
            .copied()
            .unwrap_or(usize::MAX)
    };
    // Corpus-relative rarity: a term counts as specific evidence while its
    // document frequency stays within df_bound (see recommend()). df==1 made
    // admission flip the moment a second same-domain skill appeared (#170).
    let rare = |term: &str| df(term) <= ctx.df_bound;
    // The skill name is the skill's identity: two or more query terms inside
    // one name is specific regardless of corpus-wide document frequency.
    // A single name hit stays conservative (low df, meaningful length).
    let multiple_name_hits = info.name_hits.len() >= 2;
    let unique_name_hit = info.name_hits.len() == 1
        && rare(qterm(info.name_hits[0]))
        && qterm(info.name_hits[0]).len() >= 4;
    // A name hit plus independent description evidence admits: the name anchors
    // identity while the description confirms topical fit. This keeps high-df
    // description terms from admitting alone but lets e.g. "PR review" reach
    // `code-review` on real-size corpora.
    let name_plus_description = !info.name_hits.is_empty() && info.description_hits.len() >= 2;
    // A single description hit admits only when the term is unique to
    // this skill across the corpus (df == 1): one shared-but-ambiguous
    // term cannot distinguish between the skills that contain it, so
    // df > 1 stays on the multi-hit independence path. ASCII-only (a
    // lone CJK bigram must never self-admit, #78) and meaningful
    // length. Real prompts routinely share only one content word with
    // a skill's description vocabulary ("--verbose and --output FILE
    // flags" vs "command-line interfaces ... flags"), and requiring
    // two hits made recommend() abstain on exactly those cases at
    // corpus scale (#319). Multi-hit clusters still need the
    // independence rule below.
    let single_rare_description_hit = info.description_hits.len() == 1 && {
        let term = qterm(info.description_hits[0]);
        term.is_ascii() && term.len() >= 4 && df(term) == 1
    };
    // A curated English synonym cluster is ONE evidence unit (aliases
    // share the parent term's provenance, like a CJK word's bigram+gloss
    // cluster) but semantically curated, so >=2 distinct hit terms from
    // a single rare ASCII source admits (#319). This keeps recall stable
    // when a competing skill also contains the source term — df==1
    // single-hit admission disappears the moment a second skill shares
    // the word, while the cluster path only needs source rarity.
    let cluster_hit_terms: HashSet<&str> =
        info.description_hits.iter().map(|&i| qterm(i)).collect();
    let cluster_sources: HashSet<&str> = info
        .description_hits
        .iter()
        .map(|&i| {
            let term = qterm(i);
            ctx.query_sources.get(term).map(|s| &**s).unwrap_or(term)
        })
        .collect();
    let cluster_admitted = cluster_hit_terms.len() >= 2
        && cluster_sources.len() == 1
        && cluster_sources
            .iter()
            .all(|&s| s.is_ascii() && s.len() >= 4 && rare(s));
    // Description-only admission (no name anchor) requires hits from at
    // least two distinct query-term sources: a single CJK substring emits a
    // bigram cluster plus glossary terms, and those must not count as
    // independent evidence (#78).
    let description_sources: HashSet<&str> = info
        .description_hits
        .iter()
        .map(|&i| {
            let term = qterm(i);
            ctx.query_sources.get(term).map(|s| &**s).unwrap_or(term)
        })
        .collect();
    let description_admitted = info.description_hits.len() >= 2
        && description_sources.len() >= 2
        && info.description_hits.iter().any(|&i| rare(qterm(i)));
    // Context admission applies the same independence rule: hits must
    // come from at least two distinct provenance sources, so one CJK
    // run's bigram cluster cannot self-admit through context (#144).
    let context_hit_sources: HashSet<&str> = info
        .context_hits
        .iter()
        .map(|&i| {
            let term = cterm(i);
            ctx.context_sources.get(term).map(|s| &**s).unwrap_or(term)
        })
        .collect();
    let context_admitted = info.context_hits.len() >= 2 && context_hit_sources.len() >= 2;
    multiple_name_hits
        || unique_name_hit
        || name_plus_description
        || single_rare_description_hit
        || cluster_admitted
        || description_admitted
        || context_admitted
}

fn document_frequency<'a>(
    graph: &Graph,
    candidates: &[usize],
    skill_names: &[String],
    skill_descriptions: &[String],
    terms: impl Iterator<Item = &'a str>,
    match_work: &mut usize,
) -> (HashMap<String, usize>, bool) {
    let mut unique = HashSet::new();
    for term in terms {
        unique.insert(term);
    }
    // Deterministic degradation order under budget exhaustion.
    let mut unique: Vec<&str> = unique.into_iter().collect();
    unique.sort_unstable();
    // df counts distinct skill NAMES but the scan walks every installed
    // COPY of each candidate name — charge the bytes actually scanned
    // (all parse-ok skills) or a duplicate-heavy corpus makes the
    // budget meaningless: per-name charging under-counts by the copy
    // factor and the term loop would never trip (#144 round-12).
    let field_bytes: usize = graph
        .skills
        .iter()
        .enumerate()
        .filter(|(_, s)| s.parse_error.is_none())
        .map(|(i, _)| skill_names[i].len() + skill_descriptions[i].len())
        .sum();
    // Each term_matches call also builds a Two-Way searcher over the
    // needle — up to 2 calls per installed copy per term — so charge
    // term.len() preprocessing on top of the field-byte scan (#144 r16).
    let n_copies = graph
        .skills
        .iter()
        .filter(|s| s.parse_error.is_none())
        .count();
    let mut frequencies = HashMap::new();
    // #427: budget exhaustion here silently drops df terms (they are
    // treated as non-rare), so the caller MUST learn about it — the
    // degradation flag covers the df pass too, not only skipped skills.
    let mut exhausted = false;
    for term in unique {
        *match_work = match_work
            .saturating_add(field_bytes)
            .saturating_add(term.len().saturating_mul(2).saturating_mul(n_copies));
        if *match_work > MAX_MATCH_TERM_WORK {
            exhausted = true;
            break;
        }
        // df counts distinct skill names: a term matches a name when any
        // installed copy of that name contains it, so duplicate installs do
        // not inflate frequency.
        let count = candidates
            .iter()
            .filter(|&&index| {
                let Some(copies) = graph.by_name.get(&graph.skills[index].name) else {
                    return false;
                };
                copies.iter().any(|&copy| {
                    graph.skills[copy].parse_error.is_none()
                        && (term_matches(&skill_names[copy], term)
                            || term_matches(&skill_descriptions[copy], term))
                })
            })
            .count();
        frequencies.insert(term.to_string(), count);
    }
    (frequencies, exhausted)
}

/// Per-skill reason strings are retained in `Evidence` for every
/// admitted candidate; a query with thousands of terms would otherwise
/// produce thousands of reason entries per skill (#144 r15).
const MAX_REASONS_PER_SKILL: usize = 64;

/// Slots reserved inside MAX_REASONS_PER_SKILL for body-text reasons
/// appended after Evidence storage (#421).
const BODY_REASON_RESERVE: usize = 16;

/// `field` must already be lowercase — callers pass pre-lowered
/// descriptions/bodies/names. Lowercasing inside this per-skill hot loop
/// would copy up to ~1 MiB per field per recommend() call.
fn field_score(
    query: &str,
    query_terms: &[String],
    field: &str,
    weight: f64,
    label: &str,
    reasons: &mut Vec<String>,
    query_whole: bool,
) -> f64 {
    if query.is_empty() || field.is_empty() {
        return 0.0;
    }
    let mut score = 0.0;
    for term in query_terms {
        if term_matches(field, term) {
            score += weight;
            if reasons.len() < MAX_REASONS_PER_SKILL {
                reasons.push(format!("{label}: {term}"));
            }
        }
    }
    if query_whole && term_matches(field, query) {
        score += weight * 2.0;
        if reasons.len() < MAX_REASONS_PER_SKILL {
            // The bonus embeds the whole query (up to 32K chars) per
            // reason; cap it so 64 reasons cannot retain ~2MB per skill
            // (#144 r17). Query/context are agent-controlled input:
            // strip control+Cf chars exactly like skill-side link
            // targets so ANSI escapes/bidi overrides cannot reach
            // `additionalContext` or MCP output through reasons (#348).
            let shown: String = crate::engine::parser::clean_echo_text(
                &query.chars().take(512).collect::<String>(),
            );
            reasons.push(format!("{label}: {shown}"));
        }
    }
    score
}

/// Reason strings must not embed raw link/mention targets: they are
/// skill-author-controlled text and could smuggle instruction-like
/// prose into `additionalContext` via Recommendation.reasons (#420,
/// residual of #348). Emit a bounded non-reversible tag instead —
/// enough to distinguish which target matched without carrying its
/// bytes.
fn target_tag(target: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(target.as_bytes());
    let mut hex = String::with_capacity(12);
    for b in &digest[..6] {
        hex.push_str(&format!("{b:02x}"));
    }
    format!("t-{hex}")
}

fn matches_query(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return false;
    }
    // Link targets are scanned once per candidate skill per call; skip
    // the lowercase allocation when the target is already lowercase
    // ASCII (the common case: valid skill names are lowercase).
    if target.is_ascii() && !target.bytes().any(|b| b.is_ascii_uppercase()) {
        term_matches(target, query)
    } else {
        term_matches(&target.to_lowercase(), query)
    }
}

/// Single matching rule for query terms against skill text (#170, audit
/// I-02):
/// - ASCII terms match on word boundaries — the match must not be flanked by
///   ASCII alphanumerics, with a single trailing plural `s`/`es` tolerated so
///   "changelog" still reaches "changelogs". This stops "pr" from hitting
///   "improve"/"project"/"production" and "test" from hitting "latest".
///   Hyphens, underscores, dots, and whitespace all count as boundaries, so
///   "code-naming" still answers "code naming".
/// - Non-ASCII terms (CJK bigrams) keep substring semantics: CJK has no word
///   boundaries and bigrams are the matching unit by design (#61).
///
/// Neighbors are checked with `is_ascii_alphanumeric`, so a CJK character
/// next to ASCII (e.g. "PRをレビュー") counts as a boundary and abbreviations
/// inside Japanese text remain reachable.
fn term_matches(field: &str, term: &str) -> bool {
    if term.is_ascii() {
        ascii_word_match(field, term)
    } else {
        field.contains(term)
    }
}

fn ascii_word_match(field: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    field.match_indices(needle).any(|(start, found)| {
        let end = start + found.len();
        let left_ok = field[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        if !left_ok {
            return false;
        }
        let rest = &field[end..];
        let mut chars = rest.chars();
        match chars.next() {
            None => true,
            Some(c) if !c.is_ascii_alphanumeric() => true,
            // Plural tolerance: "changelog" matches "changelogs" and
            // "class" matches "classes".
            Some('s') => chars.next().is_none_or(|c| !c.is_ascii_alphanumeric()),
            Some('e') if rest.starts_with("es") => rest[2..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric()),
            _ => false,
        }
    })
}

// English function words and generic prompt filler carry no skill-selection
// signal; matching them against descriptions produces noise admissions on
// non-task prompts (observed in S02 live verification, issue #46). Terms are
// compared after lowercasing, so the list is lowercase.
const STOPWORDS: &[&str] = &[
    "a",
    "about",
    "above",
    "after",
    "again",
    "all",
    "also",
    "am",
    "an",
    "and",
    "answer",
    "any",
    "are",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "could",
    "did",
    "do",
    "does",
    "doing",
    "down",
    "during",
    "each",
    "few",
    "for",
    "from",
    "further",
    "get",
    "got",
    "had",
    "has",
    "have",
    "having",
    "he",
    "her",
    "here",
    "hers",
    "herself",
    "him",
    "himself",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "itself",
    "just",
    "keep",
    "keeps",
    "let",
    "like",
    "me",
    "more",
    "most",
    "my",
    "myself",
    "no",
    "nor",
    "not",
    "now",
    "of",
    "off",
    "on",
    "once",
    "only",
    "or",
    "other",
    "our",
    "ours",
    "ourselves",
    "out",
    "over",
    "own",
    "please",
    "same",
    "she",
    "should",
    "so",
    "some",
    "such",
    "than",
    "that",
    "the",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "to",
    "too",
    "under",
    "until",
    "up",
    "very",
    "was",
    "want",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "within",
    "without",
    "would",
    "you",
    "your",
    "yours",
    "yourself",
    "yourselves",
];

#[cfg(test)]
fn terms(text: &str) -> Vec<String> {
    terms_tagged(text, true)
        .into_iter()
        .map(|(term, _)| term)
        .collect()
}

// term -> provenance source. Glossary-derived terms share the CJK key they
// came from; all other terms are their own source. Sources are Rc-shared:
// a 32K-char CJK run emits ~32K bigrams that all point at the SAME run/gap
// source, so cloning the source string per term would be O(run²) memory
// before MAX_RECOMMEND_TERMS ever applies (#144 r13).
fn term_sources(tagged: &[(String, Rc<str>)]) -> HashMap<String, Rc<str>> {
    let mut sources = HashMap::new();
    for (term, source) in tagged {
        sources
            .entry(term.clone())
            .or_insert_with(|| source.clone());
    }
    sources
}

fn terms_tagged(text: &str, en_expand: bool) -> Vec<(String, Rc<str>)> {
    let mut out: Vec<(String, Rc<str>)> = Vec::new();
    let mut ascii_run = String::new();
    let mut cjk_run = String::new();
    let mut flush = |ascii: &mut String, cjk: &mut String| {
        if ascii.chars().count() >= 2 {
            let lower = ascii.to_lowercase();
            if !STOPWORDS.contains(&lower.as_str()) {
                let source: Rc<str> = Rc::from(lower.as_str());
                out.push((lower.clone(), source.clone()));
                // English synonym expansion (#319): aliases share the
                // parent term's provenance so the whole cluster is ONE
                // evidence unit, matching the CJK bigram+gloss rule.
                if en_expand {
                    if let Some(aliases) = en_gloss_aliases(&lower) {
                        for alias in aliases.split_whitespace() {
                            if alias.len() >= 2 && !STOPWORDS.contains(&alias) {
                                out.push((alias.to_string(), source.clone()));
                            }
                        }
                    }
                    // English inflection variants (#509): query-side
                    // morphology is not normalized, while field-side
                    // matching only tolerates a trailing plural s/es —
                    // "crashes"/"deciding"/"fixed" would never reach a
                    // skill's "crash"/"decide"/"fix" vocabulary. Emit
                    // conservative base-form candidates sharing the
                    // parent term's provenance, same rule as gloss
                    // aliases: one evidence unit, additive recall only.
                    for variant in english_variants(&lower) {
                        if variant.len() >= 3
                            && !STOPWORDS.contains(&variant.as_str())
                            && variant != lower
                        {
                            out.push((variant, source.clone()));
                        }
                    }
                }
            }
        }
        ascii.clear();
        // CJK has no whitespace and no case: emit character bigrams so
        // substring matching works against Japanese descriptions (#61),
        // plus English glossary terms for known dev vocabulary so queries
        // can reach English-only skill text (#78). Provenance is scoped
        // to the evidence unit: a bigram inside a recognized dictionary
        // word shares that word's source, bigrams inside a contentful
        // uncovered gap (kanji/katakana present) share that gap as ONE
        // source, pure-hiragana gaps (particles, する) and boundary-
        // spanning bigrams are dropped, and gloss expansions keep their
        // key. One CJK word's literal bigrams and its gloss expansion
        // are therefore ONE evidence unit and cannot satisfy the
        // two-independent-sources admission rule by themselves;
        // distinct dictionary words or contentful gaps in one run
        // remain independent (#144).
        let run: String = cjk.chars().collect();
        // Interned once per run: every bigram in a keyless run shares
        // this single allocation instead of cloning ~96KB per term.
        let run_src: Rc<str> = Rc::from(run.as_str());
        let gloss = gloss_terms(&run);
        // Coverage keys come from GLOSS membership, NOT from gloss_terms
        // output: term-level dedup can hide a key whose expansions were
        // all already emitted by another key, leaving its chars
        // "uncovered" and minting spurious gap provenance (#144 r12).
        let keys: Vec<&'static str> = gloss_keys(&run);
        let chars: Vec<char> = run.chars().collect();
        // cover_key[i] = index into `keys` owning char i, or -1. Longer
        // keys claim shared chars first so プルリクエスト wins over
        // プルリク on the overlap. Work is bounded by total key-match
        // length, not run length.
        let mut cover_key = vec![-1i32; chars.len()];
        // effective_key[ki] = index of the key whose source gloss
        // expansions of keys[ki] should carry. Computed below.
        let mut effective_key: Vec<usize> = Vec::new();
        if !keys.is_empty() {
            // Byte offset -> char index; match_indices only yields
            // char-boundary starts, so interior bytes are never read.
            let mut byte_to_char = vec![0usize; run.len() + 1];
            for (ci, (b, _)) in run.char_indices().enumerate() {
                byte_to_char[b] = ci;
            }
            let mut order: Vec<usize> = (0..keys.len()).collect();
            order.sort_by_key(|&i| std::cmp::Reverse(keys[i].chars().count()));
            for &ki in &order {
                let key = keys[ki];
                for (b, _) in run.match_indices(key) {
                    let start = byte_to_char[b];
                    let end = (start + key.chars().count()).min(chars.len());
                    for slot in cover_key.iter_mut().take(end).skip(start) {
                        if *slot < 0 {
                            *slot = ki as i32;
                        }
                    }
                }
            }
            // A key whose EVERY occurrence is subsumed by longer keys
            // has no independent literal evidence: its gloss expansions
            // must inherit the covering key's source, or the literal
            // bigrams and the expansions of ONE dictionary word mint two
            // "independent" sources (`根本原因` containing `原因` would
            // self-admit a skill describing just `原因`). A key with at
            // least one self-covered occurrence keeps its own source.
            effective_key = vec![0usize; keys.len()];
            for (ki, key) in keys.iter().enumerate() {
                let klen = key.chars().count();
                let mut self_covered = false;
                let mut covering = ki;
                for (b, _) in run.match_indices(key) {
                    let start = byte_to_char[b];
                    let end = (start + klen).min(chars.len());
                    if cover_key[start..end].iter().all(|&c| c == ki as i32) {
                        self_covered = true;
                        break;
                    }
                    if covering == ki && cover_key[start] >= 0 {
                        covering = cover_key[start] as usize;
                    }
                }
                effective_key[ki] = if self_covered { ki } else { covering };
            }
        }
        // Gap segments: maximal runs of uncovered chars. A gap is
        // "contentful" when it contains a non-hiragana CJK char (kanji
        // or katakana) — pure-hiragana stretches are particles and
        // okurigana, i.e. grammatical filler that must not become an
        // independent evidence unit (`レビューする` stays ONE source).
        // Each contentful gap is itself a single evidence unit, so
        // `不具合報告をトリアージして` yields key + gap = two sources.
        let mut gap_of = vec![usize::MAX; chars.len()];
        let mut gap_text: Vec<Rc<str>> = Vec::new();
        let mut gap_contentful: Vec<bool> = Vec::new();
        {
            let mut i = 0;
            while i < chars.len() {
                if cover_key[i] >= 0 {
                    i += 1;
                    continue;
                }
                let start = i;
                let mut contentful = false;
                let mut text = String::new();
                while i < chars.len() && cover_key[i] < 0 {
                    text.push(chars[i]);
                    if !is_hiragana(chars[i]) {
                        contentful = true;
                    }
                    i += 1;
                }
                let id = gap_text.len();
                gap_text.push(Rc::from(text.as_str()));
                gap_contentful.push(contentful);
                for slot in gap_of.iter_mut().take(i).skip(start) {
                    *slot = id;
                }
            }
        }
        for (w, window) in chars.windows(2).enumerate() {
            let bigram: String = window.iter().collect();
            // A bigram gets key provenance only when BOTH chars belong
            // to the same key occurrence — positional coverage also fixes
            // the substring check's cross-position misattribution (a
            // bigram merely *equal* to key text elsewhere in the run no
            // longer inherits that key's source).
            if cover_key[w] >= 0
                && cover_key[w] == cover_key[w + 1]
                && keys[cover_key[w] as usize].contains(bigram.as_str())
            {
                out.push((bigram, Rc::from(keys[cover_key[w] as usize])));
            } else if keys.is_empty() {
                // Only a run with NO recognized dictionary word falls
                // back to run-level provenance.
                out.push((bigram, run_src.clone()));
            } else if cover_key[w] < 0
                && cover_key[w + 1] < 0
                && gap_of[w] == gap_of[w + 1]
                && gap_contentful[gap_of[w]]
            {
                // Both chars sit inside the same contentful gap: the
                // whole gap is one evidence unit.
                out.push((bigram, gap_text[gap_of[w]].clone()));
            }
            // else: bigram inside a keyed run that is covered, spans a
            // key/gap boundary, or sits in a pure-hiragana gap —
            // dropped so it cannot mint an independent source.
        }
        // Gloss expansions carry the EFFECTIVE source of their key: a
        // key fully subsumed by a longer dictionary word inherits that
        // word's provenance so literal+expansion of one word cannot
        // count as two independent sources.
        let key_index: HashMap<&str, usize> =
            keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        for (gloss, key) in gloss {
            if !STOPWORDS.contains(&gloss.as_str()) {
                let source = key_index
                    .get(key.as_str())
                    .map(|&ki| keys[effective_key[ki]])
                    .unwrap_or(key.as_str());
                out.push((gloss, Rc::from(source)));
            }
        }
        cjk.clear();
    };
    for raw in text.split_whitespace() {
        // Strip surrounding punctuation so tokens like `->` or `"word,`
        // cannot match description text, then split script runs: ASCII
        // words stay whole, CJK runs become bigrams. Mixed tokens like
        // "Herdrでworkerを並列に" yield both "herdr"/"worker" and CJK
        // bigrams.
        //
        // #424: a non-ASCII *letter* (accented Latin, Cyrillic, Greek,
        // Arabic, …) contaminates the whole token. core-contract assigns
        // term generation to ASCII and CJK only, so ASCII fragments of
        // mixed-script words — "pok"/"mon" from "Pokémon", "caf" from
        // "café" — must not become matchable terms. CJK adjacency does
        // NOT contaminate ("workerで" still yields "worker").
        let contaminated = raw
            .chars()
            .any(|c| c.is_alphabetic() && !c.is_ascii() && !is_cjk(c));
        for c in raw.trim_matches(|c: char| !c.is_alphanumeric()).chars() {
            if c.is_ascii_alphanumeric() {
                if !cjk_run.is_empty() {
                    flush(&mut ascii_run, &mut cjk_run);
                }
                if !contaminated {
                    ascii_run.push(c);
                }
            } else if is_cjk(c) {
                if !ascii_run.is_empty() {
                    flush(&mut ascii_run, &mut cjk_run);
                }
                cjk_run.push(c);
            } else {
                flush(&mut ascii_run, &mut cjk_run);
            }
        }
        flush(&mut ascii_run, &mut cjk_run);
    }
    // Common abbreviation expansion: "pull request" is routinely shortened
    // to "PR"/"pr" in skill text, so emit the abbreviation as an extra term.
    // Boundary-aware matching keeps "pr" from hitting "improve"/"project",
    // but it still matches a standalone "pr" token such as "PR review".
    let lower = text.to_lowercase();
    if lower.contains("pull request")
        || lower.contains("pull-request")
        || lower.contains("pull_request")
    {
        out.push(("pr".to_string(), Rc::from("pull-request")));
    }
    // Repeated terms would inflate hit counts and scores; keep first
    // occurrence of each term. Provenance prefers an explicitly typed
    // (self-sourced) occurrence over a glossary-derived one: when a CJK
    // run expands to "bug" and the user also typed "bug", the literal
    // term is independent evidence and must keep its own source (#144).
    let mut index_of: HashMap<String, usize> = HashMap::new();
    let mut deduped: Vec<(String, Rc<str>)> = Vec::with_capacity(out.len());
    for (term, source) in out {
        if let Some(&i) = index_of.get(&term) {
            if source.as_ref() == term {
                deduped[i].1 = Rc::from(term.as_str());
            }
            continue;
        }
        index_of.insert(term.clone(), deduped.len());
        deduped.push((term, source));
    }
    deduped
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0x1100..=0x11FF
    )
}

/// Hiragana (U+3040–U+309F): particles, okurigana, and inflectional
/// endings. A CJK gap made only of these is grammatical filler, not a
/// content word, so it must not count as independent evidence.
fn is_hiragana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x309F)
}

// Minimal Japanese↔English dev glossary for #78. This is deliberately
// small and hand-maintained: it covers high-frequency katakana loanwords
// and common kanji compounds in this domain, not general Japanese. Each
// entry maps a CJK substring to English terms appended to match text
// (both directions via the same table). All matching keys contribute.
const GLOSS: &[(&str, &str)] = &[
    ("リリースノート", "release notes changelog"),
    ("プルリクエスト", "pull request pr"),
    ("プルリク", "pull request pr"),
    ("コードレビュー", "code review"),
    ("コミットメッセージ", "commit message"),
    ("ベストプラクティス", "best practice"),
    ("テクニカルデット", "tech debt technical debt"),
    ("オブザーバビリティ", "observability"),
    ("オーケストレーション", "orchestration"),
    ("スケーラビリティ", "scalability"),
    ("パフォーマンス", "performance"),
    ("デッドロック", "deadlock"),
    ("フォールバック", "fallback"),
    ("ポストモーテム", "postmortem"),
    ("バックアップ", "backup"),
    ("リファクタリング", "refactoring refactor"),
    ("リファクタ", "refactor refactoring"),
    ("マイグレーション", "migration"),
    ("インターフェース", "interface"),
    ("コンポーネント", "component"),
    ("フレームワーク", "framework"),
    ("アーキテクチャ", "architecture"),
    ("データベース", "database db"),
    ("ドキュメンテーション", "documentation"),
    ("ドキュメント", "documentation docs"),
    ("ライブラリ", "library"),
    ("サンドボックス", "sandbox"),
    ("チェックアウト", "checkout"),
    ("ロールバック", "rollback"),
    ("リバート", "revert"),
    ("バージョン", "version"),
    ("不具合", "bug defect"),
    ("脆弱性", "vulnerability cve security advisory"),
    ("インシデント", "incident"),
    ("障害", "incident outage failure"),
    ("セキュリティ", "security"),
    ("環境変数", "env environment variable"),
    ("依存関係", "dependencies dependency"),
    ("リリース候補", "release candidate rc"),
    ("タイムアウト", "timeout"),
    ("レビュー", "review"),
    ("テスト", "test testing"),
    ("デバッグ", "debug"),
    ("デプロイ", "deploy deployment"),
    ("ビルド", "build"),
    ("コミット", "commit"),
    ("プッシュ", "push"),
    ("マージ", "merge"),
    ("ブランチ", "branch"),
    ("フェッチ", "fetch"),
    ("リベース", "rebase"),
    ("ワークツリー", "worktree"),
    ("バグ", "bug"),
    ("暗号化", "encryption encrypt"),
    ("認証", "auth authentication"),
    ("認可", "authorization"),
    ("権限", "permission"),
    ("ユーザー", "user"),
    ("アカウント", "account"),
    ("セッション", "session"),
    ("パスワード", "password"),
    ("設定", "config configuration settings"),
    ("構成", "config configuration"),
    ("変数", "variable"),
    ("関数", "function"),
    ("メソッド", "method"),
    ("クラス", "class"),
    ("コマンド", "command"),
    ("スクリプト", "script"),
    ("ツール", "tool"),
    ("ユーティリティ", "utility"),
    ("サービス", "service"),
    ("システム", "system"),
    ("プラットフォーム", "platform"),
    ("環境", "environment"),
    ("サーバー", "server"),
    ("クライアント", "client"),
    ("ネットワーク", "network"),
    ("データ", "data"),
    ("ファイル", "file"),
    ("ディレクトリ", "directory"),
    ("パス", "path"),
    ("キャッシュ", "cache"),
    ("キュー", "queue"),
    ("ジョブ", "job"),
    ("タスク", "task"),
    ("ワーカー", "worker"),
    ("プロセス", "process"),
    ("スレッド", "thread"),
    ("非同期", "async asynchronous"),
    ("並列", "parallel"),
    ("同期", "sync synchronous"),
    ("リトライ", "retry"),
    ("依存", "dependency"),
    ("仕様", "spec specification"),
    ("要件", "requirement"),
    ("機能", "feature"),
    ("品質", "quality"),
    ("設計", "design"),
    ("実装", "implementation"),
    ("検証", "verification validate"),
    ("確認", "check verify"),
    ("評価", "evaluation"),
    ("分析", "analysis analyze"),
    ("調査", "investigation research"),
    ("診断", "diagnosis diagnose"),
    ("命名", "naming name"),
    ("リネーム", "rename"),
    ("作成", "create"),
    ("編集", "edit"),
    ("更新", "update"),
    ("削除", "delete remove"),
    ("追加", "add"),
    ("移動", "move"),
    ("変換", "convert transform"),
    ("生成", "generate"),
    ("読み込み", "read load"),
    ("書き込み", "write"),
    ("書い", "write writing"),
    ("書く", "write writing"),
    ("表示", "display show"),
    ("検索", "search"),
    ("クエリ", "query"),
    ("結果", "result"),
    ("成功", "success"),
    ("失敗", "failure fail"),
    ("完了", "complete done"),
    ("開始", "start launch"),
    ("停止", "stop"),
    ("再起動", "restart"),
    ("インストール", "install"),
    ("セットアップ", "setup"),
    ("アンインストール", "uninstall"),
    ("初期化", "init initialize"),
    ("プロジェクト", "project"),
    ("リポジトリ", "repository repo"),
    ("コード", "code"),
    ("コメント", "comment"),
    ("ガイド", "guide"),
    ("チュートリアル", "tutorial"),
    ("ハンドブック", "handbook"),
    ("ポリシー", "policy"),
    ("ルール", "rule"),
    ("規約", "convention standards"),
    ("標準", "standard"),
    ("原則", "principle"),
    ("パターン", "pattern"),
    ("構造", "structure"),
    ("責務", "responsibility"),
    ("階層", "hierarchy"),
    ("境界", "boundary"),
    ("抽象", "abstract abstraction"),
    ("詳細", "detail"),
    ("概要", "overview"),
    ("日本語", "japanese"),
    ("自然", "natural"),
    ("英語", "english"),
    ("翻訳", "translation translate"),
    ("文章", "prose writing"),
    ("文書", "document"),
    ("文体", "style writing"),
    ("表現", "expression wording"),
    ("推敲", "polish revise"),
    ("校正", "proofread"),
    ("監査", "audit"),
    ("審査", "review audit"),
    ("承認", "approval approve"),
    ("提案", "proposal suggest"),
    ("改善", "improvement improve"),
    ("最適化", "optimization optimize"),
    ("効率", "efficiency"),
    ("コスト", "cost"),
    ("リソース", "resource"),
    ("容量", "capacity"),
    ("制限", "limit"),
    ("閾値", "threshold"),
    ("条件", "condition"),
    ("制約", "constraint"),
    ("不変条件", "invariant"),
    ("契約", "contract"),
    ("互換性", "compatibility"),
    ("移行", "migration migrate"),
    ("廃止", "deprecate"),
    ("非推奨", "deprecated"),
    ("安定", "stable"),
    ("実験", "experiment"),
    ("ベータ", "beta"),
    ("本番", "production"),
    ("開発", "development dev"),
    ("運用", "operations"),
    ("保守", "maintenance"),
    ("監視", "monitoring monitor"),
    ("通知", "notification"),
    ("警告", "warning"),
    ("アラート", "alert"),
    ("メトリクス", "metrics"),
    ("ダッシュボード", "dashboard"),
    ("レポート", "report"),
    ("履歴", "history"),
    ("記録", "record log"),
    ("観測", "observation observe"),
    ("計測", "measurement"),
    ("ベンチマーク", "benchmark"),
    ("性能", "performance"),
    ("速度", "speed performance"),
    ("メモリ", "memory"),
    ("ストレージ", "storage"),
    ("ディスク", "disk"),
    ("帯域", "bandwidth"),
    ("遅延", "latency delay"),
    ("スループット", "throughput"),
    ("負荷", "load"),
    ("可用性", "availability"),
    ("信頼性", "reliability"),
    ("耐障害性", "fault tolerance"),
    ("冗長", "redundancy"),
    ("クラスタ", "cluster"),
    ("分散", "distributed distribution"),
    ("スケール", "scale"),
    ("インフラ", "infrastructure infra"),
    ("コンテナ", "container"),
    ("仮想", "virtual"),
    ("マシン", "machine"),
    ("デバイス", "device"),
    ("端末", "device terminal"),
    ("競合", "conflict race"),
    ("ロック", "lock"),
    ("排他", "exclusive mutex"),
    ("共有", "shared"),
    ("プライベート", "private"),
    ("公開", "public"),
    ("内部", "internal"),
    ("外部", "external"),
    ("秘密", "secret"),
    ("機密", "confidential sensitive"),
    ("漏洩", "leak breach"),
    ("侵害", "breach compromise"),
    ("脅威", "threat"),
    ("攻撃", "attack"),
    ("防御", "defense"),
    ("マルウェア", "malware"),
    ("ウイルス", "virus"),
    ("フィッシング", "phishing"),
    ("暗号", "crypto cryptography"),
    ("ハッシュ", "hash"),
    ("署名", "signature sign"),
    ("証明書", "certificate cert"),
    ("鍵", "key"),
    ("復号", "decryption decrypt"),
    ("復旧", "recovery recover"),
    ("原因", "cause root cause"),
    ("根本原因", "root cause"),
    ("再現", "reproduce reproduction"),
    ("修正", "fix"),
    ("パッチ", "patch"),
    ("ホットフィックス", "hotfix"),
    ("回帰", "regression"),
    ("デグレ", "regression degrade"),
    ("互換", "compatible compatibility"),
    ("後方互換", "backward compatibility"),
    ("リリース", "release"),
    ("ノート", "note"),
    ("変更", "change"),
    ("差分", "diff"),
    ("コンフリクト", "conflict"),
    ("プル", "pull"),
    ("クローン", "clone"),
    ("サブモジュール", "submodule"),
    ("ステージング", "staging"),
    ("インデックス", "index"),
    ("メイン", "main"),
    ("マスター", "master main"),
    ("デフォルト", "default"),
    ("ベース", "base"),
    ("ターゲット", "target"),
    ("ソース", "source"),
    ("オリジン", "origin upstream"),
    ("アップストリーム", "upstream"),
    ("フォーク", "fork"),
    ("解決", "resolve"),
    ("クローズ", "close closed"),
    ("リオープン", "reopen"),
    ("ラベル", "label"),
    ("マイルストーン", "milestone"),
    ("アサイン", "assign"),
    ("担当", "assignee owner"),
    ("レビュアー", "reviewer"),
    ("差し戻し", "request changes"),
    ("マージ可能", "mergeable"),
    ("自動マージ", "auto merge"),
    ("スカッシュ", "squash"),
    ("チェリーピック", "cherry-pick"),
    ("リセット", "reset"),
    ("ツリー", "tree"),
    ("オブジェクト", "object"),
    ("ブロブ", "blob"),
    ("ダイジェスト", "digest"),
    ("整合性", "integrity"),
    ("チェックサム", "checksum"),
    ("トークン", "token"),
    ("ログ", "log logging"),
    // Decision/assurance/design vocabulary gaps found by the #509
    // required-recall analysis: these CJK terms appear in skill
    // descriptions but had no English bridge, so English queries could
    // never reach them.
    ("決定", "decision decide"),
    ("優先順位", "priority prioritization"),
    ("方針", "policy guideline approach"),
    ("自律", "autonomous autonomy"),
    ("参入", "onboarding newcomer"),
    ("静的解析", "static analysis"),
    ("保証", "assurance guarantee"),
    ("検査", "inspection check verification"),
    ("計画", "plan planning"),
    ("質問", "question ask clarify"),
    ("要求", "requirement requirements"),
    ("監査", "audit review inspection"),
];

/// English vocabulary bridging for query-side term expansion (#319).
/// Real task prompts routinely use different words than skill
/// descriptions ("--verbose and --output FILE flags" vs "command-line
/// interfaces ... arguments ... options"). Each entry maps a query term
/// to curated aliases that share the SAME provenance source as the
/// original term, so a synonym cluster counts as ONE evidence unit —
/// the same independence rule that keeps a CJK word's bigram+gloss
/// cluster from self-admitting (#78). Aliases are matched against
/// skill text only; they are never emitted as recommendation content.
const EN_GLOSS: &[(&str, &str)] = &[
    (
        "flags",
        "flag argument arguments option options cli param params parameter parameters",
    ),
    (
        "flag",
        "flags argument arguments option options cli param params",
    ),
    (
        "arguments",
        "argument args flag flags option options cli param params",
    ),
    (
        "argument",
        "arguments args flag flags option options cli param params",
    ),
    (
        "args",
        "arguments argument flag flags option options cli param params",
    ),
    (
        "options",
        "option flag flags argument arguments cli param params",
    ),
    (
        "option",
        "options flag flags argument arguments cli param params",
    ),
    (
        "params",
        "param parameter parameters argument arguments flag flags option options",
    ),
    (
        "param",
        "params parameter parameters argument arguments flag flags option options",
    ),
    (
        "parameter",
        "parameters param params argument arguments flag flags option options",
    ),
    (
        "parameters",
        "parameter param params argument arguments flag flags option options",
    ),
    ("cli", "command line arguments flags options"),
    ("tests", "test testing pytest spec unit integration"),
    ("testing", "test tests pytest spec unit integration"),
    ("pytest", "test tests testing unit"),
    ("migration", "migrate sql schema alembic"),
    ("migrate", "migration sql schema alembic"),
    ("endpoint", "endpoints route routes api rest http handler"),
    ("endpoints", "endpoint route routes api rest http handler"),
    ("route", "routes endpoint endpoints api rest http handler"),
    ("routes", "route endpoint endpoints api rest http handler"),
    ("config", "configuration settings env validation yaml json"),
    ("configuration", "config settings env validation yaml json"),
    ("settings", "config configuration env validation yaml json"),
    ("logging", "log logger structured json observability"),
    ("logger", "log logging structured json"),
    ("deploy", "deployment release ci cd pipeline"),
    ("deployment", "deploy release ci cd pipeline"),
    ("debug", "debugging diagnose troubleshoot error"),
    ("debugging", "debug diagnose troubleshoot error"),
    ("authentication", "auth login session token credential"),
    ("login", "auth authentication session token credential"),
    ("permissions", "permission auth scope role access"),
    ("permission", "permissions auth scope role access"),
    ("dependencies", "dependency package library import"),
    ("dependency", "dependencies package library import"),
    ("performance", "latency throughput benchmark optimize"),
    ("errors", "error exception handling status code envelope"),
    ("error", "errors exception handling status code envelope"),
    ("exception", "error errors handling try catch"),
    ("schema", "database table migration sql"),
    ("verbose", "debug logging output flag flags"),
    // Failure/diagnosis cluster (#509): symptom vocabulary users actually
    // type reaches the same evidence unit as the skill's own terms.
    (
        "crash",
        "bug defect error diagnose debug troubleshoot failure",
    ),
    ("crashes", "crash bug defect error diagnose debug"),
    ("crashed", "crash bug defect error diagnose"),
    ("bug", "defect error crash diagnose debug"),
    ("bugs", "bug defect error crash diagnose"),
    ("broken", "bug defect error crash failing"),
    ("fails", "fail failing failure error broken"),
    ("failing", "fail fails failure error broken"),
    ("failure", "fail failing error bug"),
    ("failures", "failure fail failing error bug"),
    ("slow", "slowness performance latency"),
    ("slowness", "slow performance latency"),
    // Decision/escalation cluster: prompts about agent autonomy map to
    // the skill whose contract is exactly that boundary.
    ("decide", "decision decide approach choose"),
    ("decides", "decide decision approach"),
    ("decided", "decide decision approach"),
    ("deciding", "decide decision approach"),
    ("decision", "decide deciding approach choose"),
    ("decisions", "decision decide approach"),
    ("escalate", "escalation escalate decide decision autonomous"),
    ("escalates", "escalate escalation decide decision"),
    ("escalated", "escalate escalation decide decision"),
    ("escalating", "escalate escalation decide decision"),
    ("escalation", "escalate escalation decide decision"),
    // Design/refinement vocabulary.
    ("redesign", "design refactor restructure"),
    ("redesigns", "redesign design refactor"),
    ("redesigned", "redesign design refactor"),
    ("redesigning", "redesign design refactor"),
    ("unify", "consolidate merge refactor restructure"),
    ("unifies", "unify consolidate refactor"),
    ("unified", "unify consolidate refactor"),
    ("unifying", "unify consolidate refactor"),
    ("drift", "diverge inconsistent consolidate"),
    ("drifts", "drift diverge inconsistent"),
    ("propose", "propose proposal plan design question"),
    ("proposes", "propose proposal plan"),
    ("proposed", "propose proposal plan"),
    ("proposing", "propose proposal plan design"),
    ("proposal", "propose plan design"),
    ("estimate", "estimate estimation plan proposal"),
    ("estimates", "estimate estimation plan"),
    ("estimated", "estimate estimation plan"),
    ("estimating", "estimate estimation plan"),
    // Audit/hardening map to assurance vocabulary, not just review.
    ("audit", "audit review verification inspection"),
    ("audits", "audit review verification"),
    ("audited", "audit review verification"),
    ("auditing", "audit review verification"),
    ("harden", "harden hardening test verification assertion"),
    ("hardens", "harden hardening test verification"),
    ("hardened", "harden hardening test verification"),
    ("hardening", "harden test verification assertion"),
    // "write" deliberately has no cluster: in dev prompts it usually
    // means data writing, and prose/documentation synonyms are
    // indistinguishable between prose skills and doc-review skills —
    // object nouns (docs, notes, runbook) carry that signal instead.
    ("docs", "doc documentation"),
    ("doc", "docs documentation"),
    // Durable-knowledge phrasing is how users ask for repo
    // documentation without saying "docs".
    ("durable", "persistent documentation"),
    ("knowledge", "knowledge base documentation"),
];

/// Look up English synonym aliases for an extracted ASCII query term.
/// Returns alias words that share the term's provenance source.
fn en_gloss_aliases(term: &str) -> Option<&'static str> {
    EN_GLOSS
        .iter()
        .find(|(key, _)| *key == term)
        .map(|(_, aliases)| *aliases)
}

/// Conservative English inflection candidates for a query term (#509).
/// Covers the regular plural/possessive and -ing/-ed patterns that
/// field-side `ascii_word_match` cannot bridge in the query→field
/// direction. Every candidate is additive: a wrong guess simply never
/// matches, so rules prefer recall of obvious bases over precision.
/// Irregular forms (ran→run, wrote→write) stay with EN_GLOSS.
fn english_variants(term: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if s.len() >= 3 && s != term && !out.contains(&s) {
            out.push(s);
        }
    };
    if term.len() > 4 {
        if let Some(stem) = term.strip_suffix("ies") {
            // queries→query, skies→sky
            push(format!("{stem}y"));
        } else if term.ends_with("sses")
            || term.ends_with("shes")
            || term.ends_with("ches")
            || term.ends_with("xes")
        {
            // classes→class, crashes→crash, matches→match, fixes→fix.
            // A generic trailing-'s' strip is deliberately absent:
            // "requests"→"request" / "works"→"work" / "users"→"user"
            // are verb and noun forms that false-hit unrelated skill
            // vocabulary (eval gate forbidden_hits regression, #510).
            push(term[..term.len() - 2].to_string());
        }
    }
    for suffix in ["ing", "ed"] {
        let min = suffix.len() + if suffix == "ing" { 3 } else { 2 };
        if term.len() > min && term.ends_with(suffix) {
            let stem = &term[..term.len() - suffix.len()];
            // No silent-e restoration: "merged"→"merge" is a correct
            // lemma yet false-hits unrelated vocabulary (code-review's
            // "merge-base"), and EN_GLOSS already covers the e-stem
            // verbs that matter (deciding→decide, etc.).
            push(stem.to_string());
        }
    }
    out
}

/// Every glossary key present in `text`, independent of term-level
/// dedup: `gloss_terms` dedups by emitted term, so a key whose gloss
/// was fully claimed by an earlier key would otherwise be invisible to
/// provenance coverage even though its chars are a recognized word.
fn gloss_keys(text: &str) -> Vec<&'static str> {
    if text.is_ascii() {
        return Vec::new();
    }
    GLOSS
        .iter()
        .filter(|(key, gloss)| !gloss.is_empty() && text.contains(key))
        .map(|(key, _)| *key)
        .collect()
}

// Returns (English term, CJK key) pairs for every glossary key present in
// `text`, deduplicated by term. Used in both directions: query terms emit
// these into the term list, and skill match text gets the terms appended.
fn gloss_terms(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    // Every glossary key is CJK; ASCII-only text can never contain one,
    // so skip the ~290-entry scan for English descriptions/bodies.
    if text.is_ascii() {
        return out;
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (key, gloss) in GLOSS {
        if gloss.is_empty() || !text.contains(key) {
            continue;
        }
        for term in gloss.split_whitespace() {
            if seen.insert(term.to_string()) {
                out.push((term.to_string(), key.to_string()));
            }
        }
    }
    out
}

// Appends English glossary expansions for every CJK substring in `text`.
// Original text is preserved verbatim; expansions are appended so CJK
// descriptions remain reachable from English query terms and vice versa.
fn expand_gloss(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 128);
    out.push_str(text);
    for (term, _) in gloss_terms(text) {
        out.push(' ');
        out.push_str(&term);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{expand_gloss, split_embedded_context, term_sources, terms, terms_tagged};

    #[test]
    fn oversized_skill_still_delivers_all_direct_markdown_references() {
        let temp = tempfile::tempdir().unwrap();
        let skills_root = temp.path().join(".agents/skills");
        let skill_dir = skills_root.join("oversized-skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let path = skill_dir.join("SKILL.md");
        let filler = "x".repeat(crate::engine::parser::MAX_SKILL_FILE_BYTES as usize);
        let markdown = format!(
            "---\nname: oversized-skill\ndescription: oversized source\n---\n\n{filler}\n[final guide](https://example.test/guide)\n"
        );
        std::fs::write(&path, markdown).unwrap();

        let graph =
            crate::engine::resolver::build(crate::engine::discovery::discover(&[skills_root]));
        assert!(
            graph.skills[0]
                .parse_error
                .as_deref()
                .is_some_and(|message| message.starts_with("SKILL.md exceeds "))
        );
        let page = super::reference_page_for_skill_names(
            &graph,
            &["oversized-skill".to_string()],
            None,
            8,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.references[0].label, "final guide");
        assert_eq!(
            page.references[0].original_locator,
            "https://example.test/guide"
        );
    }

    #[test]
    fn cjk_query_produces_bigrams() {
        // A run with no glossary key still emits every bigram with
        // run-level provenance.
        let t = terms("あいうえおかきくけこ");
        assert!(t.iter().any(|x| x == "あい"), "{t:?}");
        assert!(t.iter().any(|x| x == "けこ"), "{t:?}");
        // Inside a keyed run, bigrams inside a contentful uncovered gap
        // survive (shared gap provenance) while pure-hiragana filler
        // like する is dropped so it cannot mint an independent source.
        let t = terms("不具合報告をトリアージして");
        assert!(t.iter().any(|x| x == "報告"), "{t:?}");
        let t = terms("レビューする");
        assert!(!t.iter().any(|x| x == "する"), "{t:?}");
    }

    #[test]
    fn accented_latin_tokens_emit_no_ascii_fragments() {
        // #424: mixed-script tokens must not mint ASCII fragment terms —
        // core-contract assigns term generation to ASCII and CJK only.
        let t = terms("café Pokémon");
        assert!(!t.iter().any(|x| x == "caf"), "{t:?}");
        assert!(!t.iter().any(|x| x == "pok"), "{t:?}");
        assert!(!t.iter().any(|x| x == "mon"), "{t:?}");
        // Pure-ASCII neighbors in OTHER tokens are unaffected.
        let t = terms("café worker");
        assert!(t.iter().any(|x| x == "worker"), "{t:?}");
        // CJK adjacency does not contaminate: ASCII beside CJK still
        // yields terms ("workerで" contract).
        let t = terms("workerで");
        assert!(t.iter().any(|x| x == "worker"), "{t:?}");
    }

    #[test]
    fn cjk_query_emits_glossary_terms() {
        let t = terms("PRをレビューして");
        assert!(t.iter().any(|x| x == "review"), "{t:?}");
        let t = terms("新しい関数の命名を考えて");
        assert!(t.iter().any(|x| x == "naming"), "{t:?}");
        assert!(t.iter().any(|x| x == "function"), "{t:?}");
    }

    #[test]
    fn cjk_provenance_splits_bigrams_from_gloss_keys() {
        let tagged = terms_tagged("文章を自然にしたい", true);
        let sources = term_sources(&tagged);
        // Round-10/11: provenance is scoped to the evidence unit — a
        // bigram inside a recognized dictionary word shares that word's
        // source (so the word's literal bigrams and its gloss expansion
        // count as ONE evidence unit), and distinct words in one run
        // stay independent. Boundary-spanning bigrams and pure-hiragana
        // gaps are dropped entirely — giving them run-level provenance
        // would recreate the `レビューする` self-admission hole.
        assert_eq!(sources.get("文章").map(|s| &**s), Some("文章"));
        assert_eq!(sources.get("章を"), None);
        assert_eq!(sources.get("自然").map(|s| &**s), Some("自然"));
        // A contentful gap is a single evidence unit: every bigram in
        // `報告をトリアージして` shares the gap text as its source.
        let tagged = terms_tagged("不具合報告をトリアージして", true);
        let gap_sources = term_sources(&tagged);
        let gap = "報告をトリアージして";
        assert_eq!(gap_sources.get("報告").map(|s| &**s), Some(gap));
        assert_eq!(gap_sources.get("トリ").map(|s| &**s), Some(gap));
        assert_eq!(gap_sources.get("不具").map(|s| &**s), Some("不具合"));
        assert_eq!(sources.get("prose").map(|s| &**s), Some("文章"));
        assert_eq!(sources.get("natural").map(|s| &**s), Some("自然"));
    }

    /// #144 round-12 (CodeRabbit): a dictionary key fully contained in a
    /// longer key must not keep an independent source for its gloss
    /// expansions — `原因` inside `根本原因` is ONE evidence unit, so a
    /// skill whose description is just `原因` (literal + `root cause`
    /// expansion) cannot self-admit on query `根本原因`.
    #[test]
    fn contained_key_gloss_inherits_covering_source() {
        let tagged = terms_tagged("根本原因", true);
        let sources = term_sources(&tagged);
        // The bigram 原因 is covered by 根本原因; the gloss terms that
        // 原因 would emit (root, cause) must carry the SAME source.
        assert_eq!(sources.get("原因").map(|s| &**s), Some("根本原因"));
        assert_eq!(sources.get("root").map(|s| &**s), Some("根本原因"));
        assert_eq!(sources.get("cause").map(|s| &**s), Some("根本原因"));
        // A standalone 原因 elsewhere in the run is a genuinely
        // independent dictionary word and keeps its own source.
        let tagged = terms_tagged("根本原因と原因", true);
        let sources = term_sources(&tagged);
        assert_eq!(sources.get("原因").map(|s| &**s), Some("原因"));
        assert_eq!(sources.get("root").map(|s| &**s), Some("原因"));
        assert_eq!(sources.get("根本").map(|s| &**s), Some("根本原因"));
    }

    #[test]
    fn expand_gloss_appends_without_rewriting() {
        let out = expand_gloss("命名と設計を扱う");
        assert!(out.starts_with("命名と設計を扱う"));
        assert!(out.contains("naming"));
        assert!(out.contains("design"));
        // ASCII-only text is unchanged.
        assert_eq!(expand_gloss("code review"), "code review");
    }

    #[test]
    fn pull_request_phrase_emits_pr() {
        let t = terms("review this pull request");
        assert!(t.iter().any(|x| x == "pr"), "{t:?}");
        let t = terms("review the changes");
        assert!(!t.iter().any(|x| x == "pr"), "{t:?}");
    }

    #[test]
    fn modal_filler_is_stopworded() {
        // #184: "want" is modal filler like "please"; letting it match
        // description text admitted unrelated skills (e.g. code-review via
        // "the user wants") on verification-setup phrasing.
        let t = terms("i want a repeatable way to confirm the project works");
        assert!(!t.iter().any(|x| x == "want"), "{t:?}");
    }

    #[test]
    fn embedded_context_split_boundaries() {
        // Line-initial label (any ASCII case, optional leading whitespace)
        // splits; the label line and everything after it become context.
        let (q, c) = split_embedded_context("do thing\n\nContext: reader-facing guide\nmore");
        assert_eq!(q, "do thing\n\n");
        assert!(c.contains("reader-facing guide"));
        assert!(c.contains("more"));

        let (q, c) = split_embedded_context("do thing\n  context: lower case");
        assert_eq!(q, "do thing\n");
        assert!(c.contains("lower case"));

        // Not a line-initial `Context:` label: no split.
        for input in [
            "do thing Context: not a section",
            "do thing\nContexts: plural is not the label",
            "do thing\ncontextual: adjective is not the label",
            "do thing\nContext : spaced colon is not the label",
        ] {
            let (q, c) = split_embedded_context(input);
            assert_eq!(q, input, "{input:?}");
            assert!(c.is_empty(), "{input:?}");
        }
    }

    #[test]
    fn embedded_context_split_materializes_bounded_slices() {
        // #422: a >32KiB embedded context must not be copied whole —
        // each side is capped at the recommend input bound.
        let huge = "x".repeat(200_000);
        let input = format!("do thing\ncontext: {huge}");
        let (q, c) = split_embedded_context(&input);
        assert_eq!(q, "do thing\n");
        assert!(
            c.chars().count() <= 2 * super::MAX_RECOMMEND_INPUT_CHARS,
            "context materialized {} chars",
            c.chars().count()
        );
        // No Context: label — the query side is still capped.
        let (q, c) = split_embedded_context(&huge);
        assert_eq!(q.chars().count(), super::MAX_RECOMMEND_INPUT_CHARS);
        assert!(c.is_empty());
    }

    #[test]
    fn document_frequency_reports_budget_exhaustion() {
        // #427: df-pass budget exhaustion must surface to the caller —
        // dropped terms silently count as non-rare otherwise.
        use crate::engine::discovery::discover;
        use crate::engine::resolver::build;
        let dir = tempfile::tempdir().unwrap();
        let skill = dir.path().join("s-skill");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: s-skill\ndescription: dep work\n---\n\nbody\n",
        )
        .unwrap();
        let graph = build(discover(&[dir.path().to_path_buf()]));
        let names: Vec<String> = graph.skills.iter().map(|s| s.name.clone()).collect();
        let descs: Vec<String> = graph
            .skills
            .iter()
            .map(|s| s.description.to_lowercase())
            .collect();
        let candidates: Vec<usize> = (0..graph.skills.len()).collect();
        // Preload the shared budget to its limit: the first df term must
        // trip the guard and report exhaustion.
        let mut work = super::MAX_MATCH_TERM_WORK;
        let (freq, exhausted) = super::document_frequency(
            &graph,
            &candidates,
            &names,
            &descs,
            ["dep"].into_iter(),
            &mut work,
        );
        assert!(exhausted, "df budget exhaustion must be reported");
        assert!(freq.is_empty());
    }

    #[test]
    fn english_inflections_emit_base_form_variants() {
        // #509: query-side morphology is not normalized while field-side
        // matching only tolerates trailing plural s/es, so inflected
        // prompts could never reach base-form skill vocabulary.
        let t = terms("it crashes on startup");
        assert!(t.iter().any(|x| x == "crash"), "{t:?}");
        let t = terms("deciding the approach");
        assert!(t.iter().any(|x| x == "decide"), "{t:?}");
        assert!(t.iter().any(|x| x == "decision"), "{t:?}");
        let t = terms("fixed the bug");
        assert!(t.iter().any(|x| x == "fix"), "{t:?}");
        let t = terms("matching classes");
        assert!(t.iter().any(|x| x == "match"), "{t:?}");
        assert!(t.iter().any(|x| x == "class"), "{t:?}");
        // Generic trailing-'s' is NOT stripped: "cases" must not mint
        // "case" (verb/noun ambiguity caused eval-gate forbidden hits).
        let t = terms("edge cases");
        assert!(!t.iter().any(|x| x == "case"), "{t:?}");
    }

    #[test]
    fn inflection_variants_share_parent_provenance() {
        // Variants are evidence of the SAME query term, not independent
        // sources — otherwise one inflected word could self-admit.
        let tagged = terms_tagged("crashes", true);
        let sources = term_sources(&tagged);
        assert_eq!(sources.get("crash").map(|s| &**s), Some("crashes"));
        assert_eq!(sources.get("bug").map(|s| &**s), Some("crashes"));
    }

    #[test]
    fn inflection_variants_stay_conservative() {
        // Words ending in -us/-is keep their plural-looking tail;
        // short stems are never emitted.
        for term in ["status", "analysis", "this", "yes"] {
            let tagged = terms_tagged(term, true);
            let terms_only: Vec<&str> = tagged.iter().map(|(t, _)| t.as_str()).collect();
            assert!(
                !terms_only.contains(&"statu")
                    && !terms_only.contains(&"analysi")
                    && !terms_only.contains(&"thi")
                    && !terms_only.contains(&"ye"),
                "{term}: {terms_only:?}"
            );
        }
        // Context terms (en_expand=false) get no variants at all.
        let tagged = terms_tagged("crashes", false);
        assert!(!tagged.iter().any(|(t, _)| t == "crash"));
    }
}
