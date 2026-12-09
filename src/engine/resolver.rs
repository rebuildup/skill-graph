use crate::engine::model::{LinkKind, Skill, SkillLink};
use sha2::Digest;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug)]
pub struct Graph {
    pub skills: Vec<Skill>,
    /// Operator-authorized roots; reference resolution only inspects paths
    /// inside this set and never fetches a target.
    pub roots: Vec<PathBuf>,
    /// Exact upstream GitHub resource identities mapped by a verified
    /// `skills-lock.json` entry to an installed local copy.
    pub upstream_aliases: HashMap<String, PathBuf>,
    pub by_name: HashMap<String, Vec<usize>>,
    pub by_path: HashMap<PathBuf, usize>,
    /// target index -> number of distinct source skills linking it.
    /// Only the count is consumed (search.rs backlink reason), so the
    /// per-target source list is never materialized: name-resolved
    /// links would otherwise fan out O(sources × same-name copies)
    /// pairs — ~100M inserts / >1 GB on a max corpus (#144 r18).
    pub backlinks: HashMap<usize, usize>,
    pub ambiguous_names: Vec<String>,
}

/// Resolver-added retention (resolved_name/resolved_path clones and
/// derived Mention links) is NOT covered by discovery's per-link
/// `target.len() + 64` charge: a resolved_path carries the full parent
/// path plus target, and each skill can gain 64 mention links after
/// parsing. On a max corpus that is gigabytes of unaccounted memory,
/// so resolution draws from this global budget instead (#144 r19).
/// Exhaustion leaves links unresolved — a graceful degradation that
/// only drops backlink/requires evidence on hostile corpora.
const MAX_RESOLVE_BYTES: u64 = 128 * 1024 * 1024;

pub fn build(discovery: crate::engine::discovery::Discovery) -> Graph {
    let roots = discovery.roots;
    let mut skills = discovery.skills;
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_path = HashMap::new();
    let mut resolve_budget = MAX_RESOLVE_BYTES;

    for (index, skill) in skills.iter().enumerate() {
        by_name.entry(skill.name.clone()).or_default().push(index);
        by_path.insert(normalize_path(&skill.path), index);
    }

    let names: Vec<String> = skills.iter().map(|s| s.name.clone()).collect();
    // Keep parents index-aligned with `skills` even if a parentless
    // path ever slips in — `filter_map` would silently shift every
    // later skill's parent (#344).
    let parents: Vec<Option<PathBuf>> = skills
        .iter()
        .map(|s| s.path.parent().map(Path::to_path_buf))
        .collect();

    for index in 0..skills.len() {
        let mut links = skills[index].links.clone();
        for link in &mut links {
            match link.kind {
                LinkKind::Markdown => {
                    if let Some(parent) = &parents[index] {
                        resolve_markdown(parent, link, &by_path, &names, &mut resolve_budget);
                    }
                }
                LinkKind::Requires => resolve_requires(link, &by_name, &mut resolve_budget),
                _ => {}
            }
        }
        skills[index].links = links;
        add_mentions(&mut skills, index, &by_name, &mut resolve_budget);
    }

    // Backlinks attach to resolved target copies, not just the first one.
    // A link with a resolved path identifies one concrete copy; a
    // name-resolved link (Requires/Mention) references the skill *name*,
    // so every installed copy of that name is a valid resolution and each
    // carries the backlink. Sources are deduplicated per target: a skill
    // referencing the same copy through several link kinds (e.g. a
    // Markdown link plus Requires) counts once.
    //
    // Name-resolved links are aggregated per NAME, not per copy: every
    // copy of a name shares the same name-source set, so materializing
    // (target, source) pairs would cost O(links × same-name copies) —
    // ~100M pairs on a 10K-skill corpus of duplicate installs (#144
    // r18). Path-resolved links stay per-target. The final count per
    // target is |name_sources[name] ∪ path_sources[target]|, computed
    // as name-set size plus path-set members absent from the name set —
    // O(links + targets × path-set size), independent of copy count.
    let mut name_sources: HashMap<&str, HashSet<usize>> = HashMap::new();
    let mut path_sources: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (source, skill) in skills.iter().enumerate() {
        for link in &skill.links {
            if let Some(path) = &link.resolved_path
                && let Some(&target) = by_path.get(path)
            {
                path_sources.entry(target).or_default().insert(source);
                continue;
            }
            if let Some(name) = &link.resolved_name {
                name_sources
                    .entry(name.as_str())
                    .or_default()
                    .insert(source);
            }
        }
    }
    let backlinks: HashMap<usize, usize> = skills
        .iter()
        .enumerate()
        .filter_map(|(index, skill)| {
            let name_set = name_sources.get(skill.name.as_str());
            let base = name_set.map_or(0, HashSet::len);
            let extra = path_sources.get(&index).map_or(0, |set| {
                set.iter()
                    .filter(|s| name_set.is_none_or(|ns| !ns.contains(s)))
                    .count()
            });
            (base + extra > 0).then_some((index, base + extra))
        })
        .collect();

    let mut ambiguous_names: Vec<String> = by_name
        .iter()
        .filter(|(_, indexes)| indexes.len() > 1)
        .map(|(name, _)| name.clone())
        .collect();
    // HashMap iteration order is random; keep the public field
    // deterministic for any consumer that iterates it (#144 r15).
    ambiguous_names.sort_unstable();

    let upstream_aliases = build_upstream_aliases(&skills, &roots);
    Graph {
        skills,
        roots,
        upstream_aliases,
        by_name,
        by_path,
        backlinks,
        ambiguous_names,
    }
}

const MAX_UPSTREAM_LOCK_BYTES: usize = 4 * 1024 * 1024;
const MAX_UPSTREAM_ALIASES: usize = 256;
const MAX_TREE_FILES_PER_COPY: usize = 512;
const MAX_TREE_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TREE_BYTES_PER_COPY: usize = 32 * 1024 * 1024;

fn build_upstream_aliases(skills: &[Skill], roots: &[PathBuf]) -> HashMap<String, PathBuf> {
    let mut aliases = HashMap::new();
    let canonical_roots: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect();
    let mut lock_paths = Vec::new();
    for root in roots {
        let Some(root) = std::fs::canonicalize(root).ok() else {
            continue;
        };
        for ancestor in root.ancestors().take(4) {
            let path = ancestor.join("skills-lock.json");
            if !lock_paths.contains(&path) {
                lock_paths.push(path);
            }
        }
    }
    lock_paths.sort();
    let mut tree_bytes_left = 64 * 1024 * 1024usize;
    for lock_path in lock_paths {
        let Some(project_root) = lock_path.parent() else {
            continue;
        };
        let Some(bytes) = crate::engine::parser::read_bounded_file_under(
            project_root,
            &lock_path,
            MAX_UPSTREAM_LOCK_BYTES,
        ) else {
            continue;
        };
        let Ok(lock) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(entries) = lock.get("skills").and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (name, entry) in entries {
            if aliases.len() >= MAX_UPSTREAM_ALIASES {
                return aliases;
            }
            let Some(source) = entry.get("source").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(commit) = entry.get("commit").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(skill_path) = entry.get("skillPath").and_then(serde_json::Value::as_str)
            else {
                continue;
            };
            let Some(expected_hash) = entry
                .get("computedHash")
                .and_then(serde_json::Value::as_str)
            else {
                continue;
            };
            if entry
                .get("sourceType")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| kind != "github")
            {
                continue;
            }
            let Some(skill) = skills.iter().find(|skill| skill.name == *name) else {
                continue;
            };
            let Some(skill_dir) = skill.path.parent() else {
                continue;
            };
            let Ok(canonical_dir) = std::fs::canonicalize(skill_dir) else {
                continue;
            };
            if !canonical_roots
                .iter()
                .any(|root| canonical_dir.starts_with(root))
            {
                continue;
            }
            let Some((actual_hash, files)) =
                compute_skill_tree(&canonical_dir, &mut tree_bytes_left)
            else {
                continue;
            };
            if actual_hash != expected_hash {
                continue;
            }
            let upstream_skill = Path::new(skill_path);
            if !upstream_skill.is_relative()
                || upstream_skill
                    .components()
                    .any(|component| !matches!(component, std::path::Component::Normal(_)))
            {
                continue;
            }
            let Some(upstream_dir) = upstream_skill.parent() else {
                continue;
            };
            for local_file in files {
                if aliases.len() >= MAX_UPSTREAM_ALIASES {
                    return aliases;
                }
                let Ok(relative_file) = local_file.strip_prefix(&canonical_dir) else {
                    continue;
                };
                let upstream_file = upstream_dir.join(relative_file);
                let upstream_file = upstream_file.to_string_lossy().replace('\\', "/");
                let key = format!("{source}@{commit}/{upstream_file}");
                aliases.entry(key).or_insert(local_file);
            }
        }
    }
    aliases
}

fn compute_skill_tree(
    skill_dir: &Path,
    total_budget: &mut usize,
) -> Option<(String, Vec<PathBuf>)> {
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(skill_dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            !entry.file_type().is_dir()
                || !matches!(
                    entry.file_name().to_str(),
                    Some(".git" | "__pycache__" | "__pypackages__" | "node_modules")
                )
        })
    {
        let entry = entry.ok()?;
        if entry.file_type().is_symlink() {
            return None;
        }
        if entry.file_type().is_file() {
            if entry.file_name() == "metadata.json" {
                continue;
            }
            files.push(entry.path().to_path_buf());
            if files.len() > MAX_TREE_FILES_PER_COPY {
                return None;
            }
        }
    }
    files.sort_by(|a, b| {
        a.strip_prefix(skill_dir)
            .unwrap_or(a)
            .to_string_lossy()
            .replace('\\', "/")
            .cmp(
                &b.strip_prefix(skill_dir)
                    .unwrap_or(b)
                    .to_string_lossy()
                    .replace('\\', "/"),
            )
    });
    let mut hasher = sha2::Sha256::new();
    let mut bytes_used = 0usize;
    for path in &files {
        let relative = path
            .strip_prefix(skill_dir)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        let mut bytes =
            crate::engine::parser::read_bounded_file_under(skill_dir, path, MAX_TREE_FILE_BYTES)?;
        if bytes.contains(&0) {
            // Lock v2 preserves binary bytes. These skills are Markdown
            // packages; a binary is permitted but not newline-normalized.
        } else {
            let mut normalized = Vec::with_capacity(bytes.len());
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    normalized.push(b'\n');
                    i += 2;
                } else {
                    normalized.push(bytes[i]);
                    i += 1;
                }
            }
            bytes = normalized;
        }
        bytes_used = bytes_used.saturating_add(bytes.len());
        if bytes_used > MAX_TREE_BYTES_PER_COPY || bytes_used > *total_budget {
            return None;
        }
        *total_budget -= bytes.len();
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(bytes.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(bytes);
    }
    Some((
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        files,
    ))
}

fn resolve_markdown(
    parent: &Path,
    link: &mut SkillLink,
    by_path: &HashMap<PathBuf, usize>,
    names: &[String],
    budget: &mut u64,
) {
    // Strip any URL fragment/query before path resolution: markdown
    // link targets like `../b/SKILL.md#usage` name a real file plus an
    // in-page anchor — resolving the raw target would drop the edge
    // (#423). `link.target` keeps the raw form for display.
    let path_end = link.target.find(['#', '?']).unwrap_or(link.target.len());
    let path_target = &link.target[..path_end];
    let joined = normalize_path(&parent.join(path_target));
    let candidates = if path_target.ends_with(".md") {
        vec![joined.clone()]
    } else {
        vec![joined.join("SKILL.md"), joined]
    };

    for candidate in candidates {
        if let Some(index) = by_path.get(&candidate) {
            // Charge the retained clones: resolved_name is a full name
            // copy and resolved_path the whole normalized path — both
            // larger than discovery's flat per-link allowance (#144 r19).
            let charge = candidate.as_os_str().len() as u64 + names[*index].len() as u64;
            if charge > *budget {
                return;
            }
            *budget -= charge;
            link.resolved_name = Some(names[*index].clone());
            link.resolved_path = Some(candidate);
            return;
        }
        if path_target.ends_with(".md") && candidate.starts_with(parent) {
            let charge = candidate.as_os_str().len() as u64;
            if charge > *budget {
                return;
            }
            *budget -= charge;
            link.resolved_path = Some(candidate);
            return;
        }
    }
}

fn resolve_requires(link: &mut SkillLink, by_name: &HashMap<String, Vec<usize>>, budget: &mut u64) {
    // Resolution is to the skill *name*: duplicate installs across roots share
    // the name, so the link resolves even when copies are ambiguous. Consumers
    // decide how to handle multiplicity.
    if by_name.contains_key(&link.target) {
        let charge = link.target.len() as u64;
        if charge > *budget {
            return;
        }
        *budget -= charge;
        link.resolved_name = Some(link.target.clone());
    }
}

/// Mentions are derived evidence, not authored links: the parser's
/// MAX_LINKS budget does not cover them, so cap per skill — a body that
/// names many skills must not create unbounded link/backlink blowup.
/// Deterministic: tokens are visited in sorted order.
const MAX_MENTIONS_PER_SKILL: usize = 64;

fn add_mentions(
    skills: &mut [Skill],
    index: usize,
    by_name: &HashMap<String, Vec<usize>>,
    budget: &mut u64,
) {
    if skills[index].parse_error.is_some() {
        return;
    }
    // Tokenize in an immutable borrow scope so the ~1 MiB body_text is
    // not cloned per skill — the mutable links borrow comes after.
    let mut tokens = HashSet::new();
    let mut current = String::new();
    for ch in skills[index].body_text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            current.push(ch.to_ascii_lowercase());
        } else {
            if current.len() >= 3 {
                tokens.insert(current.clone());
            }
            current.clear();
        }
    }

    let self_name = skills[index].name.clone();
    let mut tokens: Vec<String> = tokens.into_iter().collect();
    tokens.sort_unstable();
    let mut mentions = Vec::new();
    // The cap applies to MENTIONS, not scanned tokens: filtering for
    // real skill names before counting keeps unrelated vocabulary from
    // crowding genuine references out of the budget (#225). Sorted
    // token order keeps truncation deterministic.
    let mut taken = 0usize;
    for token in tokens {
        if taken >= MAX_MENTIONS_PER_SKILL {
            break;
        }
        if token == self_name {
            continue;
        }
        if let Some(indexes) = by_name.get(&token)
            && indexes.len() == 1
        {
            // Each mention retains target + resolved_name clones plus
            // the SkillLink itself — derived links the parser's budget
            // never saw, so they draw from the shared resolve budget
            // (#144 r19).
            let charge = token.len() as u64 * 2 + 384;
            if charge > *budget {
                break;
            }
            *budget -= charge;
            taken += 1;
            mentions.push(SkillLink {
                target: token.clone(),
                kind: LinkKind::Mention,
                resolved_name: Some(token.clone()),
                resolved_path: None,
            });
        }
    }
    skills[index].links.extend(mentions);
}

/// Declared `requires` dependencies of `skill_name`, resolved against
/// the graph (#225 B08): the union of resolved requires targets across
/// every discovered copy of the name — sorted, deduplicated,
/// self-references excluded. Returns (name, digest) pairs; the digest
/// is the first discovered copy's, matching by_name representative
/// semantics. Generic recommendations are NOT dependencies and must
/// never be surfaced through this path — the skill-load hook and the
/// OpenCode plugin both consume this single definition so their
/// "declares dependencies" claims stay truthful.
pub fn declared_dependencies(graph: &Graph, skill_name: &str) -> Vec<(String, String)> {
    let mut deps: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for skill in graph.skills.iter().filter(|s| s.name == skill_name) {
        for link in &skill.links {
            if link.kind != LinkKind::Requires {
                continue;
            }
            let Some(name) = &link.resolved_name else {
                continue;
            };
            if name == skill_name || !seen.insert(name.clone()) {
                continue;
            }
            // Match recommendation semantics (#418): a dependency whose
            // every discovered copy failed to parse is unusable — the
            // skill-load hook would point at a broken SKILL.md and the
            // `unread-*` placeholder digest is not a content SHA-256.
            // Emit the first READABLE copy's digest; skip the name
            // entirely when no readable copy exists.
            let Some(digest) = graph
                .by_name
                .get(name)
                .and_then(|idx| {
                    idx.iter()
                        .map(|&i| &graph.skills[i])
                        .find(|s| s.parse_error.is_none())
                })
                .map(|s| s.digest.clone())
            else {
                continue;
            };
            deps.push((name.clone(), digest));
        }
    }
    deps.sort();
    deps
}

pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::discovery::Discovery;
    use crate::engine::model::{LinkKind, Skill, SkillLink};
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn skill(name: &str, path: &str) -> Skill {
        Skill {
            name: name.to_string(),
            description: String::new(),
            keywords: Vec::new(),
            path: PathBuf::from(path),
            root: PathBuf::from("/root"),
            digest: format!("d-{name}"),
            metadata: HashMap::new(),
            links: Vec::new(),
            body_text: String::new(),
            parse_error: None,
            spec_violations: Vec::new(),
        }
    }

    #[test]
    fn parentless_path_does_not_misalign_later_parents() {
        // A parentless path must not shift the index→parent mapping for
        // subsequent skills (#344): skill B's markdown link still
        // resolves against B's own parent.
        let mut orphan = skill("orphan", "/");
        orphan.links.push(SkillLink {
            target: "x.md".to_string(),
            kind: LinkKind::Markdown,
            resolved_name: None,
            resolved_path: None,
        });
        let mut b = skill("b-skill", "/root/b/SKILL.md");
        b.links.push(SkillLink {
            target: "../a/SKILL.md".to_string(),
            kind: LinkKind::Markdown,
            resolved_name: None,
            resolved_path: None,
        });
        let mut a = skill("a-skill", "/root/a/SKILL.md");
        a.links.clear();
        let graph = build(Discovery {
            skills: vec![orphan, b, a],
            errors: Vec::new(),
            roots: vec![PathBuf::from("/root")],
        });
        let b_out = graph
            .skills
            .iter()
            .find(|s| s.name == "b-skill")
            .expect("b-skill present");
        assert_eq!(
            b_out.links[0].resolved_path.as_deref(),
            Some(std::path::Path::new("/root/a/SKILL.md"))
        );
    }

    #[test]
    fn vendored_design_discipline_matches_its_upstream_lock_hash() {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let source = repo.join(".agents/skills/design-discipline");
        let lock: serde_json::Value = serde_json::from_slice(
            &std::fs::read(repo.join("skills-lock.json")).expect("skills-lock.json"),
        )
        .unwrap();
        let entry = &lock["skills"]["design-discipline"];
        assert_eq!(entry["source"], "rebuildup/design-skills");
        assert_eq!(entry["commit"], "3d1480e754f24a884fb7a94620c10885120310de");
        assert_eq!(entry["skillPath"], "skills/design-discipline/SKILL.md");
        let expected = entry["computedHash"].as_str().unwrap();
        let mut budget = 64 * 1024 * 1024;
        let (actual, files) =
            compute_skill_tree(&source, &mut budget).expect("verified source tree");
        assert_eq!(actual, expected, "vendored upstream source changed");
        assert!(files.iter().any(|path| {
            path.strip_prefix(&source)
                .is_ok_and(|relative| relative == Path::new("references/ui-craft-review.md"))
        }));

        let graph = build(crate::engine::discovery::discover(&[
            repo.join(".agents/skills")
        ]));
        let upstream_reference = "rebuildup/design-skills@3d1480e754f24a884fb7a94620c10885120310de/skills/design-discipline/references/ui-craft-review.md";
        assert_eq!(
            graph.upstream_aliases.get(upstream_reference),
            Some(&source.join("references/ui-craft-review.md")),
            "verified upstream documents should alias to their local matching copies"
        );
    }
}
